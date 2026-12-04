"""음성 메모·강연: 실제 외부 API/모델 없이 엔진 선택과 저장·재렌더를 검증한다."""
import csv
import contextlib
import io
import json
import shutil
import subprocess
import tempfile
import unittest
from dataclasses import replace
from pathlib import Path
from unittest import mock

from eardrop_pc import edits, llm, pipeline, settings
from eardrop_pc.merge import Utterance
from eardrop_pc.minutes import render_csv, render_html, render_md
from eardrop_pc.minutes.assets import JS
from eardrop_pc.minutes.model import Minutes
from eardrop_pc.worker import Worker
from tests.test_pipeline import Base, FakeDiar, FakeStt
from tests.test_ui import UiBase


class PersonalSettings(unittest.TestCase):
    def test_old_settings_preserve_meeting_and_default_personal(self):
        with tempfile.TemporaryDirectory() as d:
            p = Path(d) / "settings.json"
            p.write_text('{"diar":"nemotron"}', encoding="utf-8")
            s = settings.load(p)
            self.assertEqual((s.diar, s.diar_personal, s.personal_style), ("nemotron", "none", "memo"))
            p.write_text('{"diar_personal":"bad","personal_style":"bad"}', encoding="utf-8")
            s = settings.load(p)
            self.assertEqual((s.diar_personal, s.personal_style), ("none", "memo"))


class PersonalPipeline(Base):
    def test_continuous_lecture_keeps_timestamped_paragraphs(self):
        from eardrop_pc.stt.base import Segment
        segs = [Segment(0, 2, "첫 문단"), Segment(2, 4, "둘째 문단"), Segment(4, 6, "셋째 문단")]
        folder = self.run_p(self.add(mode="personal", markers=[4]), stt=FakeStt(segs))
        data = json.loads((folder / "transcript.json").read_text(encoding="utf-8"))
        self.assertEqual([u["start"] for u in data["utterances"]], [0, 2, 4])
        self.assertIn("[00:04] 셋째 문단", (folder / "minutes.md").read_text())

    def test_worker_selects_engine_for_each_recording_without_mutating_settings(self):
        self.s = replace(self.s, diar="nemotron", diar_personal="none")
        seen = []
        def factory(s):
            seen.append(s.diar)
            return FakeStt(), FakeDiar()
        worker = Worker(self.lib, lambda: self.s, factory)
        worker._one(self.add("personal", mode="personal").rid)
        worker._one(self.add("meeting", mode="meeting").rid)
        self.assertEqual(seen, ["none", "nemotron"])
        self.assertEqual(self.s.diar, "nemotron")

    def test_personal_skips_diar_and_persists_lecture_on_rerender(self):
        diar = FakeDiar()
        s = replace(self.s, personal_style="lecture")
        folder = self.run_p(self.add(mode="personal", markers=[1]), diar=diar, s=s)
        self.assertEqual(diar.calls, 0)
        data = json.loads((folder / "transcript.json").read_text(encoding="utf-8"))
        self.assertEqual(data["personal_style"], "lecture")
        self.assertIn("강연", data["title"])
        e = edits.Edits(texts={0: "수정한 본문 <태그>"}, info={"title": "수정 제목"})
        edits.save(folder, e)
        pipeline.rerender(folder, replace(s, personal_style="memo"))
        self.assertEqual(edits.load(folder).texts, e.texts)
        for filename in ("minutes.md", "minutes.html", "transcript.csv"):
            text = (folder / filename).read_text(encoding="utf-8-sig")
            self.assertIn("수정한 본문", text)
        self.assertIn("강연", (folder / "minutes.html").read_text(encoding="utf-8"))
        self.assertEqual(json.loads((folder / "transcript.json").read_text(encoding="utf-8")), data)

    def test_mode_and_style_reach_llm(self):
        s = replace(self.s, llm_url="http://localhost:9/v1", personal_style="lecture")
        with mock.patch.object(llm, "summarize", return_value={"title": "강연", "summary": "s",
                                                               "decisions": [], "todos": []}) as call:
            self.run_p(self.add(mode="personal"), s=s)
        self.assertEqual((call.call_args.kwargs["mode"], call.call_args.kwargs["style"]),
                         ("personal", "lecture"))

    def test_opted_in_personal_diar_and_old_folder_memo_default(self):
        diar = FakeDiar()
        folder = self.run_p(self.add(mode="personal"), diar=diar,
                            s=replace(self.s, diar_personal="nemotron"))
        self.assertEqual(diar.calls, 1)
        path = folder / "transcript.json"
        data = json.loads(path.read_text(encoding="utf-8"))
        data.pop("personal_style")
        path.write_text(json.dumps(data), encoding="utf-8")
        pipeline.rerender(folder, replace(self.s, personal_style="lecture"))
        self.assertIn("음성 메모", (folder / "minutes.html").read_text(encoding="utf-8"))


class PersonalRender(unittest.TestCase):
    def minutes(self):
        return Minutes(title="기록", mode="personal", start_iso="2026-12-04T10:00:00",
                       duration_s=10, utterances=[Utterance(1, 3, 1, "본문")], markers=[2],
                       speaker_names={1: "숨길 화자"}, info={"attendees": "숨길 참석자"},
                       groups=[{"id": "g1", "name": "숨길 소속", "short": "", "color": "blue"}],
                       roles={1: {"group": "g1", "facilitator": True}}, audio_rel="audio.wav",
                       summary={"title": "기록", "summary": "요약", "decisions": ["핵심"], "todos": []})

    def test_personal_formats_hide_people_and_keep_markers_playback_editing(self):
        m = self.minutes()
        md, html, csv_text = render_md.render(m), render_html.render(m, save_url="/rec/x/edits"), render_csv.render(m)
        self.assertIn("## 핵심 포인트", md)
        self.assertNotIn("## 결정 사항", md)
        self.assertIn("[00:01] 본문", md)
        for hidden in ("숨길 화자", "숨길 참석자", "숨길 소속", "- 화자:", "- 역할:"):
            self.assertNotIn(hidden, md)
        visible = html.split('<script type="application/json"')[0].split("</style>")[-1]
        self.assertNotIn('class="grp ', visible)
        self.assertNotIn('class="ghead"', visible)
        self.assertNotIn("숨길 화자", visible)
        self.assertIn('class="bubble paragraph"', visible)
        self.assertIn('contenteditable="true"', visible)
        self.assertIn('data-t="1.0"', visible)
        self.assertIn('id="mk-0"', visible)
        self.assertIn('id="save"', visible)
        self.assertIn("핵심 포인트</h2>", visible)
        rows = list(csv.reader(io.StringIO(csv_text)))
        self.assertEqual(rows[0], ["날짜", "시작시각(경과)", "절대시각", "내용", "마커"])
        self.assertEqual(rows[1][-2:], ["본문", "★"])

    def test_prompt_preserves_meeting_and_uses_personal_style(self):
        good = '{"title":"t","summary":"s","decisions":[],"todos":[]}'
        with mock.patch.object(llm, "_post", return_value=good) as post:
            llm.summarize("http://localhost/v1", "", "m", [])
            self.assertEqual(post.call_args.args[2]["messages"][0]["content"], llm.SYSTEM_PROMPT)
            llm.summarize("http://localhost/v1", "", "m", [], mode="personal", style="lecture")
            prompt = post.call_args.args[2]["messages"][0]["content"]
            self.assertIn("강연", prompt)
            self.assertIn("핵심 포인트", prompt)
            self.assertIn("decisions", prompt)


class PersonalUi(UiBase):
    def test_settings_controls_and_validation(self):
        page = self.get("/settings")[2]
        self.assertIn('name="diar_personal"', page)
        self.assertIn('name="personal_style"', page)
        st, _, _ = self.post_form("/settings", self.settings_form(
            diar="nemotron", diar_personal="none", personal_style="lecture"))
        self.assertEqual(st, 303)
        self.assertEqual((self.holder.get().diar, self.holder.get().personal_style), ("nemotron", "lecture"))
        for field in ("diar_personal", "personal_style"):
            st, _, _ = self.post_form("/settings", self.settings_form(**{field: "bad"}))
            self.assertEqual(st, 400)

    def test_personal_text_correction_saved_and_reopened(self):
        from tests.test_pipeline import make_wav
        wav = self.tmp / "record.wav"
        make_wav(wav)
        self.lib.add({"recording_id": "p", "mode": "personal", "start": "2026-12-04T10:00:00"}, str(wav))
        folder = pipeline.process(self.lib.get("p"), self.holder.get(), FakeStt(), FakeDiar(), self.lib,
                                  lambda *a: None, lambda: False)
        st, _, _ = self.post_json("/rec/p/edits", {"texts": {"0": "교정한 글"}})
        self.assertEqual(st, 200)
        self.assertEqual(edits.load(folder).texts, {0: "교정한 글"})
        self.assertIn("교정한 글", self.get("/rec/p/minutes")[2])
        for texts in ({"99": "x"}, {"-1": "x"}, {"0": 3}, {"0": "x" * 20001}):
            self.assertEqual(self.post_json("/rec/p/edits", {"texts": texts})[0], 400)
        self.post_json("/rec/p/edits", {"info": {"memo": "교정 유지"}})
        self.assertEqual(edits.load(folder).texts, {0: "교정한 글"})
        with mock.patch.object(pipeline, "rerender", side_effect=RuntimeError("fake render error")), \
                contextlib.redirect_stderr(io.StringIO()):
            self.assertEqual(self.post_json("/rec/p/edits", {"texts": {"0": "실패한 교정"}})[0], 500)
        self.assertEqual(edits.load(folder).texts, {0: "교정한 글"})


@unittest.skipUnless(shutil.which("node"), "node 없음")
class PersonalJs(unittest.TestCase):
    def test_text_and_style_survive_state_copy_and_serialization(self):
        with tempfile.TemporaryDirectory() as d:
            p = Path(d) / "minutes.js"
            p.write_text(JS, encoding="utf-8")
            result = subprocess.run(["node", "-e", """
const assert = require('assert'), api = require(process.argv[1]);
const state = {mode:'personal', personal_style:'lecture', texts:{'0':'교정'}};
const copy = api.copyState(state);
assert.equal(copy.mode, 'personal'); assert.equal(copy.personal_style, 'lecture');
assert.deepEqual(JSON.parse(api.serializeState(copy)).texts, {'0':'교정'});
assert.equal(api.mdLine('화자', '00:01', '본문', true), '[00:01] 본문');
""", str(p)], capture_output=True, text=True)
            self.assertEqual(result.returncode, 0, result.stderr)
