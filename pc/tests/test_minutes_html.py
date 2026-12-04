import json
import re
import shutil
import subprocess
import tempfile
import unittest
from html.parser import HTMLParser
from pathlib import Path

from eardrop_pc import edits
from eardrop_pc.merge import Utterance
from eardrop_pc.minutes.model import Minutes


def mk(**kw):
    base = dict(title="주간 회의", mode="meeting", start_iso="2026-12-04T10:00:00",
                duration_s=3725, utterances=[
                    Utterance(0, 5, 1, "안녕하세요"),
                    Utterance(190, 200, 2, "예산을 확정합시다"),
                    Utterance(300, 310, None, "음"),
                    Utterance(400, 410, 9, "아홉 번째 화자"),
                ], markers=[192.0, 5000.0], speaker_names={1: "김대리"},
                summary=None, audio_rel=None)
    base.update(kw)
    return Minutes(**base)


def render(m, *a, **kw):
    from eardrop_pc.minutes import render_html
    return render_html.render(m, *a, **kw)


class _Collect(HTMLParser):
    """말풍선(div.bubble), 마커(.marker), 화자 라벨(.who)과 그 텍스트를 모은다."""

    def __init__(self):
        super().__init__(convert_charrefs=True)
        self.items = []  # ("bubble", attrs) | ("marker", attrs)
        self.ids = {}
        self.whos = []  # (data-sp, text)
        self._who = None

    def handle_starttag(self, tag, attrs):
        a = dict(attrs)
        cls = (a.get("class") or "").split()
        if "id" in a:
            self.ids[a["id"]] = (tag, a)
        if tag == "div" and "bubble" in cls:
            self.items.append(("bubble", a))
        if "marker" in cls:
            self.items.append(("marker", a))
        if "who" in cls and self.items and self.items[-1][0] == "bubble":
            self._who = [a.get("data-sp"), ""]

    def handle_data(self, data):
        if self._who is not None:
            self._who[1] += data

    def handle_endtag(self, tag):
        if self._who is not None and tag == "span":
            self.whos.append(tuple(self._who))
            self._who = None


def parse(h):
    p = _Collect()
    p.feed(h)
    return p


def state_json(h):
    mo = re.search(r'<script type="application/json" id="eardrop-state">(.*?)</script>', h, re.S)
    assert mo, "state script missing"
    return mo.group(1), json.loads(mo.group(1))


class HtmlTests(unittest.TestCase):
    def test_html_escapes_title_and_speaker_names(self):
        evil = '<script>alert(1)</script> & "q" \'s\' <!-- \u2028'
        m = mk(title=evil, speaker_names={1: evil},
               utterances=[Utterance(0, 1, 1, evil), Utterance(2, 3, 2, "b")],
               summary={"title": evil, "summary": evil, "decisions": [evil], "todos": [evil]})
        e = edits.Edits(names={2: evil + "2"}, moves={})
        h = render(m, e, save_url="/rec/a&b\"<x>/edits")
        raw, st = state_json(h)
        outside = h.replace(raw, "")
        self.assertNotIn("<script>alert", outside)
        self.assertNotIn("<!--", h)
        self.assertNotIn("</script", raw.lower())
        self.assertNotIn("<", raw)
        self.assertNotIn("\u2028", raw)
        self.assertIn("&lt;script&gt;alert(1)&lt;/script&gt; &amp; &quot;q&quot; &#x27;s&#x27;", h)
        self.assertEqual(st["names"]["2"], evil + "2")
        self.assertIn('content="/rec/a&amp;b&quot;&lt;x&gt;/edits"', h)
        # 스크립트 태그는 상태 JSON과 인라인 JS 둘뿐
        self.assertEqual(len(re.findall(r"<script", h)), 2)

    def test_html_is_single_file_without_external_urls(self):
        h = render(mk(audio_rel="audio.wav", summary={"title": "t", "summary": "s",
                                                       "decisions": ["d"], "todos": ["t"]}),
                   save_url="/rec/x/edits")
        self.assertTrue(h.startswith("<!doctype html>"))
        self.assertIn("<style>", h)
        self.assertNotIn("http://", h)
        self.assertNotIn("https://", h)
        self.assertNotRegex(h, r"<link\b")
        self.assertNotRegex(h, r"<script[^>]*\bsrc=")
        self.assertNotIn("@import", h)
        self.assertNotRegex(h, r"url\(")
        # 오디오 경로가 URL로 바뀌어도 외부 주소가 되지 않음
        h2 = render(mk(audio_rel="javascript:alert(1)//http://x"))
        self.assertNotIn("http://", h2)
        self.assertNotIn('src="javascript:', h2)
        # 외부/스킴 경로는 오디오를 아예 넣지 않고, 앞 슬래시는 떼어 상대 경로로 만든다
        for bad in ("//evil.example/a.wav", "javascript:alert(1)", "data:text/html,x",
                    "/", "///", "\\\\evil.example\\a.wav"):
            hb = render(mk(audio_rel=bad))
            self.assertNotIn("evil.example", hb.split("<script>")[0].split("<audio")[-1]
                             if "<audio" in hb else "", bad)
            self.assertNotRegex(hb, r'src="/', bad)
            self.assertNotRegex(hb, r'src="[A-Za-z][A-Za-z0-9+.-]*(:|%3A)', bad)
        self.assertNotIn("<audio", render(mk(audio_rel="//evil.example/a.wav")))
        self.assertNotIn("<audio", render(mk(audio_rel="javascript:alert(1)")))
        self.assertNotIn("<audio", render(mk(audio_rel="data:text/html,x")))
        self.assertRegex(render(mk(audio_rel="/rec/a.wav")), r'<audio id="player"[^>]*src="rec/a.wav"')

    def test_empty_transcript_with_markers_keeps_anchors(self):
        h = render(mk(utterances=[], markers=[3.0, 70.0]))
        for k in range(2):
            self.assertIn(f'href="#mk-{k}"', h)
            self.assertIn(f'id="mk-{k}"', h)

    def test_marker_has_no_separator_role(self):
        h = render(mk(audio_rel="a.wav"))
        self.assertNotIn('role="separator"', h)
        self.assertRegex(h, r'<button type="button" class="mtime" data-t="192(\.0)?" aria-label="[^"]+"')

    def test_summary_normalised_defensively(self):
        for summ in ({"summary": None, "decisions": None, "todos": "하나뿐인 할 일"},
                     {"decisions": ["결정 A", 3, None, {"x": 1}, ["y"]], "todos": 5},
                     {}, {"summary": 12, "decisions": ("튜플 결정",), "todos": [True]}):
            h = render(mk(summary=summ))
            self.assertIn("결정 사항</h2>", h)
        h = render(mk(summary={"summary": None, "decisions": None, "todos": "하나뿐인 할 일"}))
        self.assertIn("하나뿐인 할 일", h)
        self.assertNotIn("None", h.split("<script")[0])
        h = render(mk(summary={"decisions": ["결정 A", 3, None, {"x": 1}], "todos": []}))
        self.assertIn("<li>결정 A</li>", h)
        self.assertIn("<li>3</li>", h)
        self.assertNotIn("{&#x27;x&#x27;", h)
        self.assertIn("튜플 결정", render(mk(summary={"decisions": ("튜플 결정",)})))

    def test_html_bubbles_per_speaker_with_timestamps(self):
        m = mk()
        p = parse(render(m))
        bubbles = [a for k, a in p.items if k == "bubble"]
        self.assertEqual(len(bubbles), 4)
        self.assertEqual([b["data-i"] for b in bubbles], ["0", "1", "2", "3"])
        self.assertEqual([b["data-sp"] for b in bubbles], ["1", "2", "", "9"])
        self.assertEqual([float(b["data-t"]) for b in bubbles], [0, 190, 300, 400])
        cls = [b["class"].split() for b in bubbles]
        self.assertIn("sp-1", cls[0])
        self.assertIn("sp-2", cls[1])
        self.assertIn("sp-none", cls[2])
        self.assertIn("sp-1", cls[3])  # 화자 9 → 1과 같은 색
        self.assertEqual(p.whos, [("1", "김대리"), ("2", "화자 2"), ("", "화자 미상"), ("9", "화자 9")])
        kinds = [(k, a.get("data-t") or a.get("data-i")) for k, a in p.items]
        # ★ 192초는 그 시각을 포함하는 190~200초 발언 앞; 5000초는 맨 끝
        self.assertEqual([k for k, _ in kinds],
                         ["bubble", "marker", "bubble", "bubble", "bubble", "marker"])
        h = render(m)
        self.assertIn("★ 03:12", h)
        self.assertIn("00:00", h)
        self.assertIn("06:40", h)

    def test_html_contains_rename_and_bulk_move_controls(self):
        h = render(mk(), save_url=None)
        p = parse(h)
        for i in ("q", "view-toggle", "select-all", "clear-sel", "move-to", "move-btn",
                  "save-edited", "copy-md", "revert", "legend", "transcript", "toast"):
            self.assertIn(i, p.ids, i)
        self.assertEqual(p.ids["move-to"][0], "select")
        for lbl in ("발언 검색", "보기 전환", "모두 선택", "옮길 화자", "선택한 발언을 이 화자로 옮기기",
                    "수정본 html 저장", "마크다운 복사"):
            self.assertIn(f'aria-label="{lbl}', h, lbl)
        self.assertIn('<option value="new">새 화자</option>', h)
        for sp in ("1", "2", "9"):
            self.assertRegex(h, rf'<input[^>]*class="rename"[^>]*data-sp="{sp}"')
            self.assertRegex(h, rf'<button[^>]*class="pick"[^>]*data-sp="{sp}"')
            self.assertRegex(h, rf'<option value="{sp}">')
        self.assertIn("이 화자 발언 전체 선택", h)
        self.assertNotIn('id="save"', h)
        self.assertNotIn('<meta name="eardrop-save-url"', h)
        h2 = render(mk(), save_url="/rec/abc/edits")
        self.assertIn('<meta name="eardrop-save-url" content="/rec/abc/edits">', h2)
        self.assertRegex(h2, r'<button[^>]*id="save"[^>]*>저장</button>')

    def test_empty_transcript_renders_no_content_notice(self):
        h = render(mk(utterances=[], markers=[]))
        self.assertIn("전사된 내용이 없습니다(무음이거나 인식된 말이 없음).", h)
        self.assertEqual([k for k, _ in parse(h).items if k == "bubble"], [])

    def test_summary_cards_only_with_summary(self):
        h = render(mk())
        for t in ("요약</h2>", "결정 사항</h2>", "할 일</h2>"):
            self.assertNotIn(t, h)
        h = render(mk(summary={"title": "t", "summary": "첫 문단\n\n둘째 문단",
                               "decisions": ["예산 확정", "일정 연기"],
                               "todos": ["보고서 작성", "회의실 예약"]}))
        for t in ("요약</h2>", "결정 사항</h2>", "할 일</h2>", "예산 확정", "일정 연기",
                  "보고서 작성", "회의실 예약", "첫 문단", "둘째 문단"):
            self.assertIn(t, h)

    def test_initial_edits_applied(self):
        e = edits.Edits(names={2: "박과장", 1: "  "}, moves={0: 2, 2: 3})
        h = render(mk(), e)
        p = parse(h)
        bubbles = [a for k, a in p.items if k == "bubble"]
        self.assertEqual([b["data-sp"] for b in bubbles], ["2", "2", "3", "9"])
        self.assertEqual([b["data-i"] for b in bubbles], ["0", "1", "2", "3"])
        self.assertIn("sp-3", bubbles[2]["class"].split())
        # 공백 이름은 무시하고 기본 이름(김대리)을 쓴다; 3은 새 화자
        self.assertEqual(p.whos, [("2", "박과장"), ("2", "박과장"), ("3", "화자 3"), ("9", "화자 9")])
        _, st = state_json(h)
        self.assertEqual(st["moves"], {"0": 2, "2": 3})
        self.assertEqual(st["names"], {"2": "박과장", "1": "  "})
        self.assertEqual(st["speakers"], [1, 2, 3, 9])
        self.assertEqual(st["base"]["1"], "김대리")
        self.assertRegex(h, r'<input[^>]*class="rename"[^>]*data-sp="1"[^>]*value="김대리"')

    def test_audio_element_only_with_audio_rel(self):
        h = render(mk())
        self.assertNotIn("<audio", h)
        self.assertNotRegex(h, r'<button[^>]*class="time"')
        h = render(mk(audio_rel="sub dir/a&b.wav"))
        self.assertRegex(h, r'<audio id="player"[^>]*src="sub%20dir/a%26b.wav"')
        self.assertRegex(h, r'<button type="button" class="time" data-t="190(\.0)?"')


JS_TEST = r"""
const A = require(process.argv[2]);
const out = {};
let s = {names: {"1": "기존"}, moves: {}, speakers: [1, 2], base: {}};
s = A.applyRename(s, 2, "  " + "가".repeat(50) + "  ");
s = A.applyRename(s, 1, "   ");
s = A.applyRename(s, 3, "  새이름 ");
out.rename = s.names;
let r = A.applyMove(s, [0, -1, 4], 2);
out.move = r.moves;
r = A.applyMove(r, [5], "new");
out.moveNew = r.moves;
out.speakersNew = r.speakers;
out.c1 = A.colorIndex(1); out.c9 = A.colorIndex(9); out.c8 = A.colorIndex(8);
out.cnull = A.colorIndex(null);
out.t1 = A.fmtTime(3725); out.t2 = A.fmtTime(65);
out.ser = A.serializeState({names: {1: "a"}, moves: {3: 2}, speakers: [1, 2], base: {}});
out.safe = A.safeJson({x: "</script><!-- & \u2028"});
out.md = A.mdLine("김*대리", "00:05", "a_b\nc");
let s0 = {names: {}, moves: {}, speakers: [1], base: {}};
A.applyRename(s0, 1, "x"); A.applyMove(s0, [0], 1);
out.immut = JSON.stringify(s0);
// 공유용 사본에서 로컬 전용 요소 제거 (DOM 흉내)
const removed = [], asked = [];
const fakeRoot = {querySelectorAll(sel) { asked.push(sel);
  return [{parentNode: {removeChild(el) { removed.push(sel); }}}]; }};
A.stripLocalOnly(fakeRoot);
out.stripAsked = asked; out.stripRemoved = removed;
// 선택 도우미: 숨겨진 발언은 절대 대상이 아님
const items = [{hidden: false, checked: true, sp: "1"}, {hidden: true, checked: true, sp: "1"},
               {hidden: false, checked: false, sp: "2"}, {hidden: false, checked: true, sp: "2"}];
out.checkedVisible = A.checkedVisible(items);
out.pickAll = A.selectableIndices(items);
out.pick1 = A.selectableIndices(items, "1");
process.stdout.write(JSON.stringify(out));
"""


@unittest.skipUnless(shutil.which("node"), "node 없음")
class JsLogicTests(unittest.TestCase):
    def run_js(self, script=JS_TEST):
        from eardrop_pc.minutes import assets
        with tempfile.TemporaryDirectory() as d:
            mod = Path(d) / "assets.js"
            mod.write_text(assets.JS, encoding="utf-8")
            t = Path(d) / "t.js"
            t.write_text(script, encoding="utf-8")
            r = subprocess.run(["node", str(t), str(mod)], capture_output=True,
                               text=True, timeout=30)
            self.assertEqual(r.returncode, 0, r.stderr)
            return json.loads(r.stdout)

    def test_js_logic(self):
        o = self.run_js()
        self.assertEqual(o["rename"], {"2": "가" * 40, "3": "새이름"})
        self.assertEqual(o["move"], {"0": 2, "4": 2})
        self.assertEqual(o["moveNew"], {"0": 2, "4": 2, "5": 4})
        self.assertEqual(o["speakersNew"], [1, 2, 4])
        self.assertEqual(o["c1"], o["c9"])
        self.assertEqual(o["c1"], 0)
        self.assertEqual(o["c8"], 7)
        self.assertEqual(o["cnull"], -1)
        self.assertEqual(o["t1"], "1:02:05")
        self.assertEqual(o["t2"], "1:05")
        self.assertEqual(json.loads(o["ser"]), {"names": {"1": "a"}, "moves": {"3": 2}})
        self.assertNotIn("<", o["safe"])
        self.assertNotIn("\u2028", o["safe"])
        self.assertEqual(json.loads(o["safe"]), {"x": "</script><!-- & \u2028"})
        self.assertEqual(o["md"], "**김\\*대리** [00:05] a\\_b c")
        for sel in ('meta[name="eardrop-csrf"]', 'meta[name="eardrop-save-url"]', "#save"):
            self.assertIn(sel, o["stripAsked"])
            self.assertIn(sel, o["stripRemoved"])
        self.assertEqual(o["checkedVisible"], [0, 3])
        self.assertEqual(o["pickAll"], [0, 2, 3])
        self.assertEqual(o["pick1"], [0])
        self.assertEqual(json.loads(o["immut"]), {"names": {}, "moves": {}, "speakers": [1], "base": {}})

    def test_js_matches_python_edits(self):
        e = edits.Edits(names={1: "기존"}, moves={})
        e = edits.rename_all(e, 2, "  " + "가" * 50 + "  ")
        e = edits.rename_all(e, 1, "   ")
        e = edits.rename_all(e, 3, "  새이름 ")
        e2 = edits.move_many(e, [0, -1, 4], 2)
        o = self.run_js()
        self.assertEqual(o["rename"], {str(k): v for k, v in e.names.items()})
        self.assertEqual(o["move"], {str(k): v for k, v in e2.moves.items()})


if __name__ == "__main__":
    unittest.main()
