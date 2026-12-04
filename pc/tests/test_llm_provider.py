"""요약용 LLM 공급자 선택(pc-v0.2.0 Task B). 실제 네트워크 없이 가짜 OpenAI 호환 서버로 시험한다."""
import http.server
import json
import os
import shutil
import stat
import subprocess
import sys
import tempfile
import threading
import time
import unittest
from pathlib import Path

from eardrop_pc import llm, pipeline, settings as settings_mod
from eardrop_pc.merge import Utterance
from eardrop_pc.settings import Settings
from tests.test_ui import UiBase

GOOD = {"title": "t", "summary": "s", "decisions": ["d"], "todos": []}
KEY = "sk-provider-secret-999"
HDR = "gw-secret-value-777"


class _Fake(http.server.BaseHTTPRequestHandler):
    mode = "ok"
    reply = json.dumps(GOOD)
    bodies = []
    headers_seen = []
    paths = []

    def do_POST(self):
        cls = type(self)
        raw = self.rfile.read(int(self.headers.get("Content-Length", 0)))
        cls.bodies.append(json.loads(raw))
        cls.headers_seen.append(dict(self.headers))
        cls.paths.append(self.path)
        if cls.mode == "auth":
            body, code = b'{"error":"bad key"}', 401
        elif cls.mode == "slow":
            time.sleep(1.5)
            body, code = b"{}", 200
        elif cls.mode == "badjson":
            body, code = b"<html>not json</html>", 200
        else:
            body = json.dumps({"choices": [{"message": {"content": cls.reply}}]}).encode()
            code = 200
        try:
            self.send_response(code)
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)
        except OSError:
            pass

    def log_message(self, *a):
        pass


class FakeServerMixin:
    def start_fake(self, mode="ok"):
        _Fake.mode = mode
        _Fake.reply = json.dumps(GOOD)
        _Fake.bodies, _Fake.headers_seen, _Fake.paths = [], [], []
        srv = http.server.ThreadingHTTPServer(("127.0.0.1", 0), _Fake)
        srv.daemon_threads = True
        threading.Thread(target=srv.serve_forever, daemon=True).start()
        self.addCleanup(srv.server_close)
        self.addCleanup(srv.shutdown)
        return f"http://127.0.0.1:{srv.server_port}/v1"


class PresetTests(unittest.TestCase):
    def test_presets_verbatim(self):
        p = llm.PRESETS
        self.assertEqual(list(p), ["exaone", "openrouter", "nim", "custom"])
        self.assertEqual((p["exaone"]["url"], p["exaone"]["model"], p["exaone"]["extra"]),
                         ("https://api.exaone.ai/v1", "k-exaone_v2.5", {"reasoning_effort": "low"}))
        self.assertEqual((p["openrouter"]["url"], p["openrouter"]["model"], p["openrouter"]["extra"]),
                         ("https://openrouter.ai/api/v1", "openai/gpt-oss-120b", {}))
        self.assertEqual((p["nim"]["url"], p["nim"]["model"], p["nim"]["extra"]),
                         ("https://integrate.api.nvidia.com/v1", "nvidia/nemotron-3-ultra-550b-a55b", {}))
        self.assertEqual((p["custom"]["url"], p["custom"]["model"], p["custom"]["extra"]), ("", "", {}))

    def test_is_local_heuristic(self):
        for u in ("http://localhost:11434/v1", "http://127.0.0.1:8000/v1", "http://[::1]:8000/v1",
                  "http://192.168.0.5:8000/v1", "http://10.1.2.3/v1", "http://172.20.0.1/v1",
                  "http://gpu-box:8000/v1", "http://llm.local/v1"):
            self.assertTrue(llm.is_local(u), u)
        for u in ("https://api.exaone.ai/v1", "https://openrouter.ai/api/v1", "http://8.8.8.8/v1", "", "x"):
            self.assertFalse(llm.is_local(u), u)


class SummarizeTests(FakeServerMixin, unittest.TestCase):
    def test_extra_merged_and_core_fields_win(self):
        url = self.start_fake()
        r = llm.summarize(url, "", "m", [Utterance(0, 1, 1, "x")],
                          extra={"reasoning_effort": "low", "model": "evil"})
        self.assertEqual(r, GOOD)
        body = _Fake.bodies[0]
        self.assertEqual(body["reasoning_effort"], "low")
        self.assertEqual(body["model"], "m")
        self.assertEqual(_Fake.paths, ["/v1/chat/completions"])

    def test_extra_header_sent_with_bearer(self):
        url = self.start_fake()
        llm.summarize(url, KEY, "m", [], header=("X-Gateway-Key", HDR))
        h = _Fake.headers_seen[0]
        self.assertEqual(h.get("Authorization"), f"Bearer {KEY}")
        self.assertEqual(h.get("X-Gateway-Key"), HDR)

    def test_bad_header_rejected(self):
        for hdr in (("Bad Name", "v"), ("X-A", "v\r\nInjected: 1"), ("Host", "v"), ("Content-Length", "1")):
            with self.assertRaises(llm.LlmError, msg=hdr):
                llm.summarize("http://127.0.0.1:9/v1", "", "m", [], header=hdr)

    def test_reasoning_text_and_fences_tolerated(self):
        url = self.start_fake()
        g = json.dumps(GOOD)
        for reply in ("<think>먼저 {생각} 해 보자</think>\n" + g,
                      "알겠습니다. 결과는 다음과 같습니다:\n```json\n" + g + "\n```\n끝.",
                      "요약: " + g + " 이상입니다. {\"title\": 1}"):
            _Fake.reply = reply
            self.assertEqual(llm.summarize(url, "", "m", []), GOOD, reply)

    def test_non_json_reply_clear_korean_error(self):
        url = self.start_fake()
        _Fake.reply = "죄송합니다. 요약할 수 없습니다."
        with self.assertRaises(llm.LlmError) as c:
            llm.summarize(url, KEY, "m", [])
        self.assertIn("JSON", str(c.exception))
        self.assertRegex(str(c.exception), "[가-힣]")
        self.assertNotIn(KEY, str(c.exception))

    def test_timeout_passed_and_reported(self):
        url = self.start_fake("slow")
        with self.assertRaises(llm.LlmError) as c:
            llm.summarize(url, KEY, "m", [], timeout=0.3)
        self.assertIn("시간", str(c.exception))

    def test_pipeline_uses_provider_extra_and_timeout(self):
        url = self.start_fake()
        seen = {}
        real = llm.summarize

        def spy(*a, **kw):
            seen.update(kw)
            return real(*a, **kw)

        s = Settings(llm_provider="exaone", llm_url=url, llm_model="m", llm_timeout=77,
                     llm_header_name="X-Gw", llm_header_value=HDR)
        from unittest import mock
        with mock.patch.object(llm, "summarize", spy):
            out = pipeline.summarize_for(s, [Utterance(0, 1, 1, "x")])
        self.assertEqual(out, GOOD)
        self.assertEqual(seen["timeout"], 77)
        self.assertEqual(seen["extra"], {"reasoning_effort": "low"})
        self.assertEqual(seen["header"], ("X-Gw", HDR))
        self.assertEqual(_Fake.bodies[0]["reasoning_effort"], "low")


class ConnectionTestTests(FakeServerMixin, unittest.TestCase):
    def test_ok(self):
        url = self.start_fake()
        _Fake.reply = "OK"
        llm.test_connection(url, KEY, "m")  # 예외 없음
        self.assertEqual(len(_Fake.bodies), 1)

    def test_auth_fail(self):
        url = self.start_fake("auth")
        with self.assertRaises(llm.LlmError) as c:
            llm.test_connection(url, KEY, "m")
        self.assertIn("키", str(c.exception))
        self.assertIn("401", str(c.exception))
        self.assertNotIn(KEY, str(c.exception))

    def test_timeout(self):
        url = self.start_fake("slow")
        with self.assertRaises(llm.LlmError) as c:
            llm.test_connection(url, KEY, "m", timeout=0.3)
        self.assertIn("시간", str(c.exception))

    def test_unreachable(self):
        with self.assertRaises(llm.LlmError) as c:
            llm.test_connection("http://127.0.0.1:9/v1", KEY, "m", timeout=2)
        self.assertIn("연결", str(c.exception))

    def test_bad_json(self):
        url = self.start_fake("badjson")
        with self.assertRaises(llm.LlmError) as c:
            llm.test_connection(url, KEY, "m")
        self.assertIn("해석", str(c.exception))


class SettingsFileTests(unittest.TestCase):
    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, self.tmp, True)

    def test_old_settings_json_compat(self):
        p = self.tmp / "settings.json"
        p.write_text(json.dumps({"llm_url": "http://127.0.0.1:11434/v1", "llm_key": "k",
                                 "llm_model": "qwen"}), encoding="utf-8")
        s = settings_mod.load(p)
        self.assertEqual((s.llm_provider, s.llm_url, s.llm_key, s.llm_model, s.llm_timeout),
                         ("custom", "http://127.0.0.1:11434/v1", "k", "qwen", 180))
        self.assertEqual((s.llm_header_name, s.llm_header_value), ("", ""))

    def test_bad_values_normalized(self):
        p = self.tmp / "settings.json"
        for raw, want in ((5, 30), (9999, 600), ("abc", 180), (None, 180), (True, 180), (120, 120)):
            p.write_text(json.dumps({"llm_timeout": raw, "llm_provider": "bogus"}), encoding="utf-8")
            s = settings_mod.load(p)
            self.assertEqual(s.llm_timeout, want, raw)
            self.assertEqual(s.llm_provider, "custom")
        self.assertEqual(settings_mod.clamp_timeout("45"), 45)

    @unittest.skipIf(sys.platform == "win32", "POSIX 권한")
    def test_saved_file_owner_only(self):
        p = self.tmp / "sub" / "settings.json"
        settings_mod.save(Settings(llm_key=KEY), p)
        self.assertEqual(stat.S_IMODE(os.stat(p).st_mode), 0o600)
        p.chmod(0o644)
        settings_mod.save(Settings(llm_key=KEY), p)
        self.assertEqual(stat.S_IMODE(os.stat(p).st_mode), 0o600)


class UiProviderTests(FakeServerMixin, UiBase):
    def form(self, **over):
        f = self.settings_form(llm_provider="custom", llm_timeout="180")
        f.update(over)
        return f

    def test_preset_fills_url_and_model_editable(self):
        st, _, _ = self.post_form("/settings", self.form(llm_provider="nim", llm_url="http://ignored/v1"))
        self.assertEqual(st, 303)
        s = self.holder.get()
        self.assertEqual((s.llm_provider, s.llm_url, s.llm_model),
                         ("nim", "https://integrate.api.nvidia.com/v1", "nvidia/nemotron-3-ultra-550b-a55b"))
        # 같은 공급자에서 모델은 바꿀 수 있다
        self.post_form("/settings", self.form(llm_provider="nim", llm_model="other/model"))
        self.assertEqual(self.holder.get().llm_model, "other/model")
        self.assertEqual(self.holder.get().llm_url, "https://integrate.api.nvidia.com/v1")
        # 공급자를 바꾸면 이전 공급자의 모델 이름은 새 기본값으로
        self.post_form("/settings", self.form(llm_provider="exaone", llm_model="other/model"))
        self.assertEqual((self.holder.get().llm_url, self.holder.get().llm_model),
                         ("https://api.exaone.ai/v1", "k-exaone_v2.5"))

    def test_provider_change_clears_key_unless_new_key_given(self):
        self.post_form("/settings", self.form(llm_provider="openrouter", llm_key=KEY,
                                              llm_header_name="X-Gw", llm_header_value=HDR))
        self.assertEqual((self.holder.get().llm_key, self.holder.get().llm_header_value), (KEY, HDR))
        self.post_form("/settings", self.form(llm_provider="openrouter", llm_header_name="X-Gw"))
        self.assertEqual(self.holder.get().llm_key, KEY)  # 같은 공급자: 유지
        self.post_form("/settings", self.form(llm_provider="nim", llm_header_name="X-Gw"))
        self.assertEqual((self.holder.get().llm_key, self.holder.get().llm_header_value), ("", ""))
        self.post_form("/settings", self.form(llm_provider="exaone", llm_key="new-key"))
        self.assertEqual(self.holder.get().llm_key, "new-key")

    def test_timeout_clamped_and_invalid(self):
        self.post_form("/settings", self.form(llm_timeout="5"))
        self.assertEqual(self.holder.get().llm_timeout, 30)
        self.post_form("/settings", self.form(llm_timeout="1000"))
        self.assertEqual(self.holder.get().llm_timeout, 600)
        st, _, body = self.post_form("/settings", self.form(llm_timeout="abc"))
        self.assertEqual(st, 400)
        self.assertRegex(body, "[가-힣]")

    def test_custom_address_change_clears_saved_credentials(self):
        self.post_form("/settings", self.form(llm_url="http://localhost:11434/v1", llm_key=KEY,
                                              llm_header_name="X-Gw", llm_header_value=HDR))
        self.post_form("/settings", self.form(llm_url="http://localhost:11434/v1",
                                              llm_header_name="X-Gw"))
        self.assertEqual(self.holder.get().llm_key, KEY)
        self.post_form("/settings", self.form(llm_url="https://gateway.example/v1",
                                              llm_header_name="X-Gw"))
        self.assertEqual((self.holder.get().llm_key, self.holder.get().llm_header_value), ("", ""))

    def test_bad_extra_header_rejected(self):
        for over in ({"llm_header_name": "Bad Name"}, {"llm_header_name": "Host"},
                     {"llm_header_name": "X-A", "llm_header_value": "a\nb"}, {"llm_provider": "bogus"}):
            st, _, _ = self.post_form("/settings", self.form(**over))
            self.assertEqual(st, 400, over)

    def test_keys_never_echoed(self):
        self.post_form("/settings", self.form(llm_url="http://127.0.0.1:1/v1", llm_key=KEY,
                                              llm_header_name="X-Gw", llm_header_value=HDR))
        page = self.get("/settings")[2]
        self.assertIn("X-Gw", page)
        for p in ("/", "/settings", "/devices", "/results", "/status"):
            body = self.get(p)[2]
            self.assertNotIn(KEY, body)
            self.assertNotIn(HDR, body)
        self.assertIn("저장됨", page)
        st, _, body = self.post_json("/settings/llm-test", {})
        self.assertNotIn(KEY, body)
        self.assertNotIn(HDR, body)

    def test_llm_test_endpoint_requires_csrf_and_host(self):
        url = self.start_fake()
        f = self.form(llm_url=url, llm_model="m")
        st, _, _ = self.post_form("/settings/llm-test", f, csrf=False)
        self.assertEqual(st, 403)
        st, _, _ = self.req("POST", "/settings/llm-test", body="",
                            headers={"X-CSRF": self.csrf}, host="evil.example")
        self.assertEqual(st, 403)
        self.assertEqual(_Fake.bodies, [])

    def test_llm_test_endpoint_ok_and_fail_does_not_save(self):
        url = self.start_fake()
        before = self.holder.get()
        st, _, body = self.req("POST", "/settings/llm-test",
                               body=__import__("urllib.parse").parse.urlencode(
                                   self.form(llm_url=url, llm_model="m", llm_key=KEY)),
                               headers={"Content-Type": "application/x-www-form-urlencoded",
                                        "X-CSRF": self.csrf})
        self.assertEqual(st, 200)
        self.assertTrue(json.loads(body)["ok"])
        self.assertEqual(_Fake.headers_seen[0].get("Authorization"), f"Bearer {KEY}")
        self.assertEqual(self.holder.get(), before)  # 시험은 저장하지 않는다
        _Fake.mode = "auth"
        st, _, body = self.req("POST", "/settings/llm-test",
                               body=__import__("urllib.parse").parse.urlencode(
                                   self.form(llm_url=url, llm_model="m", llm_key=KEY)),
                               headers={"Content-Type": "application/x-www-form-urlencoded",
                                        "X-CSRF": self.csrf})
        d = json.loads(body)
        self.assertFalse(d["ok"])
        self.assertIn("401", d["error"])
        self.assertNotIn(KEY, body)

    def test_llm_test_without_url(self):
        st, _, body = self.post_json("/settings/llm-test", {})
        d = json.loads(body)
        self.assertFalse(d["ok"])
        self.assertIn("주소", d["error"])

    def test_privacy_notice_wording(self):
        page = self.get("/settings")[2]
        self.assertIn("전사 글이", page)
        self.assertIn('value="exaone"', page)
        self.assertIn("직접 지정", page)
        self.post_form("/settings", self.form(llm_url="http://127.0.0.1:11434/v1"))
        self.assertIn("이 PC 또는 내부망으로 보입니다", self.get("/settings")[2])
        self.post_form("/settings", self.form(llm_provider="openrouter"))
        self.assertIn("openrouter.ai", self.get("/settings")[2])
        self.assertIn("외부", self.get("/settings")[2])

    def test_lan_notice_does_not_promise_same_pc_privacy(self):
        self.post_form("/settings", self.form(llm_url="http://192.168.0.5:8000/v1"))
        page = self.get("/settings")[2]
        self.assertIn("다른 PC", page)
        self.assertIn("외부로", page)
        self.assertNotIn("전사 글이 인터넷 밖으로 나가지 않습니다", page)


@unittest.skipUnless(shutil.which("node"), "node 없음")
class ProviderScriptTests(unittest.TestCase):
    def test_provider_change_clears_unsaved_credentials_and_fills_preset(self):
        script = Path(__file__).parents[1] / "eardrop_pc" / "ui" / "app.js"
        result = subprocess.run(["node", "-e", r'''
const assert = require('assert');
const fs = require('fs');
const vm = require('vm');
const fields = {'llm-url': {value: 'http://localhost:11434/v1'}, 'llm-model': {value: 'local'}};
const secrets = [{value: 'unsaved-key'}, {value: 'unsaved-header'}];
const radio = {checked: true, getAttribute: n => ({'data-url': 'https://openrouter.ai/api/v1',
  'data-model': 'openai/gpt-oss-120b'}[n]), addEventListener: (n, fn) => radio.change = fn};
vm.runInNewContext(fs.readFileSync(process.argv[1], 'utf8'), {document: {
  querySelector: () => null, getElementById: id => fields[id],
  querySelectorAll: selector => selector.includes('llm_provider') ? [radio] :
    selector.includes('llm_key') ? secrets : []
}});
radio.change();
assert.equal(fields['llm-url'].value, 'https://openrouter.ai/api/v1');
assert.equal(fields['llm-model'].value, 'openai/gpt-oss-120b');
assert.equal(fields['llm-url'].readOnly, true);
assert.deepEqual(secrets.map(s => s.value), ['', '']);
''', str(script)], capture_output=True, text=True)
        self.assertEqual(result.returncode, 0, result.stderr)


if __name__ == "__main__":
    unittest.main()
