"""기기 AP 전송과 펌웨어 다운로드: 실제 기기·외부 서버에는 요청하지 않는다."""
import hashlib
import io
import json
import unittest
from unittest.mock import patch
from urllib.parse import parse_qs, urlparse

from eardrop_pc import device_setup, device_update


class Reply(io.BytesIO):
    def __enter__(self):
        return self

    def __exit__(self, *args):
        self.close()


class FakeOpener:
    def __init__(self, replies):
        self.replies = iter(replies)
        self.requests = []

    def open(self, request, timeout):
        self.requests.append(request)
        value = next(self.replies)
        if isinstance(value, Exception):
            raise value
        return Reply(value if isinstance(value, bytes) else json.dumps(value).encode())


STATUS = {"device_id": "rec-test", "firmware": "0.4.0", "battery_mv": 3900,
          "csrf": "1234567890abcdef"}
PIN = "a" * 64
_image = bytearray(100000)
_image[0] = 0xe9
_image[12:14] = b"\x09\x00"  # ESP32-S3
_image[32:36] = b"\x32\x54\xcd\xab"  # ESP app descriptor
BIN = bytes(_image)
SHA = hashlib.sha256(BIN).hexdigest()


class DeviceTests(unittest.TestCase):
    def test_transfer_form_never_places_secret_in_get_query_without_javascript(self):
        from html.parser import HTMLParser
        from eardrop_pc.ui.device_pages import transfer_form
        class Forms(HTMLParser):
            forms = []
            def handle_starttag(self, tag, attrs):
                if tag == "form":
                    self.forms.append(dict(attrs))
        parser = Forms()
        parser.feed(transfer_form("personal", "https://pc", "secret", PIN, "csrf"))
        form = parser.forms[0]
        self.assertEqual(form.get("method", "get").lower(), "post")
        self.assertEqual(form.get("action"), "/device/server")

    def test_setup_posts_only_selected_server_with_session_csrf(self):
        op = FakeOpener([STATUS, {"ok": True}])
        client = device_setup.DeviceClient(opener=op)
        client.send_server("personal", "https://192.168.1.5:8443", "test-token", PIN)
        req = op.requests[1]
        self.assertEqual(req.full_url, "http://192.168.4.1/server")
        self.assertEqual(parse_qs(req.data.decode()), {
            "t": [STATUS["csrf"]], "mode": ["personal"], "url": ["https://192.168.1.5:8443"],
            "token": ["test-token"], "pin": [PIN]})

    def test_invalid_profile_is_rejected_before_contact(self):
        for mode, url, token, pin in (("bad", "https://pc", "t", PIN),
                                      ("personal", "http://pc", "t", PIN),
                                      ("personal", "https://pc", "", PIN),
                                      ("personal", "https://pc", "t", "bad")):
            op = FakeOpener([])
            with self.assertRaises(device_setup.DeviceError):
                device_setup.DeviceClient(opener=op).send_server(mode, url, token, pin)
            self.assertEqual(op.requests, [])

    def test_bad_status_never_sends_secret(self):
        op = FakeOpener([{"firmware": "0.3.0"}])
        with self.assertRaises(device_setup.DeviceError):
            device_setup.DeviceClient(opener=op).send_server("meeting", "https://pc", "secret", PIN)
        self.assertEqual(len(op.requests), 1)
        self.assertIsNone(op.requests[0].data)

    def test_http_200_is_not_enough_to_confirm_save(self):
        op = FakeOpener([STATUS, {"ok": False, "error": "secret"}])
        with self.assertRaises(device_setup.DeviceError) as caught:
            device_setup.DeviceClient(opener=op).send_server("meeting", "https://pc", "secret", PIN)
        self.assertNotIn("secret", str(caught.exception))

    def test_upload_requires_battery_and_matching_hash_before_post(self):
        for battery in (0, 3799):
            op = FakeOpener([dict(STATUS, battery_mv=battery)])
            with self.assertRaises(device_setup.DeviceError):
                device_setup.DeviceClient(opener=op).upload_firmware(BIN, SHA)
            self.assertEqual(len(op.requests), 1)
        op = FakeOpener([])
        with self.assertRaises(device_setup.DeviceError):
            device_setup.DeviceClient(opener=op).upload_firmware(BIN, "0" * 64)
        self.assertFalse(op.requests)

    def test_multipart_contains_verified_app_image_and_csrf_query(self):
        op = FakeOpener([STATUS, "갱신했어요".encode()])
        device_setup.DeviceClient(opener=op).upload_firmware(BIN, SHA)
        req = op.requests[-1]
        query = parse_qs(urlparse(req.full_url).query)
        self.assertEqual(query, {"t": [STATUS["csrf"]], "sha": [SHA]})
        self.assertIn(BIN, req.data)
        self.assertIn(b'filename="firmware.bin"', req.data)


class FirmwareTests(unittest.TestCase):
    def test_reject_bootloader_merged_image_wrong_chip_and_outside_partition(self):
        bad_descriptor = bytearray(BIN); bad_descriptor[32:36] = bytes(4)
        wrong_chip = bytearray(BIN); wrong_chip[12:14] = bytes(2)
        for data in (BIN[:2048], bytes(bad_descriptor), bytes(wrong_chip), BIN + bytes(0x330001)):
            with self.assertRaises(device_setup.DeviceError):
                device_setup.check_firmware(data, hashlib.sha256(data).hexdigest())

    def release(self, tag="firmware-v0.4.0"):
        return {"tag_name": tag, "draft": False, "prerelease": False,
                "assets": [{"name": "firmware.bin"}, {"name": "firmware.sha256"}]}

    def test_select_firmware_release_not_latest_pc_release(self):
        op = FakeOpener([[self.release("pc-v0.2.0"), self.release()], SHA.encode(), BIN])
        result = device_update.download_release(opener=op)
        self.assertEqual((result.tag, result.sha256, result.data), ("firmware-v0.4.0", SHA, BIN))
        self.assertEqual(op.requests[1].full_url,
                         "https://github.com/bigone-kcrew/eardrop-recorder/releases/download/firmware-v0.4.0/firmware.sha256")

    def test_hash_mismatch_and_non_app_image_rejected(self):
        for data, digest in ((BIN, "0" * 64), (b"<html>" * 400, hashlib.sha256(b"<html>" * 400).hexdigest())):
            op = FakeOpener([[self.release()], digest.encode(), data])
            with self.assertRaises(device_setup.DeviceError):
                device_update.download_release(opener=op)

    def test_draft_prerelease_and_missing_assets_not_selected(self):
        for release in (dict(self.release(), draft=True), dict(self.release(), prerelease=True),
                        dict(self.release(), assets=[])):
            with self.assertRaises(device_setup.DeviceError):
                device_update.download_release(opener=FakeOpener([[release]]))

    def test_redirect_rejects_http_and_unknown_host(self):
        handler = device_update.GitHubRedirect()
        from urllib.request import Request
        req = Request("https://github.com/bigone-kcrew/eardrop-recorder/releases/download/firmware-v0.4.0/firmware.bin")
        for target in ("http://github.com/file", "https://attacker.example/file", "https://github.com@attacker.example/file"):
            with self.assertRaises(device_setup.DeviceError):
                handler.redirect_request(req, None, 302, "moved", {}, target)

    def test_oversized_binary_is_rejected(self):
        with patch.object(device_update, "MAX_FIRMWARE_BYTES", 1024):
            op = FakeOpener([[self.release()], SHA.encode(), BIN])
            with self.assertRaises(device_setup.DeviceError):
                device_update.download_release(opener=op)
