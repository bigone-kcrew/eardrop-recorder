"""회의 정보(info), 한국어 날짜, CSV 내보내기, 말풍선 묶음 배치 시험."""
import csv
import io
import json
import re
import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path

from eardrop_pc import edits, pipeline
from eardrop_pc.merge import Utterance
from eardrop_pc.minutes import render_csv, render_html, render_md
from eardrop_pc.minutes.model import Minutes
from eardrop_pc.settings import Settings
from tests.test_minutes_html import parse, state_json
from tests.test_pipeline import Base, FakeDiar
from tests.test_ui import UiBase

EVIL = '<script>alert(1)</script>'


def mk(**kw):
    base = dict(title="주간 회의", mode="meeting", start_iso="2026-12-04T10:00:00",
                duration_s=3725, utterances=[
                    Utterance(0, 5, 1, "안녕하세요"),
                    Utterance(6, 9, 1, "이어서 말합니다"),
                    Utterance(190, 200, 2, "예산을 확정합시다"),
                    Utterance(300, 310, None, "음"),
                    Utterance(400, 410, 3, "세 번째 화자"),
                ], markers=[192.0], speaker_names={1: "김대리"}, summary=None, audio_rel=None)
    base.update(kw)
    return Minutes(**base)


class InfoValidationTests(unittest.TestCase):
    def test_clean_info_caps_control_chars_and_types(self):
        raw = {"title": "  회의\x07명\n둘째 줄\t끝 ", "location": "3층" * 300,
               "attendees": "김\x00철수,\r\n이영희", "memo": "첫 줄\r\n둘째\x1b 줄\n" + "가" * 6000,
               "unknown": "x", "extra": 5}
        c = edits.clean_info(raw)
        self.assertEqual(c["title"], "회의명 둘째 줄 끝")
        self.assertEqual(len(c["location"]), 200)
        self.assertEqual(c["attendees"], "김철수,\n이영희")
        self.assertTrue(c["memo"].startswith("첫 줄\n둘째 줄\n"))
        self.assertEqual(len(c["memo"]), 5000)
        self.assertNotIn("unknown", c)
        self.assertEqual(set(edits.INFO_CAPS), {"title", "location", "attendees", "memo"})
        self.assertEqual(edits.INFO_CAPS, {"title": 200, "location": 200, "attendees": 1000, "memo": 5000})
        self.assertEqual(len(edits.clean_info({"attendees": "가" * 2000})["attendees"]), 1000)
        # 문자열이 아니거나 빈 값은 버린다
        self.assertEqual(edits.clean_info({"title": 5, "location": None, "memo": "   "}), {})
        self.assertEqual(edits.clean_info("x"), {})

    def test_parse_attendees(self):
        self.assertEqual(edits.parse_attendees("김철수, 이영희\n 박과장 ,,\n"), ["김철수", "이영희", "박과장"])
        self.assertEqual(edits.parse_attendees(""), [])

    def test_info_round_trip_and_atomic(self):
        with tempfile.TemporaryDirectory() as d:
            d = Path(d)
            e = edits.Edits(names={1: "김"}, moves={0: 2}, info={"title": "새 제목", "memo": "메모"})
            edits.save(d, e)
            self.assertEqual(json.loads((d / "info.json").read_text(encoding="utf-8")),
                             {"title": "새 제목", "memo": "메모"})
            self.assertEqual(edits.load(d), e)
            self.assertEqual([p.name for p in d.iterdir() if p.suffix == ".tmp"], [])
            # 손으로 망가뜨린 파일은 걸러서 읽는다
            (d / "info.json").write_text('{"title": 3, "location": "회의실\\u0007", "x": 1}', encoding="utf-8")
            self.assertEqual(edits.load(d).info, {"location": "회의실"})
            (d / "info.json").write_text("not json", encoding="utf-8")
            self.assertEqual(edits.load(d).info, {})

    def test_rename_and_move_keep_info(self):
        e = edits.Edits(info={"title": "t"})
        self.assertEqual(edits.rename_all(e, 1, "a").info, {"title": "t"})
        self.assertEqual(edits.move_many(e, [0], 2).info, {"title": "t"})


class KoreanDateTests(unittest.TestCase):
    def test_fmt_date_ko(self):
        self.assertEqual(render_md.fmt_date_ko("2026-12-04T10:00:00"), "2026년 12월 4일(금) 10:00")
        # 시간대가 붙어도 변환하지 않고 기록된 현지 값을 쓴다
        self.assertEqual(render_md.fmt_date_ko("2026-12-06T09:05:00+09:00"), "2026년 12월 6일(일) 09:05")
        self.assertEqual(render_md.fmt_date_ko("2026-11-30T23:59:59Z"), "2026년 11월 30일(월) 23:59")
        self.assertEqual(render_md.fmt_date_ko("시각 모름"), "시각 모름")
        self.assertEqual(render_md.fmt_date_ko(""), "")

    def test_abs_clock(self):
        self.assertEqual(render_md.abs_clock("2026-12-04T10:00:00+09:00", 190.7), "10:03:10")
        self.assertEqual(render_md.abs_clock("2026-12-04T23:59:00", 120), "12월 5일 00:01:00")
        self.assertIsNone(render_md.abs_clock("bad", 5))

    def test_md_header_lines(self):
        md = render_md.render(mk())
        self.assertIn("- 날짜: 2026년 12월 4일(금) 10:00", md)
        self.assertIn("- 화자: 김대리, 화자 2, 화자 3", md)
        self.assertNotIn("장소", md)
        self.assertNotIn("참석자(입력)", md)
        self.assertNotIn("## 메모", md)
        md = render_md.render(mk(start_iso="unknown-time"))
        self.assertIn("- 날짜: unknown-time", md)

    def test_md_info_lines_only_when_set(self):
        md = render_md.render(mk(info={"title": "새 제목 #1", "location": "본관 3층",
                                       "attendees": "김철수, 이영희\n박과장", "memo": "첫 줄\n- 둘째"}))
        lines = md.splitlines()
        self.assertEqual(lines[0], "# 새 제목 \\#1")
        head = lines[2:8]
        self.assertEqual([l.split(":")[0] for l in head],
                         ["- 날짜", "- 길이", "- 구분", "- 장소", "- 참석자(입력)", "- 화자"])
        self.assertIn("- 장소: 본관 3층", md)
        self.assertIn("- 참석자(입력): 김철수, 이영희, 박과장", md)
        self.assertIn("## 메모\n\n첫 줄  \n\\- 둘째\n", md)  # 줄바꿈 유지(공백 두 칸)
        self.assertLess(md.index("## 메모"), md.index("## 전체 전사"))

    def test_html_header_date_and_time_tooltips(self):
        h = render_html.render(mk(audio_rel="a.wav"))
        self.assertIn("2026년 12월 4일(금) 10:00", h)
        self.assertRegex(h, r'<button type="button" class="time" data-t="190(\.0)?"[^>]*title="실제 시각 10:03:10"')
        h2 = render_html.render(mk())
        self.assertRegex(h2, r'<span class="time" title="실제 시각 10:03:10">03:10</span>')
        h3 = render_html.render(mk(start_iso="bad"))
        self.assertNotIn("실제 시각", h3)


class CsvTests(unittest.TestCase):
    def rows(self, text):
        return list(csv.reader(io.StringIO(text)))

    def test_header_rows_markers_and_crlf(self):
        text = render_csv.render(mk(start_iso="2026-12-04T10:00:00+09:00"))
        self.assertIn("\r\n", text)
        self.assertNotIn("﻿", text)  # BOM 은 파일로 쓸 때 붙인다
        rows = self.rows(text)
        self.assertEqual(rows[0], ["날짜", "시작시각(경과)", "절대시각", "화자", "내용", "마커"])
        self.assertEqual(len(rows), 6)
        self.assertEqual(rows[1], ["2026-12-04", "00:00", "10:00:00", "김대리", "안녕하세요", ""])
        # ★ 192초는 그 시각을 포함하는 발언(190~200초)에 표시 — md·html 과 같은 규칙
        self.assertEqual(rows[3], ["2026-12-04", "03:10", "10:03:10", "화자 2", "예산을 확정합시다", "★"])
        self.assertEqual([r[5] for r in rows[1:]], ["", "", "★", "", ""])

    def test_unparsable_start(self):
        rows = self.rows(render_csv.render(mk(start_iso="모름")))
        self.assertEqual(rows[1][:3], ["모름", "00:00", ""])

    def test_injection_guard(self):
        utts = [Utterance(0, 1, 1, t) for t in ("=1+1", "+cmd", "-2", "@SUM(A1)", "\tx", "\rx", "보통 =1")]
        rows = self.rows(render_csv.render(mk(utterances=utts, markers=[],
                                              speaker_names={1: "=HYPERLINK(\"x\")"})))
        self.assertEqual([r[4] for r in rows[1:]],
                         ["'=1+1", "'+cmd", "'-2", "'@SUM(A1)", "'\tx", "'\rx", "보통 =1"])
        self.assertTrue(all(r[3] == "'=HYPERLINK(\"x\")" for r in rows[1:]))

    def test_multiline_text_quoted(self):
        rows = self.rows(render_csv.render(mk(utterances=[Utterance(0, 1, 1, 'a,"b"\nc')], markers=[])))
        self.assertEqual(rows[1][4], 'a,"b"\nc')


class GroupingTests(unittest.TestCase):
    def g(self, sps):
        return [(x["sp"], x["side"], x["items"])
                for x in render_html.group_utterances([{"i": i, "sp": s} for i, s in enumerate(sps)])]

    def test_consecutive_merge_and_alternate_sides(self):
        self.assertEqual(self.g([1, 1, 2, 2, 1]),
                         [(1, "left", [0, 1]), (2, "right", [2, 3]), (1, "left", [4])])

    def test_three_speakers_and_unknown(self):
        self.assertEqual(self.g([5, None, None, 2, 7, 5, 4]),
                         [(5, "left", [0]), (None, "left", [1, 2]), (2, "right", [3]),
                          (7, "left", [4]), (5, "left", [5]), (4, "right", [6])])

    def test_empty(self):
        self.assertEqual(self.g([]), [])

    def test_after_move(self):
        u = mk().utterances
        e = edits.Edits(moves={2: 1})
        sps = [x.speaker for x in edits.apply(u, e)]
        self.assertEqual(self.g(sps), [(1, "left", [0, 1, 2]), (None, "left", [3]), (3, "right", [4])])

    def test_server_html_is_grouped(self):
        h = render_html.render(mk(audio_rel="a.wav"))
        grps = re.findall(r'<div class="grp ([a-z]+) (sp-[a-z0-9]+)" data-sp="([0-9]*)">', h)
        self.assertEqual(grps, [("left", "sp-1", "1"), ("right", "sp-2", "2"),
                                ("left", "sp-none", ""), ("left", "sp-3", "3")])  # 3번째 화자 → 왼쪽
        # 묶음 머리: 화자 이름만(시각은 발언 줄에만 — 첫 발언 시각과 겹치지 않게)
        self.assertRegex(h, r'<span class="gwho" data-sp="1">김대리</span></div>')
        # 발언 줄마다 시각 버튼과 선택 상자가 따로 있다
        p = parse(h)
        self.assertEqual(len([1 for k, _ in p.items if k == "bubble"]), 5)
        self.assertEqual(len(re.findall(r'class="sel"', h)), 5)
        self.assertEqual(len(re.findall(r'<button type="button" class="time"', h)), 5)
        # ★ 192초는 그 시각을 포함하는 190~200초 발언 바로 앞
        self.assertEqual([k for k, _ in p.items], ["bubble", "bubble", "marker", "bubble", "bubble", "bubble"])

    def test_marker_inside_group_stays_inline(self):
        h = render_html.render(mk(markers=[5.5]))
        grp0 = h.split('<div class="grp ')[1]
        self.assertIn('class="marker"', grp0)
        self.assertLess(grp0.index('data-i="0"'), grp0.index('class="marker"'))
        self.assertLess(grp0.index('class="marker"'), grp0.index('data-i="1"'))


class InfoHtmlTests(unittest.TestCase):
    def test_info_card_and_title_override(self):
        e = edits.Edits(info={"title": "바뀐 제목", "location": "본관", "attendees": "김철수, 이영희",
                              "memo": "메모 내용"})
        h = render_html.render(mk(), e, save_url="/rec/r1/edits")
        self.assertIn("<title>바뀐 제목</title>", h)
        self.assertRegex(h, r'<h1 id="title-text" data-base="주간 회의">바뀐 제목</h1>')
        for i in ("info", "info-title", "info-location", "info-attendees", "info-memo", "info-toggle"):
            self.assertIn(f'id="{i}"', h)
        self.assertIn("회의 정보", h)
        self.assertIn("참석자(입력)", h)
        self.assertIn('<span class="lbl">화자</span>', h)
        self.assertRegex(h, r'<input[^>]*id="info-title"[^>]*maxlength="200"[^>]*value="바뀐 제목"')
        self.assertRegex(h, r'<textarea[^>]*id="info-memo"[^>]*maxlength="5000"[^>]*>메모 내용</textarea>')
        _, st = state_json(h)
        self.assertEqual(st["info"]["location"], "본관")
        # 로컬 화면(저장 주소 있음)은 입력 상태로, 단독 파일은 읽기 상태로 시작
        self.assertRegex(h, r'<section id="info" class="info editing"')
        self.assertRegex(render_html.render(mk(), e), r'<section id="info" class="info"')

    def test_info_fields_escaped(self):
        e = edits.Edits(info={k: EVIL + k for k in ("title", "location", "attendees", "memo")})
        h = render_html.render(mk(), e, save_url="/rec/r1/edits")
        raw, st = state_json(h)
        outside = h.replace(raw, "")
        self.assertNotIn("<script>alert", outside)
        self.assertNotIn("<", raw)
        self.assertEqual(len(re.findall(r"<script", h)), 2)
        self.assertEqual(st["info"]["memo"], EVIL + "memo")
        md = render_md.render(mk(info=e.info))
        self.assertNotIn("<script>", md)

    def test_empty_info_shows_placeholder(self):
        h = render_html.render(mk())
        self.assertIn("<title>주간 회의</title>", h)
        self.assertIn("입력된 회의 정보가 없습니다", h)


GROUP_JS = r"""
const A = require(process.argv[2]);
const cases = JSON.parse(require("fs").readFileSync(process.argv[3], "utf8"));
const out = {};
out.groups = cases.groups.map(c => A.groupUtterances(c));
out.info = cases.info.map(c => A.cleanInfo(c));
let s = {names: {}, moves: {}, speakers: [1], base: {}, info: {}};
s = A.applyInfo(s, {title: " 제목 ", memo: "a\r\nb"});
out.ser = JSON.parse(A.serializeState(s));
// 옮긴 뒤 다시 묶기: data-sp 목록으로 다시 계산한다
let st = {names: {}, moves: {}, speakers: [1, 2, 3], base: {}};
st = A.applyMove(st, [2], 1);
const base = [1, 1, 2, null, 3];
out.afterMove = A.groupUtterances(base.map((sp, i) => ({i: i, sp: (st.moves[String(i)] !== undefined ? st.moves[String(i)] : sp)})));
process.stdout.write(JSON.stringify(out));
"""


@unittest.skipUnless(shutil.which("node"), "node 없음")
class JsAgreementTests(unittest.TestCase):
    CASES = {
        "groups": [
            [{"i": i, "sp": s} for i, s in enumerate([1, 1, 2, 2, 1])],
            [{"i": i, "sp": s} for i, s in enumerate([5, None, None, 2, 7, 5, 4])],
            [],
            [{"i": 3, "sp": None}],
            [{"i": i, "sp": s} for i, s in enumerate([2, 2, 2, 9, 9, 2, 1, 1])],
        ],
        "info": [
            {"title": "  회의\x07명\n둘째 줄\t끝 ", "location": "3층" * 300,
             "attendees": "김\x00철수,\r\n이영희", "memo": "첫 줄\r\n둘째\x1b 줄\n" + "가" * 6000,
             "unknown": "x"},
            {"title": 5, "location": None, "memo": "   "},
            {"title": "😀" * 300},
        ],
    }

    def run_js(self):
        from eardrop_pc.minutes import assets
        with tempfile.TemporaryDirectory() as d:
            mod = Path(d) / "assets.js"
            mod.write_text(assets.JS, encoding="utf-8")
            t = Path(d) / "t.js"
            t.write_text(GROUP_JS, encoding="utf-8")
            c = Path(d) / "cases.json"
            c.write_text(json.dumps(self.CASES, ensure_ascii=False), encoding="utf-8")
            r = subprocess.run(["node", str(t), str(mod), str(c)], capture_output=True, text=True, timeout=30)
            self.assertEqual(r.returncode, 0, r.stderr)
            return json.loads(r.stdout)

    def test_js_grouping_matches_python(self):
        o = self.run_js()
        self.assertEqual(o["groups"], [render_html.group_utterances(c) for c in self.CASES["groups"]])
        self.assertEqual(o["afterMove"], [{"sp": 1, "side": "left", "items": [0, 1, 2]},
                                          {"sp": None, "side": "left", "items": [3]},
                                          {"sp": 3, "side": "right", "items": [4]}])

    def test_js_clean_info_matches_python(self):
        o = self.run_js()
        self.assertEqual(o["info"], [edits.clean_info(c) for c in self.CASES["info"]])
        self.assertEqual(o["ser"]["info"], {"title": "제목", "memo": "a\nb"})

    def test_server_html_grouping_matches_js(self):
        m = mk(utterances=[Utterance(i, i + 1, s, "x") for i, s in enumerate([2, 2, None, 1, 1, 2, 3])])
        h = render_html.render(m)
        server = []
        for chunk in h.split('<div class="grp ')[1:]:
            side = chunk.split(" ", 1)[0]
            sp = re.search(r'data-sp="([0-9]*)"', chunk).group(1)
            items = [int(x) for x in re.findall(r'<div class="bubble[^"]*" data-i="(\d+)"', chunk)]
            server.append({"sp": int(sp) if sp else None, "side": side, "items": items})
        cases = dict(self.CASES)
        cases["groups"] = [[{"i": i, "sp": u.speaker} for i, u in enumerate(m.utterances)]]
        self.CASES = cases
        o = self.run_js()
        self.assertEqual(o["groups"][0], server)


class PipelineFeatureTests(Base):
    def test_process_writes_csv_with_bom(self):
        d = self.run_p(self.add(markers=[1.0]), diar=FakeDiar())
        raw = (d / "transcript.csv").read_bytes()
        self.assertTrue(raw.startswith(b"\xef\xbb\xbf"))
        text = raw.decode("utf-8-sig")
        self.assertIn("\r\n", text)
        self.assertNotIn("\r\r\n", text)
        rows = list(csv.reader(io.StringIO(text)))
        self.assertEqual(rows[0][0], "날짜")
        self.assertEqual(len(rows), 3)
        self.assertEqual(rows[1][5], "★")
        self.assertEqual([r[5] for r in rows[1:]], ["★", ""])  # ★ 1초 → 그 시각을 포함하는 첫 발언(0~2초)

    def test_rerender_applies_info_and_edits_to_all_outputs(self):
        d = self.run_p(self.add(), diar=FakeDiar())
        tx = (d / "transcript.json").read_bytes()
        edits.save(d, edits.Edits(names={1: "김철수"}, moves={1: 1},
                                  info={"title": "예산 회의", "location": "본관"}))
        pipeline.rerender(d, self.s)
        md = (d / "minutes.md").read_text(encoding="utf-8")
        self.assertTrue(md.startswith("# 예산 회의\n"))
        self.assertIn("- 장소: 본관", md)
        self.assertNotIn("참석자(입력)", md)
        self.assertIn("<title>예산 회의</title>", (d / "minutes.html").read_text(encoding="utf-8"))
        rows = list(csv.reader(io.StringIO((d / "transcript.csv").read_bytes().decode("utf-8-sig"))))
        self.assertEqual([r[3] for r in rows[1:]], ["김철수", "김철수"])
        self.assertEqual((d / "transcript.json").read_bytes(), tx)
        self.assertEqual(d.name, "2026-12-04_1000_회의")  # 폴더 이름은 그대로
        self.assertEqual(sorted(p.name for p in d.iterdir() if p.suffix == ".tmp"), [])


class UiFeatureTests(UiBase):
    def test_post_info_saves_and_rerenders(self):
        folder = self.make_done_rec("r1")
        tx = (folder / "transcript.json").read_bytes()
        info = {"title": "새 제목 " + EVIL, "location": "회의실\x07", "attendees": "김, 이",
                "memo": "메모", "unknown": "무시"}
        st, _, body = self.post_json("/rec/r1/edits", {"names": {}, "moves": {}, "info": info})
        self.assertEqual(st, 200, body)
        saved = json.loads((folder / "info.json").read_text(encoding="utf-8"))
        self.assertEqual(saved, {"title": "새 제목 " + EVIL, "location": "회의실", "attendees": "김, 이",
                                 "memo": "메모"})
        md = (folder / "minutes.md").read_text(encoding="utf-8")
        self.assertIn("- 참석자(입력): 김, 이", md)
        self.assertNotIn("<script>", md)
        self.assertEqual((folder / "transcript.json").read_bytes(), tx)
        st, _, page = self.get("/rec/r1/minutes")
        self.assertIn('value="새 제목 &lt;script&gt;', page)
        self.assertNotIn(EVIL, page.split('id="eardrop-state"')[0])
        # info 없이 보내면 기존 회의 정보는 유지된다
        self.assertEqual(self.post_json("/rec/r1/edits", {"names": {"1": "김"}, "moves": {}})[0], 200)
        self.assertEqual(json.loads((folder / "info.json").read_text(encoding="utf-8"))["memo"], "메모")
        # 빈 정보로 보내면 지운다
        self.assertEqual(self.post_json("/rec/r1/edits", {"names": {}, "moves": {}, "info": {}})[0], 200)
        self.assertEqual(json.loads((folder / "info.json").read_text(encoding="utf-8")), {})

    def test_post_info_invalid_400(self):
        folder = self.make_done_rec("r1")
        before = (folder / "minutes.md").read_bytes()
        for bad in ({"info": []}, {"info": "제목"}, {"info": {"title": 5}}, {"info": {"memo": ["a"]}}):
            st, _, _ = self.post_json("/rec/r1/edits", dict(bad, names={}, moves={}))
            self.assertEqual(st, 400, bad)
        self.assertEqual((folder / "minutes.md").read_bytes(), before)

    def test_csv_route_and_results_link(self):
        folder = self.make_done_rec("r1")
        st, h, body = self.get("/rec/r1/transcript.csv")
        self.assertEqual(st, 200)
        self.assertTrue(h["Content-Type"].startswith("text/csv"))
        self.assertIn("attachment", h["Content-Disposition"])
        self.assertIn("날짜", body)
        st, _, page = self.get("/results")
        self.assertIn('href="/rec/r1/transcript.csv"', page)
        self.assertIn("transcript.csv", page)
        # 예전 폴더처럼 csv 가 없어도 내려받을 수 있다
        (folder / "transcript.csv").unlink()
        st, _, body = self.get("/rec/r1/transcript.csv")
        self.assertEqual(st, 200)
        self.assertIn("날짜", body)
        self.assertEqual(self.get("/rec/nope/transcript.csv")[0], 404)

    def test_results_page_uses_info_title(self):
        folder = self.make_done_rec("r1")
        edits.save(folder, edits.Edits(info={"title": "입력한 제목"}))
        self.assertIn("입력한 제목", self.get("/results")[2])


if __name__ == "__main__":
    unittest.main()
