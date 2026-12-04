import http.server
import tempfile
import threading
import unittest
from pathlib import Path

from eardrop_pc import edits, llm
from eardrop_pc.merge import Utterance
from eardrop_pc.minutes.model import Minutes, speaker_label
from eardrop_pc.minutes import render_md


def mk(**kw):
    base = dict(title="주간 회의", mode="meeting", start_iso="2026-12-04T10:00:00",
                duration_s=3725, utterances=[
                    Utterance(0, 5, 1, "안녕하세요"),
                    Utterance(190, 200, 2, "예산을 확정합시다 그리고 일정도 다시 봅시다 길게 길게 길게 길게"),
                ], markers=[192.0], speaker_names={1: "김대리"}, summary=None, audio_rel=None)
    base.update(kw)
    return Minutes(**base)


class MdTests(unittest.TestCase):
    def test_md_has_header_participants_and_star_markers(self):
        md = render_md.render(mk())
        self.assertIn("# 주간 회의", md)
        self.assertIn("1:02:05", md)
        self.assertIn("회의", md)
        self.assertIn("김대리", md)
        self.assertIn("화자 2", md)
        self.assertIn("★ 03:12", md)
        self.assertIn("예산을 확정합시다", md)
        self.assertIn("**김대리** [00:00] 안녕하세요", md)

    def test_md_without_llm_has_no_summary_section(self):
        md = render_md.render(mk())
        for h in ("## 요약", "## 결정 사항", "## 할 일"):
            self.assertNotIn(h, md)

    def test_md_with_summary_has_decisions_and_todos(self):
        md = render_md.render(mk(summary={"title": "t", "summary": "요약문",
                                          "decisions": ["예산 확정"], "todos": ["견적 보내기"]}))
        self.assertIn("## 요약", md)
        self.assertIn("요약문", md)
        self.assertIn("- 예산 확정", md)
        self.assertIn("- [ ] 견적 보내기", md)

    def test_empty_transcript_renders_no_content_notice(self):
        md = render_md.render(mk(utterances=[], markers=[9999.0]))
        self.assertIn("전사된 내용이 없습니다", md)
        self.assertIn("★ 02:46:39", md)

    def test_md_escapes_specials(self):
        m = mk(title="a|b\n# x <script>", speaker_names={1: "p|q\nr\x07<b>"})
        md = render_md.render(m)
        self.assertEqual(md.splitlines()[0].count("\n"), 0)
        self.assertTrue(md.splitlines()[0].startswith("# a"))
        self.assertNotIn("<script>", md)
        self.assertNotIn("<b>", md)
        self.assertNotIn("\x07", md)
        self.assertNotIn("p|q", md)
        self.assertIn("p\\|q r", md)
        self.assertEqual(sum(1 for l in md.splitlines() if l.startswith("# ")), 1)

    def test_summary_keeps_paragraphs_and_escapes_markers(self):
        md = render_md.render(mk(summary={"title": "t", "decisions": [], "todos": [],
                                          "summary": "첫 문단\n\n1. 항목\n- 대시\n# 제목\n> 인용"}))
        self.assertIn("첫 문단\n\n1\\. 항목\n\\- 대시\n\\# 제목\n\\> 인용", md)

    def test_speaker_label(self):
        m = mk()
        self.assertEqual(speaker_label(m, 1), "김대리")
        self.assertEqual(speaker_label(m, 3), "화자 3")
        self.assertEqual(speaker_label(m, None), "화자 미상")


class EditsTests(unittest.TestCase):
    def test_rename_all_applies_to_every_utterance(self):
        e = edits.rename_all(edits.Edits(), 1, "  " + "가" * 50 + "  ")
        self.assertEqual(len(e.names[1]), 40)
        e2 = edits.rename_all(e, 1, "   ")
        self.assertNotIn(1, e2.names)
        self.assertIn(1, e.names)
        m = mk(speaker_names=edits.rename_all(edits.Edits(), 1, "철수").names,
               utterances=[Utterance(0, 1, 1, "a"), Utterance(1, 2, 1, "b")])
        self.assertEqual({speaker_label(m, u.speaker) for u in m.utterances}, {"철수"})

    def test_move_many_reassigns_selected_only(self):
        utts = [Utterance(i, i + 1, 1, str(i)) for i in range(4)]
        e = edits.move_many(edits.Edits(), [1, 3, -2], 2)
        out = edits.apply(utts, e)
        self.assertEqual([u.speaker for u in out], [1, 2, 1, 2])
        self.assertEqual([u.speaker for u in utts], [1] * 4)
        self.assertEqual(e.moves, {1: 2, 3: 2})

    def test_edits_roundtrip_on_disk(self):
        with tempfile.TemporaryDirectory() as d:
            p = Path(d)
            self.assertEqual(edits.load(p), edits.Edits())
            e = edits.Edits(names={1: "철수"}, moves={0: 2})
            edits.save(p, e)
            self.assertEqual(edits.load(p), e)
            (p / "edits.json").write_text("{bad", encoding="utf-8")
            (p / "speakers.json").write_text("[1]", encoding="utf-8")
            self.assertEqual(edits.load(p), edits.Edits())


class _H(http.server.BaseHTTPRequestHandler):
    reply = ""
    mode = "ok"
    seen = []
    other_port = 0

    def do_POST(self):
        self.rfile.read(int(self.headers.get("Content-Length", 0)))
        type(self).seen.append(self.headers.get("Authorization"))
        import json
        mode = type(self).mode
        if mode == "redirect":
            self.send_response(302)
            self.send_header("Location", f"http://127.0.0.1:{type(self).other_port}/x")
            self.send_header("Content-Length", "0")
            self.end_headers()
            return
        if mode == "500":
            body = b"err"
            self.send_response(500)
        elif mode == "short":
            self.send_response(200)
            self.send_header("Content-Length", "1000")
            self.end_headers()
            self.wfile.write(b"{")
            self.close_connection = True
            return
        else:
            body = json.dumps({"choices": [{"message": {"content": type(self).reply}}]}).encode()
            self.send_response(200)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *a):
        pass


def _serve(handler):
    srv = http.server.HTTPServer(("127.0.0.1", 0), handler)
    threading.Thread(target=srv.serve_forever, daemon=True).start()
    return srv


class _Other(http.server.BaseHTTPRequestHandler):
    seen = []

    def do_POST(self):
        type(self).seen.append(self.headers.get("Authorization"))
        self.send_response(200)
        self.send_header("Content-Length", "0")
        self.end_headers()

    def log_message(self, *a):
        pass


GOOD = '{"title":"t","summary":"s","decisions":["d"],"todos":[]}'


class LlmTests(unittest.TestCase):
    def setUp(self):
        _H.mode = "ok"
        _H.seen = []
        _Other.seen = []
        self.srv = _serve(_H)
        self.url = f"http://127.0.0.1:{self.srv.server_port}/v1"

    def tearDown(self):
        if self.srv is not None:
            self.srv.shutdown()
            self.srv.server_close()

    def test_llm_rejects_non_json_reply(self):
        _H.reply = "죄송합니다 JSON이 아닙니다"
        with self.assertRaises(llm.LlmError) as c:
            llm.summarize(self.url, "SECRETKEY", "m", [Utterance(0, 1, 1, "x")])
        self.assertNotIn("SECRETKEY", str(c.exception))
        _H.reply = '{"title":1,"summary":"s","decisions":[],"todos":[]}'
        with self.assertRaises(llm.LlmError):
            llm.summarize(self.url, "", "m", [])

    def test_llm_accepts_fenced_json_and_sends_key(self):
        _H.reply = "```json\n" + GOOD + "\n```"
        r = llm.summarize(self.url, "K", "m", [Utterance(0, 1, None, "x")])
        self.assertEqual(r, {"title": "t", "summary": "s", "decisions": ["d"], "todos": []})
        self.assertEqual(_H.seen, ["Bearer K"])

    def test_bearer_omitted_when_key_empty(self):
        _H.reply = GOOD
        llm.summarize(self.url, "", "m", [])
        self.assertEqual(_H.seen, [None])

    def test_redirect_refused_and_key_not_forwarded(self):
        other = _serve(_Other)
        try:
            _H.mode = "redirect"
            _H.other_port = other.server_port
            with self.assertRaises(llm.LlmError) as c:
                llm.summarize(self.url, "SECRETKEY", "m", [])
            self.assertIn("다른 주소로 이동", str(c.exception))
            self.assertNotIn("SECRETKEY", str(c.exception))
            self.assertEqual(_Other.seen, [])
        finally:
            other.shutdown()
            other.server_close()

    def test_scheme_validation(self):
        for bad in ("file:///etc/passwd", "ftp://x/y", "", "localhost:8080/v1", "/v1"):
            with self.assertRaises(llm.LlmError) as c:
                llm.summarize(bad, "K", "m", [])
            self.assertIn("http", str(c.exception))
        self.assertEqual(_H.seen, [])

    def test_http_exception_mapped(self):
        _H.mode = "short"
        with self.assertRaises(llm.LlmError) as c:
            llm.summarize(self.url, "SECRETKEY", "m", [])
        self.assertNotIn("SECRETKEY", str(c.exception))

    def test_http_500_message_has_no_key(self):
        _H.mode = "500"
        with self.assertRaises(llm.LlmError) as c:
            llm.summarize(self.url, "SECRETKEY", "m", [])
        self.assertIn("500", str(c.exception))
        self.assertNotIn("SECRETKEY", str(c.exception))

    def test_llm_connection_error(self):
        self.srv.shutdown()
        self.srv.server_close()
        self.srv = None
        with self.assertRaises(llm.LlmError):
            llm.summarize(self.url, "K", "m", [], timeout=2)


if __name__ == "__main__":
    unittest.main()
