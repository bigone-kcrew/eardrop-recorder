import http.client
import json
import re
import shutil
import tempfile
import threading
import unittest
from dataclasses import replace
from pathlib import Path
from urllib.parse import urlencode

from eardrop_pc import app, pairing, pipeline
from eardrop_pc.hw import HwInfo
from eardrop_pc.settings import Settings
from eardrop_pc.store import Library
from eardrop_pc.tokens import TokenStore
from eardrop_pc.ui.server import UiDeps, make_ui_server
from tests.test_pipeline import FakeDiar, FakeStt, make_wav

FP = "ab" * 32
KEY = "sk-very-secret-llm-key-123"


class FakeWorker:
    def __init__(self):
        self.calls = []

    def status(self):
        return {"running": False, "rid": "", "stage": "", "progress": 0.0}

    def start_all(self):
        self.calls.append("all")

    def start_one(self, rid, format_choice=None):
        self.calls.append(("one", rid, format_choice) if format_choice else ("one", rid))

    def cancel(self):
        self.calls.append("cancel")


class Holder:
    def __init__(self, s):
        self.s = s

    def get(self):
        return self.s

    def set(self, s):
        self.s = s


class UiBase(unittest.TestCase):
    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, self.tmp, True)
        self.lib = Library(self.tmp / "lib.db")
        self.tokens = TokenStore(self.tmp / "tokens.json")
        self.out = self.tmp / "out"
        self.holder = Holder(Settings(output_dir=str(self.out)))
        self.worker = FakeWorker()
        deps = UiDeps(
            library=self.lib, get_settings=self.holder.get, set_settings=self.holder.set,
            tokens=self.tokens, worker=self.worker, data_dir=self.tmp, fingerprint=FP,
            models_dir=self.tmp / "models",
            probe=lambda p: HwInfo(cores=8, ram_gb=16.0, avx2=True, free_disk_gb=100.0),
            local_ips=lambda: ["192.168.0.10"],
            diarizers=app.DIARIZERS,
            diar_download=lambda mid, d, cb: (self.diar_dl.append(mid), self.diar_dl_done.set()),
        )
        self.diar_dl = []
        self.diar_dl_done = threading.Event()  # 백그라운드 내려받기 스레드가 불렸다
        self.srv = make_ui_server(deps, port=0)
        self.port = self.srv.server_address[1]
        self.csrf = self.srv.csrf
        t = threading.Thread(target=self.srv.serve_forever, daemon=True)
        t.start()
        self.addCleanup(self.srv.server_close)
        self.addCleanup(self.srv.shutdown)

    def req(self, method, path, body=None, headers=None, host=None):
        c = http.client.HTTPConnection("127.0.0.1", self.port, timeout=10)
        h = {"Host": host or f"127.0.0.1:{self.port}"}
        h.update(headers or {})
        if isinstance(body, str):
            body = body.encode("utf-8")
        c.request(method, path, body=body, headers=h)
        r = c.getresponse()
        data = r.read()
        c.close()
        return r.status, dict(r.getheaders()), data.decode("utf-8", "replace")

    def get(self, path, **kw):
        return self.req("GET", path, **kw)

    def post_form(self, path, fields, csrf=True):
        f = dict(fields)
        if csrf:
            f["csrf"] = self.csrf
        return self.req("POST", path, body=urlencode(f),
                        headers={"Content-Type": "application/x-www-form-urlencoded"})

    def post_json(self, path, obj, csrf=True):
        h = {"Content-Type": "application/json"}
        if csrf:
            h["X-CSRF"] = self.csrf
        return self.req("POST", path, body=json.dumps(obj), headers=h)

    def make_done_rec(self, rid="r1"):
        wav = self.tmp / f"{rid}.wav"
        make_wav(wav)
        self.lib.add({"recording_id": rid, "mode": "meeting", "start": "2026-12-04T10:00:00+09:00",
                      "duration_s": 5}, str(wav))
        folder = pipeline.process(self.lib.get(rid), self.holder.get(), FakeStt(), FakeDiar(),
                                  self.lib, lambda st, p: None, lambda: False)
        return folder

    def settings_form(self, **over):
        f = {"output_dir": str(self.out), "stt_model": "small", "diar": "none", "llm_url": "",
             "llm_model": "", "llm_key": "", "ingest_port": "8443"}
        f.update(over)
        return f


class SecurityTests(UiBase):
    def test_ui_binds_loopback_only(self):
        self.assertEqual(self.srv.server_address[0], "127.0.0.1")
        st, _, body = self.get("/")
        self.assertEqual(st, 200)
        self.assertIn("받은 녹음", body)

    def test_post_without_csrf_rejected(self):
        st, _, _ = self.req("POST", "/process", body=b"", headers={"Content-Length": "0"})
        self.assertEqual(st, 403)
        st, _, _ = self.req("POST", "/process", body=b"", headers={"X-CSRF": "wrong"})
        self.assertEqual(st, 403)
        st, _, _ = self.post_form("/cancel", {"csrf": "wrong"}, csrf=False)
        self.assertEqual(st, 403)
        self.assertEqual(self.worker.calls, [])
        st, _, _ = self.req("POST", "/process", body=b"", headers={"X-CSRF": self.csrf})
        self.assertEqual(st, 200)
        self.assertEqual(self.worker.calls, ["all"])

    def test_foreign_host_header_rejected(self):
        for host in ("evil.example", f"evil.example:{self.port}", "127.0.0.1.evil.example",
                     f"192.168.0.10:{self.port}", "localhost:1"):
            st, _, _ = self.get("/", host=host)
            self.assertEqual(st, 403, host)
            st, _, _ = self.req("POST", "/process", body=b"", headers={"X-CSRF": self.csrf}, host=host)
            self.assertEqual(st, 403, host)
        self.assertEqual(self.worker.calls, [])
        self.assertEqual(self.get("/", host=f"localhost:{self.port}")[0], 200)
        self.assertEqual(self.get("/", host="localhost")[0], 200)

    def test_oversize_body_rejected(self):
        big = b"x" * (1024 * 1024 + 1)
        st, _, _ = self.req("POST", "/rec/r1/edits", body=big,
                            headers={"X-CSRF": self.csrf, "Content-Type": "application/json"})
        self.assertEqual(st, 413)

    def test_no_cors_headers_and_no_external_urls(self):
        from urllib.parse import urlparse
        from eardrop_pc import llm
        # 요약 공급자 주소는 설정 값(data-url·입력 칸)으로만 나오고 화면이 불러오지는 않는다
        allowed = {"127.0.0.1", "localhost"} | {urlparse(p["url"]).hostname for p in llm.PRESETS.values() if p["url"]}
        for path in ("/", "/settings", "/devices", "/results", "/static/style.css", "/static/app.js"):
            st, h, body = self.get(path)
            self.assertEqual(st, 200, path)
            self.assertFalse(any(k.lower().startswith("access-control-") for k in h), path)
            for m in re.finditer(r"https?://([^/\s\"'<>:]+)", body):
                self.assertIn(m.group(1), allowed, (path, m.group(0)))


class ApiTests(UiBase):
    def test_status_json_shape(self):
        self.lib.add({"recording_id": "a", "mode": "personal", "start": "2026-12-04T09:00:00"}, "a.wav")
        st, h, body = self.get("/status")
        self.assertEqual(st, 200)
        self.assertIn("application/json", h["Content-Type"])
        d = json.loads(body)
        for k in ("running", "rid", "stage", "progress", "counts"):
            self.assertIn(k, d)
        self.assertEqual(d["counts"]["received"], 1)
        self.assertEqual(d["counts"]["done"], 0)

    def test_process_one_and_cancel(self):
        self.lib.add({"recording_id": "a", "mode": "personal", "start": "x"}, "a.wav")
        self.assertEqual(self.post_json("/process/a", {})[0], 200)
        self.assertEqual(self.post_json("/cancel", {})[0], 200)
        self.assertEqual(self.worker.calls, [("one", "a"), "cancel"])
        self.assertEqual(self.post_json("/process/nope", {})[0], 404)
        st, h, _ = self.post_form("/process", {})
        self.assertEqual(st, 303)

    def test_recording_format_choice(self):
        self.lib.add({"recording_id": "a", "mode": "personal", "start": "x"}, "a.wav")
        page = self.get("/")[2]
        self.assertIn('name="format"', page)
        self.assertIn('value="lecture"', page)
        self.assertEqual(self.post_form("/process/a", {"format": "meeting"})[0], 303)
        self.assertEqual(self.worker.calls, [("one", "a", "meeting")])
        self.assertEqual(self.post_form("/process/a", {"format": "invalid"})[0], 400)

    def test_unknown_or_pathish_rid_rejected(self):
        for rid in ("nope", "..", "..%2F..", "a%2Fb", "%2E%2E"):
            self.assertEqual(self.get(f"/rec/{rid}/minutes")[0], 404, rid)
            self.assertEqual(self.post_json(f"/rec/{rid}/edits", {"names": {}, "moves": {}})[0], 404, rid)
        self.lib.add({"recording_id": "pending", "mode": "personal", "start": "x"}, "a.wav")
        self.assertEqual(self.get("/rec/pending/minutes")[0], 404)
        self.assertEqual(self.post_json("/rec/pending/edits", {"names": {}, "moves": {}})[0], 404)

    def test_edits_post_rewrites_outputs(self):
        folder = self.make_done_rec("r1")
        tx_before = (folder / "transcript.json").read_bytes()
        self.assertNotIn("김철수", (folder / "minutes.md").read_text(encoding="utf-8"))
        st, _, page = self.get("/rec/r1/minutes")
        self.assertEqual(st, 200)
        self.assertIn('name="eardrop-save-url" content="/rec/r1/edits"', page)
        self.assertIn(f'name="eardrop-csrf" content="{self.csrf}"', page)
        # 렌더러 JS가 보내는 헤더 이름으로도 저장된다
        st, _, body = self.req("POST", "/rec/r1/edits",
                               body=json.dumps({"names": {"1": "김철수"}, "moves": {"1": 1}}),
                               headers={"X-Eardrop-CSRF": self.csrf, "Content-Type": "application/json"})
        self.assertEqual(st, 200, body)
        self.assertEqual(json.loads(body), {"ok": True})
        md = (folder / "minutes.md").read_text(encoding="utf-8")
        html = (folder / "minutes.html").read_text(encoding="utf-8")
        self.assertIn("김철수", md)
        self.assertIn("김철수", html)
        self.assertNotIn("화자 2", md)  # 두 번째 발언도 화자 1(김철수)로 옮겨졌다
        self.assertEqual((folder / "transcript.json").read_bytes(), tx_before)
        self.assertEqual(json.loads((folder / "speakers.json").read_text(encoding="utf-8")), {"1": "김철수"})

    def test_edits_invalid_payload_400(self):
        folder = self.make_done_rec("r1")
        md_before = (folder / "minutes.md").read_bytes()
        for bad in ([], {"names": []}, {"moves": {"999": 1}}, {"moves": {"0": "x"}},
                    {"names": {"x": "a"}}, {"names": {"1": 5}}, {"moves": {"-1": 1}}):
            st, _, body = self.post_json("/rec/r1/edits", bad)
            self.assertEqual(st, 400, bad)
        st, _, _ = self.req("POST", "/rec/r1/edits", body=b"{not json",
                            headers={"X-CSRF": self.csrf, "Content-Type": "application/json"})
        self.assertEqual(st, 400)
        self.assertEqual((folder / "minutes.md").read_bytes(), md_before)

    def test_results_page_lists_done(self):
        self.make_done_rec("r1")
        st, _, body = self.get("/results")
        self.assertEqual(st, 200)
        self.assertIn("/rec/r1/minutes", body)


class SettingsTests(UiBase):
    def all_pages(self):
        return [self.get(p)[2] for p in ("/", "/settings", "/devices", "/results", "/status")]

    def test_settings_page_never_echoes_llm_key(self):
        st, _, _ = self.post_form("/settings", self.settings_form(
            llm_url="http://127.0.0.1:11434/v1", llm_model="qwen", llm_key=KEY))
        self.assertEqual(st, 303)
        self.assertEqual(self.holder.get().llm_key, KEY)
        for page in self.all_pages():
            self.assertNotIn(KEY, page)
        self.assertIn("저장됨", self.get("/settings")[2])
        # 같은 주소에서 키만 빈 칸으로 다시 저장하면 기존 키를 유지한다
        st, _, _ = self.post_form("/settings", self.settings_form(
            llm_url="http://127.0.0.1:11434/v1", llm_model="qwen2"))
        self.assertEqual(st, 303)
        self.assertEqual(self.holder.get().llm_key, KEY)
        self.assertEqual(self.holder.get().llm_model, "qwen2")
        for page in self.all_pages():
            self.assertNotIn(KEY, page)
        # 지우기를 고르면 지운다
        self.post_form("/settings", self.settings_form(
            llm_url="http://127.0.0.1:11434/v1", llm_key_clear="1"))
        self.assertEqual(self.holder.get().llm_key, "")

    def test_settings_saved_values(self):
        st, _, _ = self.post_form("/settings", self.settings_form(
            stt_model="medium", copy_audio="1", auto_process="1", ingest_port="9443"))
        self.assertEqual(st, 303)
        s = self.holder.get()
        self.assertEqual((s.stt_model, s.copy_audio, s.auto_process, s.ingest_port),
                         ("medium", True, True, 9443))
        self.post_form("/settings", self.settings_form())
        s = self.holder.get()
        self.assertEqual((s.copy_audio, s.auto_process), (False, False))

    def test_invalid_settings_400(self):
        before = self.holder.get()
        for over in ({"stt_model": "bogus"}, {"diar": "nemo"}, {"ingest_port": "abc"},
                     {"ingest_port": "80"}, {"llm_url": "ftp://x"}, {"output_dir": "상대/경로"}):
            st, _, body = self.post_form("/settings", self.settings_form(**over))
            self.assertEqual(st, 400, over)
            self.assertRegex(body, "[가-힣]")
        self.assertEqual(self.holder.get(), before)

    def test_settings_page_lists_models_and_hw(self):
        body = self.get("/settings")[2]
        for mid in ("tiny", "small", "large-v3"):
            self.assertIn(f'value="{mid}"', body)
        self.assertIn("화자분리 안 함", body)
        self.assertIn("16.0", body)  # RAM
        self.assertIn('value="nemotron"', body)
        self.assertIn("추가 패키지", body)
        self.assertIn('action="/models/nemotron/download"', body)
        self.assertIn("Hugging Face에서 받으며 OpenMDW-1.1 라이선스 적용", body)

    def test_download_status_shown_in_matching_card(self):
        from eardrop_pc.ui import pages
        from eardrop_pc.diar.catalog import DIAR_MODELS
        from eardrop_pc.stt.catalog import MODELS
        s = self.holder.get()
        hw = HwInfo(cores=8, ram_gb=16.0, avx2=True, free_disk_gb=100.0)
        for mid, card in (("nemotron", "화자분리 모델"), ("small", "음성 인식 모델")):
            body = pages.settings_page(s, [(m, False) for m in MODELS], app.DIARIZERS, hw, [], "small",
                                       "c", {"running": True, "model": mid, "error": ""}, "",
                                       [(m, False) for m in DIAR_MODELS])
            idx = body.index(f"내려받는 중: {mid}")
            # 상태 글은 해당 카드 제목 뒤, 다음 카드 시작 전에 있어야 한다
            start = body.index(card)
            nxt = body.find('class="card', start + 1)
            self.assertTrue(start < idx < (nxt if nxt != -1 else len(body)), mid)
            self.assertEqual(body.count(f"내려받는 중: {mid}"), 1)

    def test_diar_model_download_and_choice(self):
        st, _, _ = self.post_form("/models/nemotron/download", {})
        self.assertEqual(st, 303)
        self.assertTrue(self.diar_dl_done.wait(30))  # 짧은 폴링 대신 이벤트로 기다린다(부하가 큰 실행에서도 안정)
        self.assertEqual(self.diar_dl, ["nemotron"])
        self.post_form("/settings", self.settings_form(diar="nemotron"))
        self.assertEqual(self.holder.get().diar, "nemotron")


class PairingTextTests(unittest.TestCase):
    def test_pairing_text_contains_url_token_fingerprint(self):
        text = pairing.device_config("192.168.0.10", 8443, "TOKEN123", FP)
        self.assertIn("https://192.168.0.10:8443", text)
        self.assertNotIn("https://192.168.0.10:8443/", text)
        self.assertIn("TOKEN123", text)
        self.assertIn(FP, text)
        self.assertRegex(text, "[가-힣]")


class DeviceTests(UiBase):
    def test_token_issue_shows_plaintext_once_and_revoke(self):
        st, _, body = self.post_form("/tokens", {"mode": "meeting", "label": "회의실", "host": "192.168.0.10"})
        self.assertEqual(st, 200)
        m = re.search(r"토큰: ([A-Za-z0-9_-]{20,})", body)
        self.assertIsNotNone(m, body)
        tok = m.group(1)
        self.assertEqual(self.tokens.verify(tok), "meeting")
        self.assertIn("https://192.168.0.10:8443", body)
        self.assertIn(FP, body)
        devices = self.get("/devices")[2]
        self.assertNotIn(tok, devices)
        self.assertIn("회의실", devices)
        self.assertIn("192.168.0.10", devices)
        # 같은 이름은 거절
        self.assertEqual(self.post_form("/tokens", {"mode": "meeting", "label": "회의실"})[0], 400)
        self.assertEqual(self.post_form("/tokens", {"mode": "boss", "label": "x"})[0], 400)
        st, _, _ = self.post_form("/tokens/revoke", {"label": "회의실"})
        self.assertEqual(st, 303)
        self.assertIsNone(self.tokens.verify(tok))
        self.assertNotIn("회의실", self.get("/devices")[2])


if __name__ == "__main__":
    unittest.main()


class AppWiringTests(unittest.TestCase):
    def setUp(self):
        import os
        self.tmp = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, self.tmp, True)
        old = os.environ.get("EARDROP_DATA")
        os.environ["EARDROP_DATA"] = str(self.tmp)
        self.addCleanup(lambda: os.environ.pop("EARDROP_DATA") if old is None
                        else os.environ.__setitem__("EARDROP_DATA", old))
        from eardrop_pc import settings
        settings.save(Settings(ingest_port=0, ui_port=0), self.tmp / "settings.json")

    def test_app_recovers_before_start_and_auto_process_hook(self):
        from eardrop_pc import app as app_mod
        lib = Library(self.tmp / "library.db")
        lib.add({"recording_id": "stuck", "mode": "personal", "start": "x"}, "a.wav")
        lib.set_status("stuck", "processing")
        a = app_mod.App(ui_port=0)
        self.addCleanup(a.stop)
        self.assertEqual(a.library.get("stuck").status, "failed")
        self.assertEqual(a.ui_srv.server_address[0], "127.0.0.1")
        calls = []
        a.worker.start_all = lambda **kw: calls.append(kw)
        a._on_received()
        self.assertEqual(calls, [])
        a.settings.set(replace(a.settings.get(), auto_process=True))
        a._on_received()
        self.assertEqual(calls, [{"include_failed": False}])
        a.start()
        c = http.client.HTTPConnection("127.0.0.1", a.ui_srv.server_address[1], timeout=10)
        c.request("GET", "/")
        r = c.getresponse()
        r.read()
        c.close()
        self.assertEqual(r.status, 200)


class DevicesIssuedTimeTest(unittest.TestCase):
    """발급한 토큰의 '발급' 칸은 ISO 원문이 아니라 현지 시각의 한국어 형식으로 보인다."""

    def test_issued_time_korean_local(self):
        import os
        import time
        from eardrop_pc.ui import pages
        if not hasattr(time, "tzset"):
            self.skipTest("time.tzset 없음(Windows)")
        old = os.environ.get("TZ")
        os.environ["TZ"] = "Asia/Seoul"
        time.tzset()
        try:
            tokens = [{"label": "샘플 기기 A", "mode": "meeting", "created": "2026-12-04T05:02:41+00:00"}]
            html = pages.devices(tokens, ["192.168.0.10"], FP, 8443, "c")
        finally:
            if old is None:
                os.environ.pop("TZ", None)
            else:
                os.environ["TZ"] = old
            time.tzset()
        self.assertIn("2026년 12월 4일(금) 14:02", html)
        self.assertNotIn("2026-12-04T05:02:41", html)

    def test_issued_time_unparsable_kept(self):
        from eardrop_pc.ui import pages
        html = pages.devices([{"label": "x", "mode": "personal", "created": None}], [], "", 8443, "c")
        self.assertNotIn("None", html)
