"""출시 전 수정 묶음 시험: 결과 폴더 보호, send_wav 이어올리기, ★ 위치, .partial 정리, 명세 맞춤,
버전 표시, 한국어 날짜, 메모 줄바꿈, CSV 수식 방지·공백 규칙, 토큰 파일 503, 경쟁 상태."""
import contextlib
import csv
import hashlib
import importlib.util
import io
import json
import os
import re
import shutil
import subprocess
import tempfile
import threading
import unittest
from pathlib import Path
from unittest import mock

import eardrop_pc
from eardrop_pc import app, edits, ingest_http, pipeline
from eardrop_pc.ingest import PARTIAL_MAX_AGE_S, Ingest
from eardrop_pc.merge import Utterance
from eardrop_pc.minutes import render_csv, render_html, render_md
from eardrop_pc.minutes.model import Minutes
from eardrop_pc.store import Library
from eardrop_pc.tokens import TokenStore
from eardrop_pc.ui import pages
from eardrop_pc.worker import Worker
from tests.test_pipeline import Base, make_wav
from tests.test_ui import UiBase

DAY = 24 * 3600


# ---- 1. I7': 결과로 남긴 임시 폴더 보호 ----
class KeptFolderProtectionTest(Base):
    def test_sweep_skips_protected_paths(self):
        self.out.mkdir()
        kept = self.out / ".eardrop-tmp-r1-0000aaaa"
        kept.mkdir()
        stale = self.out / ".eardrop-tmp-r2-0000bbbb"
        stale.mkdir()
        pipeline.sweep_stale_tmp(self.out, protected={str(kept)})
        self.assertTrue(kept.is_dir())
        self.assertFalse(stale.exists())

    def test_recover_protects_library_out_dirs_without_mark(self):
        self.out.mkdir()
        kept = self.out / ".eardrop-tmp-r1-0000aaaa"
        kept.mkdir()
        (kept / "minutes.md").write_text("x", encoding="utf-8")
        self.add("r1")
        self.lib.set_output("r1", str(kept))
        self.lib.set_status("r1", "done")
        (self.out / ".eardrop-tmp-r9-0000cccc").mkdir()
        Worker(self.lib, lambda: self.s, lambda s: None).recover()
        self.assertTrue((kept / "minutes.md").is_file())
        self.assertFalse((self.out / ".eardrop-tmp-r9-0000cccc").exists())

    def test_keep_mark_failure_retried_logged_and_folder_survives(self):
        real = Path.write_bytes
        calls = []

        def failing(p, data):
            if p.name == pipeline.KEEP_MARK:
                calls.append(p)
                raise PermissionError(13, "denied")
            return real(p, data)

        with mock.patch.object(pipeline.os, "rename", side_effect=PermissionError(13, "denied")), \
                mock.patch.object(pipeline.time, "sleep"), \
                mock.patch.object(Path, "write_bytes", failing), \
                self.assertLogs("eardrop_pc", "WARNING") as logs:
            d = self.run_p(self.add("r1"))
        self.assertEqual(len(calls), 2)  # 한 번 더 시도한다
        self.assertTrue(any("표시" in m for m in logs.output), logs.output)
        self.assertFalse((d / pipeline.KEEP_MARK).exists())
        Worker(self.lib, lambda: self.s, lambda s: None).recover()
        self.assertTrue((d / "minutes.md").is_file())


# ---- 2. send_wav: 같은 파일이면 같은 recording_id, 실행을 넘어 이어올리기 ----
def load_send_wav():
    path = Path(__file__).resolve().parents[2] / "tools" / "send_wav.py"
    spec = importlib.util.spec_from_file_location("send_wav_prerelease", path)
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


class SendWavResumeTest(unittest.TestCase):
    def setUp(self):
        self.sw = load_send_wav()
        self.tmp = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, self.tmp, True)
        self.wav = self.tmp / "a.wav"
        make_wav(self.wav, secs=3)
        self.sha = hashlib.sha256(self.wav.read_bytes()).hexdigest()

    def test_file_digest_and_stable_id(self):
        sha, size = self.sw.file_digest(str(self.wav))
        self.assertEqual((sha, size), (self.sha, self.wav.stat().st_size))
        self.assertEqual(self.sw.pick_recording_id(sha, None, False), self.sha[:32])
        self.assertEqual(self.sw.pick_recording_id(sha, "my-id_1", False), "my-id_1")
        a, b = self.sw.pick_recording_id(sha, None, True), self.sw.pick_recording_id(sha, None, True)
        self.assertNotEqual(a, b)
        self.assertRegex(a, r"^[0-9a-f]{32}$")

    def test_bad_or_conflicting_id_options(self):
        for extra in (["--recording-id", "../x"], ["--recording-id", "a", "--new-id"]):
            with self.subTest(extra=extra), self.assertRaises(SystemExit) as cm, \
                    contextlib.redirect_stderr(io.StringIO()):
                self.sw.main([str(self.wav), "--url", "http://127.0.0.1:1", "--token", "t"] + extra)
            self.assertNotEqual(cm.exception.code, 0)

    def test_resume_across_two_runs(self):
        toks = TokenStore(self.tmp / "t.json")
        tok = toks.create("personal", "p")
        lib = Library(self.tmp / "lib.db")
        srv = ingest_http.make_server("127.0.0.1", 0, Ingest(self.tmp / "root", toks, lib), None)
        threading.Thread(target=srv.serve_forever, daemon=True).start()
        self.addCleanup(srv.server_close)
        self.addCleanup(srv.shutdown)
        argv = [str(self.wav), "--url", f"http://127.0.0.1:{srv.server_address[1]}", "--token", tok,
                "--chunk-mb", "0.01"]
        real = self.sw.call
        log = []

        def cut_after_two_puts(method, url, token, body=None, ctype="application/json"):
            if method == "PUT" and sum(1 for m, _ in log if m == "PUT") >= 2:
                raise ConnectionResetError("끊김")
            r = real(method, url, token, body, ctype)
            log.append((method, r))
            return r

        with mock.patch.object(self.sw, "call", cut_after_two_puts), \
                contextlib.redirect_stdout(io.StringIO()), self.assertRaises(ConnectionResetError):
            self.sw.main(argv)
        self.assertEqual(lib.list(), [])
        log.clear()

        def record(method, url, token, body=None, ctype="application/json"):
            r = real(method, url, token, body, ctype)
            log.append((method, r, len(body or b"")))
            return r

        with mock.patch.object(self.sw, "call", record), contextlib.redirect_stdout(io.StringIO()), \
                self.assertRaises(SystemExit) as cm:
            self.sw.main(argv)
        self.assertEqual(cm.exception.code, 0)
        start = log[0][1][1]
        self.assertGreater(start["offset"], 0)  # 0이 아니라 끊긴 곳부터
        sent = sum(n for m, _, n in log if m == "PUT")
        self.assertEqual(sent, self.wav.stat().st_size - start["offset"])
        recs = lib.list()
        self.assertEqual([r.rid for r in recs], [self.sha[:32]])
        self.assertEqual(hashlib.sha256(Path(recs[0].wav_path).read_bytes()).hexdigest(), self.sha)


# ---- 3. O1: ★ 는 그 시각을 포함하는 발언에 붙는다 ----
def mk(markers, **kw):
    base = dict(title="회의", mode="meeting", start_iso="2026-12-04T10:00:00", duration_s=20,
                utterances=[Utterance(0, 5, 1, "첫 발언"), Utterance(6, 9, 2, "둘째 발언"),
                            Utterance(12, 15, 1, "셋째 발언")],
                markers=markers, speaker_names={})
    base.update(kw)
    return Minutes(**base)


class MarkerAttachTest(unittest.TestCase):
    def test_marker_target_rule(self):
        u = mk([]).utterances
        self.assertEqual(render_md.marker_target(u, 2.0), 0)   # 발언 안
        self.assertEqual(render_md.marker_target(u, 0.0), 0)   # 시작 시각 = 포함
        self.assertEqual(render_md.marker_target(u, 5.0), 1)   # 끝 시각은 포함하지 않음 → 다음
        self.assertEqual(render_md.marker_target(u, 10.0), 2)  # 사이 → 다음
        self.assertIsNone(render_md.marker_target(u, 16.0))
        self.assertEqual(render_md.marked_indices(u, [2.0, 7.0, 10.0]), {0, 1, 2})

    def test_md_csv_html_use_containing_utterance(self):
        m = mk([2.0])
        md = render_md.render(m)
        self.assertIn("- ★ 00:02 첫 발언", md)
        rows = list(csv.reader(io.StringIO(render_csv.render(m))))
        self.assertEqual([r[5] for r in rows[1:]], ["★", "", ""])
        h = render_html.render(m)
        self.assertLess(h.index('class="marker"'), h.index('data-i="0"'))
        # 발언 사이(10초)는 다음 발언 앞
        h = render_html.render(mk([10.0]))
        self.assertLess(h.index('data-i="1"'), h.index('class="marker"'))
        self.assertLess(h.index('class="marker"'), h.index('data-i="2"'))
        # 마지막 발언 뒤는 끝에
        h = render_html.render(mk([16.0]))
        self.assertLess(h.index('data-i="2"'), h.index('class="marker"'))


# ---- 4. O2: .partial 정리 ----
class PartialCleanupTest(unittest.TestCase):
    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, self.tmp, True)
        self.root = self.tmp / "root"
        self.tokens = TokenStore(self.tmp / "t.json")
        self.tok = self.tokens.create("personal", "p")
        self.lib = Library(self.tmp / "lib.db")
        self.data = os.urandom(300_000)
        self.sha = hashlib.sha256(self.data).hexdigest()
        self.now = 2_000_000_000.0

    def ing(self):
        return Ingest(self.root, self.tokens, self.lib, clock=lambda: self.now)

    def upload(self, ing, rid="a" * 32, finish=True, data=None):
        data = self.data if data is None else data
        sha = hashlib.sha256(data).hexdigest()
        _, b = ing.start("personal", self.tok, {"recording_id": rid, "sha256": sha, "total_bytes": len(data)})
        ing.put("personal", self.tok, b["upload_id"], 0, data[:1000])
        if finish:
            ing.put("personal", self.tok, b["upload_id"], 1000, data[1000:])
            self.assertEqual(ing.finish("personal", self.tok, b["upload_id"], sha), (200, {"ok": True}))
        return b["upload_id"]

    def partial_files(self):
        return sorted(p.name for p in (self.root / ".partial").iterdir())

    def test_finish_removes_state_and_stays_idempotent(self):
        ing = self.ing()
        uid = self.upload(ing)
        self.assertEqual(self.partial_files(), [])
        self.assertEqual(ing.finish("personal", self.tok, uid, self.sha), (200, {"ok": True}))
        self.assertEqual(ing.finish("personal", self.tok, uid, self.sha.upper()), (200, {"ok": True}))
        self.assertEqual(ing.finish("personal", self.tok, uid, "0" * 64)[0], 422)
        self.assertEqual(ing.put("personal", self.tok, uid, 0, b"x"), (200, {"received": len(self.data)}))
        s, b = ing.start("personal", self.tok, {"recording_id": "a" * 32, "sha256": self.sha,
                                                "total_bytes": len(self.data)})
        self.assertEqual((s, b), (200, {"upload_id": uid, "offset": len(self.data), "done": True}))
        s, b = ing.start("personal", self.tok, {"recording_id": "a" * 32, "sha256": "f" * 64,
                                                "total_bytes": len(self.data)})
        self.assertEqual((s, b), (409, {"error": "id_conflict"}))
        self.assertEqual(ing.finish("meeting", self.tokens.create("meeting", "m"), uid, self.sha)[0], 410)
        self.assertEqual(len(self.lib.list()), 1)
        self.assertEqual(self.partial_files(), [])

    def test_startup_removes_only_old_abandoned_partials(self):
        ing = self.ing()
        old_uid = self.upload(ing, rid="old", finish=False)
        new_uid = self.upload(ing, rid="new", finish=False)
        self.upload(ing, rid="done1", data=b"y" * 2000)
        (self.root / ".partial" / ("f" * 32 + ".part")).write_bytes(b"orphan")
        old_t = self.now - PARTIAL_MAX_AGE_S - 60
        for p in (self.root / ".partial").iterdir():
            if p.name.startswith((old_uid, "f" * 32)):
                os.utime(p, (old_t, old_t))
        recent = self.now - PARTIAL_MAX_AGE_S + DAY
        for p in (self.root / ".partial").iterdir():
            if p.name.startswith(new_uid):
                os.utime(p, (recent, recent))
        done_before = sorted(p.name for p in (self.root / "personal").iterdir())
        self.ing()  # 시작할 때 정리
        self.assertEqual(self.partial_files(), sorted([new_uid + ".json", new_uid + ".part"]))
        self.assertEqual(sorted(p.name for p in (self.root / "personal").iterdir()), done_before)
        self.assertEqual(PARTIAL_MAX_AGE_S, 14 * DAY)

    def test_left_over_done_state_is_removed_at_startup(self):
        ing = self.ing()
        uid = self.upload(ing)
        st = {"mode": "personal", "rid": "a" * 32, "sha256": self.sha, "total": len(self.data), "done": True,
              "meta": {"recording_id": "a" * 32}}
        (self.root / ".partial" / (uid + ".json")).write_text(json.dumps(st), encoding="utf-8")
        ing2 = self.ing()
        self.assertEqual(self.partial_files(), [])
        self.assertEqual(ing2.finish("personal", self.tok, uid, self.sha), (200, {"ok": True}))


# ---- 5. O3: 완료된 건에 다른 해시로 finish = 422 (명세) ----
class SpecAlignmentTest(unittest.TestCase):
    def test_completed_finish_wrong_sha_is_422(self):
        tmp = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, tmp, True)
        toks = TokenStore(tmp / "t.json")
        tok = toks.create("personal", "p")
        ing = Ingest(tmp / "root", toks, Library(tmp / "lib.db"))
        data = b"z" * 5000
        sha = hashlib.sha256(data).hexdigest()
        _, b = ing.start("personal", tok, {"recording_id": "r", "sha256": sha, "total_bytes": len(data)})
        ing.put("personal", tok, b["upload_id"], 0, data)
        self.assertEqual(ing.finish("personal", tok, b["upload_id"], sha)[0], 200)
        self.assertEqual(ing.finish("personal", tok, b["upload_id"], "0" * 64), (422, {"error": "sha256_mismatch"}))


# ---- 6. O4: 버전 ----
class VersionTest(unittest.TestCase):
    def test_version_constant_cli_and_footer(self):
        self.assertEqual(eardrop_pc.__version__, "0.2.1")
        out = io.StringIO()
        with contextlib.redirect_stdout(out), self.assertRaises(SystemExit) as cm:
            app.main(["--version"])
        self.assertEqual(cm.exception.code, 0)
        self.assertIn("0.2.1", out.getvalue())
        self.assertRegex(pages.layout("t", "", "c"), r"<footer[^>]*>[^<]*eardrop-pc 0\.2\.1")


# ---- 7. O5: 홈·결과 화면의 한국어 시작 시각 ----
class KoreanDatePagesTest(UiBase):
    def test_home_and_results_show_korean_start(self):
        self.make_done_rec("r1")
        for path in ("/", "/results"):
            body = self.get(path)[2]
            self.assertIn("2026년 12월 4일(금) 10:00", body, path)
            self.assertNotIn("2026-12-04T10:00:00+09:00", body, path)


# ---- 8. O6: md 메모 줄바꿈 ----
class MemoLineBreakTest(unittest.TestCase):
    def test_memo_lines_are_hard_breaks(self):
        md = render_md.render(mk([], info={"memo": "첫 줄\n둘째 줄\n\n새 문단\n- 목록 아님"}))
        block = md.split("## 메모\n\n", 1)[1].split("\n\n## ", 1)[0]
        self.assertEqual(block, "첫 줄  \n둘째 줄\n\n새 문단  \n\\- 목록 아님")


# ---- 9. 기능 리뷰 M1·M2·M3·묶음 머리 시각 ----
class CsvGuardTest(unittest.TestCase):
    def test_formula_behind_whitespace_or_bom_is_guarded(self):
        for v in (" =1+1", "\u3000=1+1", "\ufeff=1", " \t+A1", "=1", "-2"):
            self.assertEqual(render_csv._cell(v), "'" + v, repr(v))
        for v in ("안녕", " 안녕", "\uff1d1", ""):
            self.assertEqual(render_csv._cell(v), v, repr(v))


class LocalHintTest(unittest.TestCase):
    def test_local_only_hint_marked_and_standalone_hint_kept(self):
        h = render_html.render(mk([]), save_url="/rec/r1/edits")
        self.assertRegex(h, r'<p class="hint wide local-only">아래 \[저장\]을 누르면')
        self.assertNotIn("[수정본 html 저장]으로 내려받으면", h)
        h2 = render_html.render(mk([]))
        self.assertNotIn("아래 [저장]", h2)
        self.assertNotIn("[수정본 html 저장]으로 내려받으면", h2)


class GroupHeadTimeTest(unittest.TestCase):
    def test_group_head_has_no_duplicate_time(self):
        h = render_html.render(mk([]))
        self.assertNotIn('class="gtime"', h)
        self.assertRegex(h, r'<span class="gwho" data-sp="1">화자 1</span></div><div class="stack">')
        from eardrop_pc.minutes import assets
        self.assertNotIn("gtime", assets.JS)


TRIM_JS = r"""
const A = require(process.argv[2]);
const cases = JSON.parse(require("fs").readFileSync(process.argv[3], "utf8"));
const out = {info: [], rename: [], att: [], strip: []};
cases.forEach(s => {
  out.info.push(A.cleanInfo({title: s, memo: s}));
  out.rename.push(A.applyRename({names: {}, moves: {}, speakers: [1], base: {}}, 1, s).names);
  out.att.push(A.parseAttendees(s + "," + s));
});
const asked = [];
A.stripLocalOnly({querySelectorAll(sel) { asked.push(sel); return []; }});
out.strip = asked;
process.stdout.write(JSON.stringify(out));
"""


@unittest.skipUnless(shutil.which("node"), "node 없음")
class TrimParityTest(unittest.TestCase):
    def test_python_and_js_trim_the_same_set(self):
        chars = [chr(c) for c in range(0x10000) if chr(c).isspace()] + ["\ufeff", "\u200b", "\u180e", "\x00"]
        cases = [c + "가" + c + "나" + c for c in chars]
        from eardrop_pc.minutes import assets
        with tempfile.TemporaryDirectory() as d:
            (Path(d) / "a.js").write_text(assets.JS, encoding="utf-8")
            (Path(d) / "t.js").write_text(TRIM_JS, encoding="utf-8")
            (Path(d) / "c.json").write_text(json.dumps(cases), encoding="utf-8")
            r = subprocess.run(["node", str(Path(d) / "t.js"), str(Path(d) / "a.js"), str(Path(d) / "c.json")],
                               capture_output=True, text=True, timeout=30)
        self.assertEqual(r.returncode, 0, r.stderr)
        o = json.loads(r.stdout)
        py_info = [edits.clean_info({"title": s, "memo": s}) for s in cases]
        py_rename = [{str(k): v for k, v in edits.rename_all(edits.Edits(), 1, s).names.items()} for s in cases]
        py_att = [edits.parse_attendees(s + "," + s) for s in cases]
        for i, c in enumerate(chars):
            with self.subTest(ch=hex(ord(c))):
                self.assertEqual(o["info"][i], py_info[i])
                self.assertEqual(o["rename"][i], py_rename[i])
                self.assertEqual(o["att"][i], py_att[i])
        # U+FEFF·U+0085 는 양쪽 모두 앞뒤에서 지운다
        self.assertEqual(edits.clean_info({"title": "\ufeff제목\x85"}), {"title": "제목"})
        self.assertIn(".local-only", o["strip"])


# ---- 10. 미뤄 둔 항목 ----
class TokenReadFailure503Test(unittest.TestCase):
    def test_unreadable_token_file_is_503_not_401(self):
        tmp = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, tmp, True)
        toks = TokenStore(tmp / "t.json")
        tok = toks.create("personal", "p")
        ing = Ingest(tmp / "root", toks, Library(tmp / "lib.db"))
        (tmp / "t.json").write_text('[{"label": "a", "sha', encoding="utf-8")  # 쓰는 중에 잘린 파일
        self.assertEqual(ing.check("personal", tok), (503, {"error": "unavailable"}))
        self.assertEqual(ing.start("personal", tok, {})[0], 503)
        self.assertIsNone(toks.verify(tok))  # 기존 동작(거부)은 그대로
        (tmp / "t.json").unlink()
        self.assertEqual(ing.check("personal", tok)[0], 401)  # 파일이 없으면 토큰도 없음


class WorkerFinallyTest(unittest.TestCase):
    def test_old_thread_finally_does_not_clobber_new_run(self):
        w = Worker(None, lambda: None, lambda s: None)
        newer = threading.Thread(target=lambda: None)
        w._thread = newer
        w._st = {"running": True, "rid": "r2", "stage": "전사", "progress": 0.5}
        w._cancel.set()
        w._run(["r1"])  # 이 스레드는 이미 주인이 아니다
        self.assertEqual(w.status(), {"running": True, "rid": "r2", "stage": "전사", "progress": 0.5})


class DoubleFinishRaceTest(unittest.TestCase):
    def test_part_moved_by_concurrent_finish_returns_ok(self):
        tmp = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, tmp, True)
        toks = TokenStore(tmp / "t.json")
        tok = toks.create("personal", "p")
        lib = Library(tmp / "lib.db")
        ing = Ingest(tmp / "root", toks, lib)
        data = b"q" * 4000
        sha = hashlib.sha256(data).hexdigest()
        _, b = ing.start("personal", tok, {"recording_id": "r", "sha256": sha, "total_bytes": len(data)})
        ing.put("personal", tok, b["upload_id"], 0, data)

        def other_finish_wins(path):
            other = Ingest(tmp / "root", toks, lib)
            self.assertEqual(other.finish("personal", tok, b["upload_id"], sha), (200, {"ok": True}))
            raise FileNotFoundError(2, "moved", str(path))

        with mock.patch.object(ing, "_hash_file", other_finish_wins):
            self.assertEqual(ing.finish("personal", tok, b["upload_id"], sha), (200, {"ok": True}))
        self.assertEqual(len(lib.list()), 1)


if __name__ == "__main__":
    unittest.main()
