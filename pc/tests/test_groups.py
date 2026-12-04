"""소속(그룹)·간사·색 팔레트 시험 (pc-v0.2.0 Task A)."""
import csv
import hashlib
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
from tests.test_features import EVIL, mk
from tests.test_minutes_html import state_json
from tests.test_pipeline import Base, FakeDiar
from tests.test_ui import UiBase

GROUPS = [{"id": "g1", "name": "기획팀", "short": "", "color": "blue"},
          {"id": "g2", "name": "재무 및 회계 담당 부서", "short": "재무", "color": "red"},
          {"id": "g3", "name": "외부 자문단", "short": "", "color": "yellow"}]


def g(items, groups=None, roles=None):
    out = render_html.group_utterances([{"i": i, "sp": s} for i, s in enumerate(items)], groups, roles)
    return [(x["sp"], x["side"], x["items"]) for x in out]


def server_groups(h):
    out = []
    for chunk in h.split('<div class="grp ')[1:]:
        side = chunk.split(" ", 1)[0]
        sp = re.search(r'data-sp="([0-9]*)"', chunk).group(1)
        items = [int(x) for x in re.findall(r'<div class="bubble[^"]*" data-i="(\d+)"', chunk)]
        out.append({"sp": int(sp) if sp else None, "side": side, "items": items})
    return out


class PaletteTests(unittest.TestCase):
    def test_palette_is_fixed_ten_swatches(self):
        self.assertEqual(list(edits.PALETTE), ["red", "orange", "yellow", "green", "blue", "indigo",
                                               "violet", "black", "white", "gray"])
        self.assertEqual(set(edits.PALETTE_KO), set(edits.PALETTE))
        for k, hx in edits.PALETTE.items():
            self.assertRegex(hx, r"^#[0-9a-f]{6}$", k)

    def test_text_on_every_swatch_is_readable(self):
        for k, hx in edits.PALETTE.items():
            on = edits.text_on(k)
            self.assertIn(on, (edits.TEXT_DARK, edits.TEXT_LIGHT))
            self.assertGreaterEqual(edits.contrast(hx, on), 4.5, k)
        self.assertEqual(edits.text_on("white"), edits.TEXT_DARK)
        self.assertEqual(edits.text_on("black"), edits.TEXT_LIGHT)
        self.assertEqual(edits.text_on("yellow"), edits.TEXT_DARK)
        self.assertAlmostEqual(edits.contrast("#000000", "#ffffff"), 21.0, places=3)

    def test_css_has_class_per_swatch_with_text_color(self):
        from eardrop_pc.minutes import assets
        for k, hx in edits.PALETTE.items():
            self.assertIn(f".pc-{k}{{--c:{hx};--on:{edits.text_on(k)}}}", assets.CSS)


class CleanTests(unittest.TestCase):
    def test_clean_groups(self):
        raw = [{"id": "g1", "name": "  기획\x07팀\n둘째 ", "short": " 기획 ", "color": "blue"},
               {"id": "g1", "name": "중복 id", "color": "red"},          # 같은 id 는 버림
               {"id": "bad id!", "name": "x", "color": "red"},          # id 형식
               {"id": "g3", "name": "   ", "color": "red"},             # 빈 이름
               {"id": "g4", "name": "가" * 60, "short": "나" * 20, "color": "#ff0000"},  # 팔레트 밖 색
               "문자열", None, {"id": 5, "name": "x"}]
        c = edits.clean_groups(raw)
        self.assertEqual(c[0], {"id": "g1", "name": "기획팀 둘째", "short": "기획", "color": "blue"})
        self.assertEqual(c[1], {"id": "g4", "name": "가" * 40, "short": "나" * 8, "color": "gray"})
        self.assertEqual(len(c), 2)
        self.assertEqual(edits.clean_groups("x"), [])
        self.assertEqual(edits.clean_groups(None), [])
        many = [{"id": f"g{i}", "name": f"n{i}", "color": "red"} for i in range(50)]
        self.assertEqual(len(edits.clean_groups(many)), edits.MAX_GROUPS)

    def test_clean_roles_drops_unknown_groups_and_colors(self):
        raw = {"1": {"name": "무시", "group": "g1", "color": "red", "facilitator": True},
               "2": {"group": "nope", "color": "#123456", "facilitator": "yes"},  # 모두 무효 → 항목 없음
               "3": {"group": "g2"}, 4: {"facilitator": True}, "x": {"group": "g1"},
               "-1": {"group": "g1"}, "5000": {"group": "g1"}, "6": "문자열"}
        c = edits.clean_roles(raw, GROUPS)
        self.assertEqual(c, {1: {"group": "g1", "color": "red", "facilitator": True},
                             3: {"group": "g2", "color": None, "facilitator": False},
                             4: {"group": None, "color": None, "facilitator": True}})
        self.assertEqual(edits.clean_roles([], GROUPS), {})

    def test_group_tag(self):
        self.assertEqual(edits.group_tag(GROUPS[0]), "기획팀")
        self.assertEqual(edits.group_tag(GROUPS[1]), "재무")  # 약칭 우선
        self.assertEqual(edits.group_tag(GROUPS[2]), "외부 자문단"[:4] + "…")
        self.assertEqual(edits.group_tag({"name": "다섯글자임", "short": ""}), "다섯글자임")


class SideTests(unittest.TestCase):
    def test_no_layout_is_old_alternation(self):
        self.assertEqual(g([1, 1, 2, None, 3]), g([1, 1, 2, None, 3], [], {}))
        self.assertEqual(g([1, 1, 2, None, 3]),
                         [(1, "left", [0, 1]), (2, "right", [2]), (None, "left", [3]), (3, "left", [4])])

    def test_side_by_group_order_not_first_speaker(self):
        roles = {1: {"group": "g2"}, 2: {"group": "g1"}, 3: {"group": "g3"}, 4: {"group": "g2"}}
        # 화자 1(2번째 소속)이 먼저 말해도 오른쪽, 화자 2(1번째 소속)는 왼쪽, 3번째 소속은 다시 왼쪽
        self.assertEqual(g([1, 2, 3, 4], GROUPS, roles),
                         [(1, "right", [0]), (2, "left", [1]), (3, "left", [2]), (4, "right", [3])])

    def test_neutral_facilitator_center(self):
        roles = {5: {"facilitator": True}, 1: {"group": "g1"}}
        self.assertEqual(g([5, 1, 5, None], GROUPS, roles),
                         [(5, "center", [0]), (1, "left", [1]), (5, "center", [2]), (None, "left", [3])])

    def test_facilitator_in_group_takes_group_side(self):
        roles = {5: {"group": "g2", "facilitator": True}}
        self.assertEqual(g([5], GROUPS, roles), [(5, "right", [0])])

    def test_ungrouped_speakers_alternate_by_appearance(self):
        roles = {1: {"group": "g1"}}
        # 소속 없는 화자 7, 8 은 그들끼리 나온 순서대로 왼·오
        self.assertEqual(g([1, 7, 8, 7], GROUPS, roles),
                         [(1, "left", [0]), (7, "left", [1]), (8, "right", [2]), (7, "left", [3])])

    def test_unknown_group_id_falls_back(self):
        self.assertEqual(g([1, 2], GROUPS, {1: {"group": "zz"}}), g([1, 2]))


LAYOUT = edits.Edits(names={2: "이과장"}, groups=GROUPS,
                     roles={1: {"group": "g2", "color": None, "facilitator": False},
                            2: {"group": "g1", "color": "green", "facilitator": False},
                            3: {"group": None, "color": None, "facilitator": True}})


class HtmlTests(unittest.TestCase):
    def test_backward_compat_outputs_identical(self):
        # 이 기능 전 코드로 만든 결과의 해시(소속·간사 정보가 없는 예전 폴더)
        m = mk(info={"title": "t", "attendees": "김, 이"})
        sha = lambda s: hashlib.sha256(s.encode()).hexdigest()
        self.assertEqual(sha(render_md.render(m)),
                         "e1f108a8fa8e7ee2094ef9e5dfb6f8d8328cebf0b813e825c85cae4f54d32569")
        self.assertEqual(sha(render_csv.render(m)),
                         "251e3607cf7bbc0cf985b6d011ba0ce586e77d895b508bc15692f6c3a2353f5d")
        x = render_html.render(m, edits.Edits(names={2: "이과장"}, moves={4: 2}))
        start = x.index('<div id="transcript"')
        self.assertEqual(sha(x[start:x.index("</section>", start)]),
                         "3fa9e411453c00e49e07b63a8c1e795da22d5ba1331ce68c0ca9c62e632c633b")

    def test_grouped_html(self):
        h = render_html.render(mk(), LAYOUT)
        self.assertEqual([(x["sp"], x["side"]) for x in server_groups(h)],
                         [(1, "right"), (2, "left"), (None, "left"), (3, "center")])
        # 소속 태그(약칭 우선), 소속 색, 간사 배지, 화자 색
        self.assertRegex(h, r'<div class="grp right sp-1" data-sp="1"><div class="ghead">'
                            r'<span class="gtag pc-red" title="재무 및 회계 담당 부서">재무</span>')
        self.assertRegex(h, r'<div class="grp left sp-2 pc-green" data-sp="2"><div class="ghead">'
                            r'<span class="gtag pc-blue" title="기획팀">기획팀</span>')
        self.assertRegex(h, r'<div class="grp center sp-3 pc-violet fac" data-sp="3">')
        self.assertRegex(h, r'<span class="gwho" data-sp="3">화자 3</span><span class="fac-badge">간사</span>')
        self.assertRegex(h, r'<div class="bubble sp-2 pc-green" data-i="2"')
        _, st = state_json(h)
        self.assertEqual(st["groups"], GROUPS)
        self.assertEqual(st["roles"]["3"], {"group": None, "color": None, "facilitator": True})

    def test_editor_controls_and_legend_grouped(self):
        h = render_html.render(mk(), LAYOUT, save_url="/rec/r1/edits")
        for i in ("groups", "group-list", "group-add", "legend"):
            self.assertIn(f'id="{i}"', h)
        self.assertEqual(re.findall(r'<li class="grow" data-g="([^"]+)"', h), ["g1", "g2", "g3"])
        for k, ko in edits.PALETTE_KO.items():
            self.assertIn(f'<option value="{k}">{ko}</option>', h)
        # 범례는 소속 순서대로 묶이고, 소속 없는 화자는 마지막
        secs = re.findall(r'<section class="leg-sec" data-g="([^"]*)"', h)
        self.assertEqual(secs, ["g1", "g2", "g3", ""])
        legend = h[h.index('id="legend"'):h.index('id="transcript"')]
        order = re.findall(r'<li class="leg [^"]*" data-sp="(\d+)"', legend)
        self.assertEqual(order, ["2", "1", "3"])
        self.assertRegex(legend, r'<select class="role-group" data-sp="1"[^>]*>.*?'
                                 r'<option value="g2" selected>')
        self.assertRegex(legend, r'<input type="checkbox" class="role-fac" data-sp="3"[^>]*checked>')
        self.assertRegex(legend, r'<select class="role-color" data-sp="2"[^>]*>.*?'
                                 r'<option value="green" selected>')

    def test_group_names_escaped(self):
        e = edits.Edits(groups=[{"id": "g1", "name": EVIL, "short": "", "color": "red"}],
                        roles={1: {"group": "g1", "color": None, "facilitator": False}})
        h = render_html.render(mk(), e)
        raw, _ = state_json(h)
        self.assertNotIn("<script>alert", h.replace(raw, ""))
        md = render_md.render(mk(groups=e.groups, roles=e.roles))
        self.assertNotIn("<script>", md)

    def test_downloaded_copy_drops_save_edited_button(self):
        from eardrop_pc.minutes import assets
        self.assertIn("#save-edited", re.search(r"var LOCAL_ONLY = \[(.*?)\];", assets.JS, re.S).group(1))
        self.assertIn('id="save-edited"', render_html.render(mk()))  # 원본 파일에는 있다


class MdCsvTests(unittest.TestCase):
    def m(self):
        return mk(groups=LAYOUT.groups, roles=LAYOUT.roles, speaker_names={1: "김대리", 2: "이과장"})

    def test_md_header_lines(self):
        md = render_md.render(self.m())
        self.assertIn("- 소속: 기획팀(이과장) / 재무 및 회계 담당 부서(김대리) / 외부 자문단(없음) / "
                      "소속 없음(화자 3)\n", md)
        self.assertIn("- 역할: 간사(화자 3) / 참석자(김대리, 이과장)\n", md)

    def test_csv_columns(self):
        rows = list(csv.reader(io.StringIO(render_csv.render(self.m()))))
        self.assertEqual(rows[0], ["날짜", "시작시각(경과)", "절대시각", "화자", "소속", "역할", "내용", "마커"])
        self.assertEqual([(r[3], r[4], r[5]) for r in rows[1:]],
                         [("김대리", "재무 및 회계 담당 부서", "참석자"), ("김대리", "재무 및 회계 담당 부서", "참석자"),
                          ("이과장", "기획팀", "참석자"), ("화자 미상", "", ""), ("화자 3", "", "간사")])
        self.assertEqual(rows[3][7], "★")


class StorageTests(unittest.TestCase):
    def test_round_trip_and_info_json_shape(self):
        with tempfile.TemporaryDirectory() as d:
            d = Path(d)
            e = edits.Edits(names={1: "김"}, info={"title": "t"}, groups=GROUPS,
                            roles={1: {"group": "g1", "color": "red", "facilitator": True}})
            edits.save(d, e)
            raw = json.loads((d / "info.json").read_text(encoding="utf-8"))
            self.assertEqual(raw["title"], "t")
            self.assertEqual(raw["groups"], GROUPS)
            self.assertEqual(raw["speakers"], {"1": {"name": "김", "group": "g1", "color": "red",
                                                     "facilitator": True}})
            self.assertEqual(edits.load(d), e)

    def test_old_info_json_loads_without_layout(self):
        with tempfile.TemporaryDirectory() as d:
            d = Path(d)
            (d / "info.json").write_text('{"title": "t"}', encoding="utf-8")
            e = edits.load(d)
            self.assertEqual((e.info, e.groups, e.roles), ({"title": "t"}, [], {}))
            edits.save(d, e)
            self.assertEqual(json.loads((d / "info.json").read_text(encoding="utf-8")), {"title": "t"})

    def test_rename_and_move_keep_layout(self):
        e = edits.Edits(groups=GROUPS, roles={1: {"group": "g1", "color": None, "facilitator": False}})
        for e2 in (edits.rename_all(e, 1, "a"), edits.move_many(e, [0], 2)):
            self.assertEqual((e2.groups, e2.roles), (e.groups, e.roles))


class RerenderTests(Base):
    def test_rerender_writes_layout_to_all_outputs(self):
        d = self.run_p(self.add(), diar=FakeDiar())
        edits.save(d, edits.Edits(names={1: "김철수"}, groups=GROUPS[:1],
                                  roles={1: {"group": "g1", "color": None, "facilitator": True}}))
        pipeline.rerender(d, self.s)
        self.assertIn("- 소속: 기획팀(김철수)", (d / "minutes.md").read_text(encoding="utf-8"))
        self.assertIn('class="gtag pc-blue"', (d / "minutes.html").read_text(encoding="utf-8"))
        rows = list(csv.reader(io.StringIO((d / "transcript.csv").read_bytes().decode("utf-8-sig"))))
        self.assertEqual(rows[0][4:6], ["소속", "역할"])
        self.assertEqual(rows[1][4:6], ["기획팀", "간사"])


class ServerTests(UiBase):
    def test_post_groups_and_speakers(self):
        folder = self.make_done_rec("r1")
        body = {"names": {"1": "김"}, "moves": {}, "groups": [
            {"id": "g1", "name": "기획 " + EVIL, "short": "", "color": "blue"},
            {"id": "g2", "name": "재무", "short": "", "color": "#00ff00"}],
            "speakers": {"1": {"group": "g2", "color": "pink", "facilitator": True},
                         "2": {"group": "zz", "color": "red"}, "abc": {"group": "g1"}}}
        st, _, out = self.post_json("/rec/r1/edits", body)
        self.assertEqual(st, 200, out)
        saved = json.loads((folder / "info.json").read_text(encoding="utf-8"))
        self.assertEqual(saved["groups"][1]["color"], "gray")  # 팔레트 밖 색 → 기본
        self.assertEqual(saved["speakers"], {
            "1": {"name": "김", "group": "g2", "color": None, "facilitator": True},
            "2": {"name": "", "group": None, "color": "red", "facilitator": False}})
        page = self.get("/rec/r1/minutes")[2]
        self.assertIn('class="gtag pc-gray" title="재무">재무</span>', page)
        self.assertNotIn(EVIL, page.split('id="eardrop-state"')[0])
        # groups·speakers 없이 보내면 기존 소속·역할 유지
        self.assertEqual(self.post_json("/rec/r1/edits", {"names": {}, "moves": {}, "info": {"title": "x"}})[0], 200)
        saved2 = json.loads((folder / "info.json").read_text(encoding="utf-8"))
        self.assertEqual((saved2["groups"], saved2["title"]), (saved["groups"], "x"))
        # 소속을 비우면 그 소속을 가리키던 화자 소속도 빠진다
        self.assertEqual(self.post_json("/rec/r1/edits", {"names": {}, "moves": {}, "groups": []})[0], 200)
        saved3 = json.loads((folder / "info.json").read_text(encoding="utf-8"))
        self.assertNotIn("groups", saved3)
        self.assertEqual(saved3["speakers"], {"1": {"name": "", "group": None, "color": None, "facilitator": True},
                                              "2": {"name": "", "group": None, "color": "red", "facilitator": False}})

    def test_post_layout_invalid_400(self):
        folder = self.make_done_rec("r1")
        before = (folder / "minutes.md").read_bytes()
        for bad in ({"groups": {}}, {"groups": "g1"}, {"speakers": []}, {"speakers": "x"}):
            st, _, _ = self.post_json("/rec/r1/edits", dict(bad, names={}, moves={}))
            self.assertEqual(st, 400, bad)
        self.assertEqual((folder / "minutes.md").read_bytes(), before)

    def test_post_layout_needs_csrf(self):
        self.make_done_rec("r1")
        st, _, _ = self.req("POST", "/rec/r1/edits", body=json.dumps({"groups": []}).encode(),
                            headers={"Content-Type": "application/json"})
        self.assertEqual(st, 403)


LAYOUT_JS = r"""
const A = require(process.argv[2]);
const c = JSON.parse(require("fs").readFileSync(process.argv[3], "utf8"));
const out = {};
out.palette = A.PALETTE; out.paletteKo = A.PALETTE_KO;
out.textOn = Object.keys(A.PALETTE).map(k => A.textOn(k));
out.sides = c.sides.map(x => A.groupUtterances(x.items, x.groups, x.roles));
out.cleanGroups = c.cleanGroups.map(x => A.cleanGroups(x));
out.cleanRoles = c.cleanRoles.map(x => A.cleanRoles(x, c.groups));
out.tags = c.groups.concat(c.tagExtra).map(x => A.groupTag(x));
// 상태 조작: 추가·이동·삭제(삭제하면 그 소속을 가리키던 화자 소속도 빠진다)
let s = {names: {}, moves: {}, speakers: [1, 2], base: {}, groups: [], roles: {}};
s = A.addGroup(s); s = A.addGroup(s); s = A.addGroup(s);
out.added = s.groups.map(x => [x.id, x.name, x.color]);
s = A.setRole(s, 1, {group: "g2", facilitator: true}); s = A.setRole(s, 2, {color: "nope"});
out.roles1 = s.roles;
s = A.moveGroup(s, "g3", -1); out.moved = s.groups.map(x => x.id);
s = A.moveGroup(s, "g1", -1); out.moved2 = s.groups.map(x => x.id);
s = A.updateGroup(s, "g1", {name: " 새 이름\n", short: "약칭이아주아주아주김", color: "red"});
out.updated = s.groups.filter(x => x.id === "g1")[0];
s = A.removeGroup(s, "g2"); out.removed = [s.groups.map(x => x.id), s.roles];
out.ser = JSON.parse(A.serializeState(s));
out.serOld = JSON.parse(A.serializeState({names: {}, moves: {}, speakers: [], base: {}}));
process.stdout.write(JSON.stringify(out));
"""


@unittest.skipUnless(shutil.which("node"), "node 없음")
class JsParityTests(unittest.TestCase):
    ROLES = {1: {"group": "g2"}, 2: {"group": "g1"}, 5: {"facilitator": True}, 6: {"group": "g3", "facilitator": True},
             7: {"group": "zz"}}
    SEQS = [[1, 2, 5, 7, 8, None, 6, 6, 1, 9, 7], [], [None, 5], [8, 8, 9, 2]]
    CASES = {
        "groups": GROUPS,
        "tagExtra": [{"name": "다섯글자임", "short": ""}, {"name": "😀😀😀😀😀😀", "short": ""}],
        "cleanGroups": [
            [{"id": "g1", "name": "  기획\x07팀\n둘째 ", "short": " 기획 ", "color": "blue"},
             {"id": "g1", "name": "중복"}, {"id": "bad id!", "name": "x"}, {"id": "g3", "name": "  "},
             {"id": "g4", "name": "가" * 60, "short": "😀" * 20, "color": "#ff0000"}, "s", None, {"id": 5}],
            [{"id": f"g{i}", "name": f"n{i}", "color": "red"} for i in range(30)], "x", None],
        "cleanRoles": [
            {"1": {"name": "무시", "group": "g1", "color": "red", "facilitator": True},
             "2": {"group": "nope", "color": "#123456", "facilitator": "yes"}, "3": {"group": "g2"},
             "4": {"facilitator": True}, "x": {"group": "g1"}, "-1": {"group": "g1"}, "5000": {"group": "g1"},
             "6": "문자열", "07": {"color": "blue"}}, [], None],
    }

    def run_js(self):
        from eardrop_pc.minutes import assets
        cases = dict(self.CASES)
        cases["sides"] = [{"items": [{"i": i, "sp": s} for i, s in enumerate(seq)], "groups": GROUPS,
                           "roles": {str(k): v for k, v in self.ROLES.items()}} for seq in self.SEQS]
        cases["sides"].append({"items": [{"i": 0, "sp": 1}, {"i": 1, "sp": 2}]})  # 소속 정보 없음
        with tempfile.TemporaryDirectory() as d:
            (Path(d) / "a.js").write_text(assets.JS, encoding="utf-8")
            (Path(d) / "t.js").write_text(LAYOUT_JS, encoding="utf-8")
            (Path(d) / "c.json").write_text(json.dumps(cases, ensure_ascii=False), encoding="utf-8")
            r = subprocess.run(["node", str(Path(d) / "t.js"), str(Path(d) / "a.js"), str(Path(d) / "c.json")],
                               capture_output=True, text=True, timeout=30)
            self.assertEqual(r.returncode, 0, r.stderr)
            return json.loads(r.stdout)

    def test_constants_and_contrast_match(self):
        o = self.run_js()
        self.assertEqual(o["palette"], edits.PALETTE)
        self.assertEqual(list(o["palette"]), list(edits.PALETTE))
        self.assertEqual(o["paletteKo"], edits.PALETTE_KO)
        self.assertEqual(o["textOn"], [edits.text_on(k) for k in edits.PALETTE])

    def test_sides_match_python(self):
        o = self.run_js()
        py = [render_html.group_utterances([{"i": i, "sp": s} for i, s in enumerate(seq)], GROUPS, self.ROLES)
              for seq in self.SEQS]
        py.append(render_html.group_utterances([{"i": 0, "sp": 1}, {"i": 1, "sp": 2}]))
        self.assertEqual(o["sides"], py)
        self.assertIn("center", [x["side"] for x in py[0]])

    def test_server_html_sides_match_js(self):
        seq = self.SEQS[0]
        m = mk(utterances=[Utterance(i, i + 1, s, "x") for i, s in enumerate(seq)])
        roles = edits.clean_roles(self.ROLES, GROUPS)
        h = render_html.render(m, edits.Edits(groups=GROUPS, roles=roles))
        self.assertEqual(self.run_js()["sides"][0], server_groups(h))

    def test_clean_and_tag_match_python(self):
        o = self.run_js()
        self.assertEqual(o["cleanGroups"], [edits.clean_groups(x) for x in self.CASES["cleanGroups"]])
        self.assertEqual(o["cleanRoles"],
                         [{str(k): v for k, v in edits.clean_roles(x, GROUPS).items()}
                          for x in self.CASES["cleanRoles"]])
        self.assertEqual(o["tags"], [edits.group_tag(x) for x in GROUPS + self.CASES["tagExtra"]])

    def test_state_operations(self):
        o = self.run_js()
        self.assertEqual(o["added"], [["g1", "소속 1", "blue"], ["g2", "소속 2", "red"], ["g3", "소속 3", "green"]])
        self.assertEqual(o["roles1"], {"1": {"group": "g2", "color": None, "facilitator": True}})
        self.assertEqual(o["moved"], ["g1", "g3", "g2"])
        self.assertEqual(o["moved2"], ["g1", "g3", "g2"])  # 맨 위에서 더 위로는 그대로
        self.assertEqual(o["updated"], {"id": "g1", "name": "새 이름", "short": "약칭이아주아주아", "color": "red"})
        self.assertEqual(o["removed"], [["g1", "g3"], {"1": {"group": None, "color": None, "facilitator": True}}])
        self.assertEqual(o["ser"]["groups"], [o["updated"], {"id": "g3", "name": "소속 3", "short": "", "color": "green"}])
        self.assertEqual(o["ser"]["speakers"], {"1": {"group": None, "color": None, "facilitator": True}})
        self.assertEqual(o["serOld"], {"names": {}, "moves": {}})


if __name__ == "__main__":
    unittest.main()
