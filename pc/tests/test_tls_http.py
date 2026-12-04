import hashlib
import http.client
import json
import os
import shutil
import ssl
import tempfile
import threading
import unittest
from pathlib import Path

from eardrop_pc import ingest_http, tls
from eardrop_pc.ingest import Ingest
from eardrop_pc.store import Library
from eardrop_pc.tokens import TokenStore

try:
    import cryptography  # noqa: F401
    HAVE_CRYPTO = True
except ImportError:
    HAVE_CRYPTO = False

RID = "b" * 32


class ServerCase(unittest.TestCase):
    ctx = None

    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, self.tmp, True)
        self.tokens = TokenStore(self.tmp / "tokens.json")
        self.tok = self.tokens.create("personal", "p")
        self.lib = Library(self.tmp / "lib.db")
        self.ing = Ingest(self.tmp / "root", self.tokens, self.lib)
        self.srv = ingest_http.make_server("127.0.0.1", 0, self.ing, self.ctx)
        self.port = self.srv.server_address[1]
        self.thread = threading.Thread(target=self.srv.serve_forever, daemon=True)
        self.thread.start()
        self.addCleanup(self.stop)

    def stop(self):
        self.srv.shutdown()
        self.srv.server_close()
        self.thread.join(5)

    def conn(self):
        return http.client.HTTPConnection("127.0.0.1", self.port, timeout=10)

    def call(self, method, path, body=None, token="", conn=None):
        c = conn or self.conn()
        h = {"Authorization": "Bearer " + (token or self.tok)}
        c.request(method, path, body=body, headers=h)
        r = c.getresponse()
        raw = r.read()
        c.close()
        return r.status, raw


class HttpTests(ServerCase):
    def test_http_full_upload_matches_sha(self):
        data = os.urandom(300_000)
        sha = hashlib.sha256(data).hexdigest()
        meta = {"recording_id": RID, "sha256": sha, "total_bytes": len(data), "mode": "personal",
                "start": "2026-12-04T10:00:00+09:00", "duration_s": 9.5, "time_valid": True}
        st, raw = self.call("POST", "/ingest/personal/start", json.dumps(meta).encode())
        self.assertEqual(st, 200)
        uid = json.loads(raw)["upload_id"]
        parts = [(0, data[:100_000]), (100_000, data[100_000:200_000]), (100_000, data[100_000:200_000]),
                 (200_000, data[200_000:])]  # 두 번째 조각을 한 번 더 보낸다
        for off, part in parts:
            st, raw = self.call("PUT", f"/ingest/personal/{uid}?offset={off}", part)
            self.assertEqual(st, 200, raw)
        self.assertEqual(json.loads(raw), {"received": len(data)})
        st, raw = self.call("POST", f"/ingest/personal/{uid}/finish", json.dumps({"sha256": sha}).encode())
        self.assertEqual((st, json.loads(raw)), (200, {"ok": True}))
        wav = self.tmp / "root" / "personal" / (RID + ".wav")
        self.assertEqual(hashlib.sha256(wav.read_bytes()).hexdigest(), sha)

    def test_413_over_10mb(self):
        # 서버는 본문을 읽기 전에 413 으로 답하고 연결을 닫으므로 헤더만 보낸다
        c = self.conn()
        c.putrequest("PUT", f"/ingest/personal/{'0' * 32}?offset=0")
        c.putheader("Content-Length", str(10 * 1024 * 1024))
        c.putheader("Authorization", "Bearer " + self.tok)
        c.endheaders()
        r = c.getresponse()
        self.assertEqual((r.status, json.loads(r.read())), (413, {"error": "too_large"}))
        c.close()

    def test_unknown_path_404_json(self):
        for method, path in (("POST", "/nope"), ("PUT", "/ingest"), ("POST", "/ingest/personal/a/b/c")):
            st, raw = self.call(method, path, b"{}")
            self.assertEqual((st, json.loads(raw)), (404, {"error": "not_found"}))

    def test_bad_content_length_400(self):
        for value in ("abc", "-5"):
            c = self.conn()
            c.putrequest("POST", "/ingest/personal/start")
            c.putheader("Content-Length", value)
            c.putheader("Authorization", "Bearer " + self.tok)
            c.endheaders()
            r = c.getresponse()
            self.assertEqual((r.status, json.loads(r.read())), (400, {"error": "bad_content_length"}))
            c.close()

    def test_auth_error_is_flat_json_without_escapes(self):
        st, raw = self.call("POST", "/ingest/personal/start", b"{}", token="wrong")
        self.assertEqual((st, json.loads(raw)), (401, {"error": "unauthorized"}))
        self.assertNotIn(b"\\u", raw)


def _client_ctx():
    ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_CLIENT)
    ctx.check_hostname = False
    ctx.verify_mode = ssl.CERT_NONE  # 인증서 검증 대신 지문을 직접 비교한다
    return ctx


@unittest.skipUnless(HAVE_CRYPTO, "cryptography 미설치")
class CertTests(unittest.TestCase):
    def test_cert_is_persistent_and_fingerprint_stable(self):
        with tempfile.TemporaryDirectory() as d:
            c1, k1 = tls.ensure_cert(Path(d), ["127.0.0.1", "pc.local"])
            fp1 = tls.fingerprint(c1)
            c2, k2 = tls.ensure_cert(Path(d), ["127.0.0.1", "pc.local"])
            self.assertEqual((c1, k1), (c2, k2))
            self.assertEqual(fp1, tls.fingerprint(c2))
            self.assertRegex(fp1, r"^[0-9a-f]{64}$")


@unittest.skipUnless(HAVE_CRYPTO, "cryptography 미설치")
class HttpsTests(ServerCase):
    def setUp(self):
        self.certdir = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, self.certdir, True)
        cert, key = tls.ensure_cert(Path(self.certdir), ["127.0.0.1"])
        self.fp = tls.fingerprint(cert)
        self.ctx = tls.ssl_context(cert, key)
        super().setUp()

    def pinned_conn(self, expected):
        c = http.client.HTTPSConnection("127.0.0.1", self.port, timeout=10, context=_client_ctx())
        c.connect()
        got = hashlib.sha256(c.sock.getpeercert(binary_form=True)).hexdigest()
        if got != expected:
            c.close()
            raise ssl.SSLError("지문 불일치")
        return c

    def test_https_upload_with_pinned_fingerprint(self):
        data = os.urandom(50_000)
        sha = hashlib.sha256(data).hexdigest()
        meta = {"recording_id": RID, "sha256": sha, "total_bytes": len(data)}
        st, raw = self.call("POST", "/ingest/personal/start", json.dumps(meta).encode(), conn=self.pinned_conn(self.fp))
        self.assertEqual(st, 200)
        uid = json.loads(raw)["upload_id"]
        st, _ = self.call("PUT", f"/ingest/personal/{uid}?offset=0", data, conn=self.pinned_conn(self.fp))
        self.assertEqual(st, 200)
        st, raw = self.call("POST", f"/ingest/personal/{uid}/finish", json.dumps({"sha256": sha}).encode(),
                            conn=self.pinned_conn(self.fp))
        self.assertEqual((st, json.loads(raw)), (200, {"ok": True}))
        with self.assertRaises(ssl.SSLError):
            self.pinned_conn("0" * 64)


if __name__ == "__main__":
    unittest.main()
