import hashlib
import json
import os
import shutil
import sys
import tempfile
import threading
import unittest
import urllib.error
import urllib.request

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import server  # noqa: E402

CHUNK = 256 * 1024


class MockReceiverTest(unittest.TestCase):
    def setUp(self):
        self.out = tempfile.mkdtemp()
        self.httpd = server.make_server("127.0.0.1", 0, {"personal": "T1", "meeting": "T2"}, self.out)
        self.port = self.httpd.server_address[1]
        self.thread = threading.Thread(target=self.httpd.serve_forever, daemon=True)
        self.thread.start()
        self.data = os.urandom(1024 * 1024)
        self.sha = hashlib.sha256(self.data).hexdigest()

    def tearDown(self):
        self.httpd.shutdown()
        self.httpd.server_close()
        shutil.rmtree(self.out, ignore_errors=True)

    def call(self, method, path, body=None, token="T1", raw=None):
        data = raw if raw is not None else (json.dumps(body).encode() if body is not None else None)
        r = urllib.request.Request(f"http://127.0.0.1:{self.port}{path}", data=data, method=method)
        if token:
            r.add_header("Authorization", f"Bearer {token}")
        try:
            with urllib.request.urlopen(r) as resp:
                return resp.status, json.loads(resp.read() or b"{}")
        except urllib.error.HTTPError as e:
            txt = e.read()
            e.close()
            return e.code, (json.loads(txt) if txt else {})

    def meta(self, rid="a" * 32, sha=None, total=None):
        return {"recording_id": rid, "sha256": sha or self.sha, "total_bytes": total or len(self.data), "mode": "personal"}

    def start(self, **kw):
        return self.call("POST", "/ingest/personal/start", self.meta(**kw))

    def put(self, uid, off, n=CHUNK):
        return self.call("PUT", f"/ingest/personal/{uid}?offset={off}", raw=self.data[off:off + n])

    def test_start_twice_same_upload(self):
        s1, b1 = self.start()
        s2, b2 = self.start()
        self.assertEqual((s1, s2), (200, 200))
        self.assertEqual(b1["upload_id"], b2["upload_id"])
        self.assertEqual(b2["offset"], 0)

    def test_chunk_offset_mismatch_409(self):
        _, b = self.start()
        s, body = self.call("PUT", f"/ingest/personal/{b['upload_id']}?offset=10", raw=b"x" * 10)
        self.assertEqual(s, 409)
        self.assertEqual(body["offset"], 0)

    def test_resume_after_partial(self):
        _, b = self.start()
        self.put(b["upload_id"], 0)
        self.put(b["upload_id"], CHUNK)
        s, b2 = self.start()
        self.assertEqual(b2["upload_id"], b["upload_id"])
        self.assertEqual(b2["offset"], 2 * CHUNK)

    def test_resent_chunk_ignored_ok(self):
        _, b = self.start()
        self.put(b["upload_id"], 0)
        s, body = self.put(b["upload_id"], 0)  # 응답이 유실돼 같은 조각을 다시 보냄
        self.assertEqual(s, 200)
        self.assertEqual(body["received"], CHUNK)

    def test_unknown_upload_id_410(self):
        s, _ = self.call("PUT", "/ingest/personal/nope?offset=0", raw=b"x")
        self.assertEqual(s, 410)
        s, _ = self.call("POST", "/ingest/personal/nope/finish", {"sha256": self.sha})
        self.assertEqual(s, 410)

    def test_finish_checks_sha256(self):
        _, b = self.start()
        for off in range(0, len(self.data), CHUNK):
            self.put(b["upload_id"], off)
        s, _ = self.call("POST", f"/ingest/personal/{b['upload_id']}/finish", {"sha256": "0" * 64})
        self.assertEqual(s, 422)
        # 해시가 맞지 않은 업로드는 버려진다: 같은 upload_id 는 410, start 부터 다시
        s, _ = self.call("POST", f"/ingest/personal/{b['upload_id']}/finish", {"sha256": self.sha})
        self.assertEqual(s, 410)
        s, b2 = self.start()
        self.assertEqual(b2["offset"], 0)

    def test_finish_before_all_bytes_409(self):
        _, b = self.start()
        self.put(b["upload_id"], 0)
        s, body = self.call("POST", f"/ingest/personal/{b['upload_id']}/finish", {"sha256": self.sha})
        self.assertEqual(s, 409)
        self.assertEqual(body["offset"], CHUNK)

    def test_finish_twice_ok(self):
        _, b = self.start()
        for off in range(0, len(self.data), CHUNK):
            self.put(b["upload_id"], off)
        self.call("POST", f"/ingest/personal/{b['upload_id']}/finish", {"sha256": self.sha})
        s, body = self.call("POST", f"/ingest/personal/{b['upload_id']}/finish", {"sha256": self.sha})
        self.assertEqual((s, body.get("ok")), (200, True))

    def test_start_after_done_reports_complete(self):
        _, b = self.start()
        for off in range(0, len(self.data), CHUNK):
            self.put(b["upload_id"], off)
        self.call("POST", f"/ingest/personal/{b['upload_id']}/finish", {"sha256": self.sha})
        s, b2 = self.start()
        self.assertEqual(s, 200)
        self.assertEqual(b2["offset"], len(self.data))
        self.assertTrue(b2.get("done"))

    def test_path_traversal_recording_id_rejected(self):
        for rid in ["../../../tmp/evil", "a/b", "", "x" * 65]:
            s, _ = self.start(rid=rid)
            self.assertEqual(s, 400, rid)

    def test_malformed_meta_rejected_400(self):
        good = self.meta()
        for bad in [dict(good, recording_id=[1]), dict(good, recording_id=123), dict(good, sha256="zz"),
                    dict(good, sha256=["a"]), dict(good, total_bytes=-5), dict(good, total_bytes="x")]:
            s, _ = self.call("POST", "/ingest/personal/start", bad)
            self.assertEqual(s, 400, bad)

    def test_repeat_finish_with_wrong_sha_422(self):
        _, b = self.start()
        for off in range(0, len(self.data), CHUNK):
            self.put(b["upload_id"], off)
        self.assertEqual(self.call("POST", f"/ingest/personal/{b['upload_id']}/finish", {"sha256": self.sha})[0], 200)
        s, body = self.call("POST", f"/ingest/personal/{b['upload_id']}/finish", {"sha256": "0" * 64})
        self.assertEqual((s, body), (422, {"error": "sha256_mismatch"}))  # 명세 2절: 해시 불일치는 422

    def test_wrong_bytes_422_then_restart_from_zero(self):
        _, b = self.start()
        for off in range(0, len(self.data), CHUNK):
            self.call("PUT", f"/ingest/personal/{b['upload_id']}?offset={off}", raw=b"x" * CHUNK)
        s, _ = self.call("POST", f"/ingest/personal/{b['upload_id']}/finish", {"sha256": self.sha})
        self.assertEqual(s, 422)
        s, b2 = self.start()  # 다시 시작하면 0 부터(같은 422 가 끝없이 반복되지 않게)
        self.assertEqual((s, b2["offset"], b2["done"]), (200, 0, False))
        for off in range(0, len(self.data), CHUNK):
            self.put(b2["upload_id"], off)
        s, body = self.call("POST", f"/ingest/personal/{b2['upload_id']}/finish", {"sha256": self.sha})
        self.assertEqual((s, body), (200, {"ok": True}))

    def test_finish_sha_case_insensitive(self):
        _, b = self.start()
        for off in range(0, len(self.data), CHUNK):
            self.put(b["upload_id"], off)
        s, body = self.call("POST", f"/ingest/personal/{b['upload_id']}/finish", {"sha256": self.sha.upper()})
        self.assertEqual((s, body), (200, {"ok": True}))
        s, body = self.call("POST", f"/ingest/personal/{b['upload_id']}/finish", {"sha256": self.sha.upper()})
        self.assertEqual((s, body), (200, {"ok": True}))

    def test_start_json_over_1mb_413(self):
        s, body = self.call("POST", "/ingest/personal/start", raw=b" " * (1024 * 1024))
        self.assertEqual((s, body), (413, {"error": "too_large"}))  # eardrop-pc 와 같은 코드

    def test_non_numeric_content_length_400(self):
        _, b = self.start()
        r = urllib.request.Request(f"http://127.0.0.1:{self.port}/ingest/personal/{b['upload_id']}?offset=0", data=b"x", method="PUT")
        r.add_header("Authorization", "Bearer T1")
        r.add_unredirected_header("Content-Length", "abc")
        try:
            urllib.request.urlopen(r)
            code = 200
        except urllib.error.HTTPError as e:
            code = e.code
            e.close()
        except Exception:
            code = -1  # 클라이언트가 먼저 거부한 경우
        self.assertIn(code, (400, -1))

    def test_same_recording_id_different_sha_409(self):
        self.start()
        s, body = self.start(sha="f" * 64)
        self.assertEqual(s, 409)
        self.assertEqual(body["error"], "id_conflict")

    def test_chunk_over_10mb_413(self):
        _, b = self.start()
        s, _ = self.call("PUT", f"/ingest/personal/{b['upload_id']}?offset=0", raw=b"x" * (10 * 1024 * 1024))
        self.assertEqual(s, 413)

    def test_auth_401_403(self):
        s, _ = self.call("POST", "/ingest/personal/start", self.meta(), token=None)
        self.assertEqual(s, 401)
        s, _ = self.call("POST", "/ingest/personal/start", self.meta(), token="wrong")
        self.assertEqual(s, 401)
        s, _ = self.call("POST", "/ingest/personal/start", self.meta(), token="T2")  # 회의 토큰으로 개인 경로
        self.assertEqual(s, 403)

    def test_received_file_equals_original(self):
        _, b = self.start()
        for off in range(0, len(self.data), 4 * CHUNK):
            self.put(b["upload_id"], off, 4 * CHUNK)
        s, body = self.call("POST", f"/ingest/personal/{b['upload_id']}/finish", {"sha256": self.sha})
        self.assertEqual(s, 200)
        path = os.path.join(self.out, "personal", "a" * 32 + ".wav")
        with open(path, "rb") as f:
            self.assertEqual(f.read(), self.data)
        with open(os.path.join(self.out, "personal", "a" * 32 + ".json")) as f:
            self.assertEqual(json.load(f)["recording_id"], "a" * 32)


if __name__ == "__main__":
    unittest.main()
