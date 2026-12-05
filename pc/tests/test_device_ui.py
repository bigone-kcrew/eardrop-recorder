import hashlib
import http.client
import json
import tempfile
import threading
import time
import unittest
from pathlib import Path
from urllib.parse import urlencode

from eardrop_pc.device_update import Firmware
from eardrop_pc.device_setup import DeviceError
from eardrop_pc.settings import Settings
from eardrop_pc.tokens import TokenStore
from eardrop_pc.ui.server import UiDeps, make_ui_server

PIN = "ab" * 32
IMAGE = bytearray(100000)
IMAGE[0] = 0xe9
IMAGE[12:14] = (9).to_bytes(2, "little")
IMAGE[32:36] = (0xabcd5432).to_bytes(4, "little")
IMAGE = bytes(IMAGE)
FW = Firmware("firmware-v0.4.0", hashlib.sha256(IMAGE).hexdigest(), IMAGE)


class Device:
    def __init__(self):
        self.calls = []
        self.error = None
        self.entered = threading.Event()
        self.release = None

    def send_server(self, *args):
        self.calls.append(("server", args))
        if self.error:
            raise self.error

    def upload_firmware(self, *args):
        self.calls.append(("upload", args))
        self.entered.set()
        if self.release:
            self.release.wait(3)
        if self.error:
            raise self.error


class DeviceUiTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name)
        self.tokens = TokenStore(self.root / "tokens.json")
        self.device = Device()
        self.settings = Settings()
        self.download_calls = []
        self.download_entered = threading.Event()
        self.download_release = threading.Event()
        self.download_result = FW
        self.ips = ["192.168.0.10"]
        self.deps = UiDeps(library=None, get_settings=lambda: self.settings, set_settings=lambda s: None,
                           tokens=self.tokens, worker=None, data_dir=self.root, fingerprint=PIN,
                           models_dir=self.root, local_ips=lambda: list(self.ips),
                           device_client=lambda: self.device, firmware_download=self.downloader)
        self.srv = make_ui_server(self.deps)
        self.port = self.srv.server_address[1]
        self.csrf = self.srv.csrf
        self.thread = threading.Thread(target=self.srv.serve_forever, daemon=True)
        self.thread.start()
        self.addCleanup(self.srv.server_close)
        self.addCleanup(self.srv.shutdown)
        self.addCleanup(self.download_release.set)

    def downloader(self):
        self.download_calls.append(True)
        self.download_entered.set()
        self.download_release.wait(3)
        if isinstance(self.download_result, Exception):
            raise self.download_result
        return self.download_result

    def req(self, method, path, form=None, csrf=True, host=None):
        conn = http.client.HTTPConnection("127.0.0.1", self.port, timeout=3)
        headers = {"Host": host or f"127.0.0.1:{self.port}"}
        if csrf:
            headers["X-CSRF"] = self.csrf
        data = None
        if method == "POST":
            data = urlencode(form or {})
            headers["Content-Type"] = "application/x-www-form-urlencoded"
        try:
            conn.request(method, path, data, headers)
            response = conn.getresponse()
            return response.status, response.read().decode()
        finally:
            conn.close()

    def status(self):
        code, raw = self.req("GET", "/device/firmware")
        self.assertEqual(code, 200)
        return json.loads(raw)

    def wait_ready(self):
        for _ in range(100):
            state = self.status()
            if not state["running"]:
                return state
            time.sleep(.01)
        self.fail("download did not finish")

    def loaded(self):
        self.download_release.set()
        self.assertEqual(self.req("POST", "/device/firmware/download")[0], 202)
        self.assertTrue(self.wait_ready()["ready"])

    def profile(self, mode="personal"):
        return {"mode": mode, "url": "https://192.168.0.10:8443", "pin": PIN,
                "token": self.tokens.create(mode, "fixture")}

    def test_new_routes_are_host_and_csrf_protected_before_calls(self):
        for path in ("/device/server", "/device/firmware/download", "/device/firmware/upload"):
            self.assertEqual(self.req("POST", path, csrf=False)[0], 403)
            self.assertEqual(self.req("POST", path, host="attacker.example")[0], 403)
        self.assertEqual(self.req("GET", "/device/firmware", host="attacker.example")[0], 403)
        self.assertFalse(self.device.calls)
        self.assertFalse(self.download_calls)

    def test_pairing_requires_active_token_of_selected_mode(self):
        form = self.profile()
        form["mode"] = "meeting"
        self.assertEqual(self.req("POST", "/device/server", form)[0], 403)
        form["mode"] = "personal"
        self.tokens.revoke("fixture")
        self.assertEqual(self.req("POST", "/device/server", form)[0], 403)
        self.assertFalse(self.device.calls)

    def test_pairing_uses_captured_profile_without_ap_destination_override(self):
        form = self.profile()
        self.ips = ["192.168.4.2"]
        form["base_url"] = "http://attacker.example"
        code, raw = self.req("POST", "/device/server", form)
        self.assertEqual(code, 200)
        self.assertEqual(json.loads(raw), {"ok": True})
        self.assertEqual(self.device.calls, [("server", ("personal", "https://192.168.0.10:8443", form["token"], PIN))])
        self.assertNotIn(form["token"], raw)

    def test_issue_page_contains_transfer_form_with_original_lan_address(self):
        code, raw = self.req("POST", "/tokens", {"label": "current", "mode": "personal", "host": self.ips[0]})
        self.assertEqual(code, 200)
        self.assertIn('id="device-server-form"', raw)
        self.assertLess(raw.index('id="device-server-form"'), raw.index('data-copy="pair-text"'))
        self.assertIn('직접 입력하기 (대안)', raw)
        self.assertIn('name="url" value="https://192.168.0.10:8443"', raw)
        self.assertIn('/static/device.js', raw)
        self.assertIn('id="device-fw-download"', raw)
        self.assertIn('href="/device"', self.req("GET", "/devices")[1])
        self.assertEqual(self.req("GET", "/device")[0], 200)
        self.assertEqual(self.req("GET", "/static/device.js")[0], 200)

    def test_download_runs_in_background_and_rejects_duplicate_or_upload(self):
        self.assertEqual(self.req("POST", "/device/firmware/download")[0], 202)
        self.assertTrue(self.download_entered.wait(1))
        self.assertTrue(self.status()["running"])
        self.assertEqual(self.req("POST", "/device/firmware/download")[0], 409)
        self.assertEqual(self.req("POST", "/device/firmware/upload")[0], 409)
        self.assertEqual(len(self.download_calls), 1)
        self.assertFalse(self.device.calls)
        self.download_release.set()
        state = self.wait_ready()
        self.assertEqual(set(state), {"running", "ready", "tag", "error"})
        self.assertEqual(state["tag"], FW.tag)
        self.assertTrue(state["ready"])
        self.assertNotIn(FW.sha256, json.dumps(state))

    def test_failed_download_clears_previous_firmware_and_hides_exception(self):
        self.loaded()
        self.download_result = RuntimeError("secret-token " + str(IMAGE[:100]))
        self.assertEqual(self.req("POST", "/device/firmware/download")[0], 202)
        state = self.wait_ready()
        self.assertFalse(state["ready"])
        self.assertEqual(state["tag"], "")
        self.assertNotIn("secret-token", state["error"])
        self.assertEqual(self.req("POST", "/device/firmware/upload")[0], 409)

    def test_uploaded_bytes_are_verified_in_memory_and_operations_cannot_overlap(self):
        self.loaded()
        self.device.release = threading.Event()
        self.addCleanup(self.device.release.set)
        result = []
        thread = threading.Thread(target=lambda: result.append(self.req("POST", "/device/firmware/upload")))
        thread.start()
        self.assertTrue(self.device.entered.wait(1))
        self.assertEqual(self.req("POST", "/device/firmware/download")[0], 409)
        self.assertEqual(self.req("POST", "/device/firmware/upload")[0], 409)
        self.device.release.set()
        thread.join(2)
        self.assertEqual(result[0][0], 200)
        self.assertEqual(self.device.calls, [("upload", (IMAGE, FW.sha256))])
        self.assertFalse(list(self.root.glob("*.bin")))

    def test_errors_never_echo_token_or_firmware_bytes(self):
        form = self.profile()
        self.device.error = RuntimeError("secret-token " + form["token"])
        code, raw = self.req("POST", "/device/server", form)
        self.assertEqual(code, 502)
        self.assertNotIn(form["token"], raw)
        self.assertNotIn("secret-token", raw)
        self.loaded()
        code, raw = self.req("POST", "/device/firmware/upload")
        self.assertEqual(code, 502)
        self.assertNotIn("secret-token", raw)
        self.assertNotIn("secret-token", json.dumps(self.status()))

    def test_bad_downloader_image_is_never_ready(self):
        self.download_result = Firmware(FW.tag, FW.sha256, b"wrong")
        self.download_release.set()
        self.assertEqual(self.req("POST", "/device/firmware/download")[0], 202)
        self.assertFalse(self.wait_ready()["ready"])
        self.assertEqual(self.req("POST", "/device/firmware/upload")[0], 409)

    def test_expected_missing_release_error_is_useful(self):
        self.download_result = DeviceError("아직 내려받을 firmware.bin·firmware.sha256 릴리즈가 없습니다. 소스 ZIP으로는 갱신할 수 없습니다.")
        self.download_release.set()
        self.assertEqual(self.req("POST", "/device/firmware/download")[0], 202)
        self.assertIn("소스 ZIP으로는 갱신할 수 없습니다", self.wait_ready()["error"])
