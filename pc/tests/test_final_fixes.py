"""최종 리뷰에서 나온 수정 항목(I1~I10, M1~M10, C1 등)별 테스트."""
import hashlib
import http.client
import json
import os
import shutil
import socket
import subprocess
import sys
import tempfile
import threading
import unittest
from pathlib import Path
from unittest import mock

from eardrop_pc import ingest_http, pipeline, tls
from eardrop_pc import tokens as tokens_mod
from eardrop_pc.diar.none import NoDiarizer
from eardrop_pc.worker import Worker
from tests.test_pipeline import SEGS, Base, FakeStt
from tests.test_ui import UiBase


class I1AutoProcessRescanTest(Base):
    def gated_factory(self, gate, started):
        class Stt(FakeStt):
            def transcribe(s, wav, on_progress, cancel):
                started.set()
                gate.wait(10)
                return list(SEGS)
        return lambda s: (Stt(), NoDiarizer())

    def test_recording_arriving_while_busy_is_processed(self):
        gate, started = threading.Event(), threading.Event()
        w = Worker(self.lib, lambda: self.s, self.gated_factory(gate, started))
        self.add("r1", start="2026-12-04T09:00:00+09:00")
        w.start_all(include_failed=False)
        self.assertTrue(started.wait(10))
        # 처리 중에 둘째 녹음이 도착하고, 이전에 실패한 녹음도 하나 있다
        self.add("r2", start="2026-12-04T10:00:00+09:00")
        self.add("r3", start="2026-12-04T08:00:00+09:00")
        self.lib.set_status("r3", "failed", "취소됨")
        w.start_all(include_failed=False)  # 자동 처리 경로: 바쁘면 '다시 확인'만 예약
        gate.set()
        w.join(20)
        self.assertEqual(self.lib.get("r1").status, "done")
        self.assertEqual(self.lib.get("r2").status, "done")
        self.assertEqual(self.lib.get("r3").status, "failed")  # 자동 경로는 실패 건을 다시 넣지 않는다
        self.assertFalse(w.status()["running"])

    def test_manual_start_all_still_includes_failed(self):
        w = Worker(self.lib, lambda: self.s, lambda s: (FakeStt(), NoDiarizer()))
        self.add("r1")
        self.lib.set_status("r1", "failed", "x")
        w.start_all()
        w.join(20)
        self.assertEqual(self.lib.get("r1").status, "done")


class I2TokenFileTest(unittest.TestCase):
    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, self.tmp, True)
        self.path = self.tmp / "tokens.json"
        self.store = tokens_mod.TokenStore(self.path)
        self.tok = self.store.create("personal", "a")

    def test_missing_file_is_empty(self):
        self.assertEqual(tokens_mod.TokenStore(self.tmp / "none.json").list(), [])

    def test_corrupt_file_is_never_overwritten(self):
        self.path.write_text('[{"label": "a", "sha', encoding="utf-8")  # 잘린 파일
        before = self.path.read_bytes()
        with self.assertRaises(tokens_mod.TokenFileError) as cm:
            self.store.create("personal", "b")
        self.assertIn("토큰 파일", str(cm.exception))
        with self.assertRaises(tokens_mod.TokenFileError):
            self.store.revoke("a")
        with self.assertRaises(tokens_mod.TokenFileError):
            self.store.list()
        self.assertEqual(self.path.read_bytes(), before)
        self.assertIsNone(self.store.verify(self.tok))  # 읽지 못하면 거부

    def test_unreadable_file_raises_not_empty(self):
        self.path.unlink()
        self.path.mkdir()  # 읽기 시 IsADirectoryError/PermissionError (FileNotFoundError 아님)
        with self.assertRaises(tokens_mod.TokenFileError):
            self.store.create("personal", "b")
        self.assertTrue(self.path.is_dir())

    def test_wrong_shape_raises(self):
        self.path.write_text('{"label": "a"}', encoding="utf-8")
        with self.assertRaises(tokens_mod.TokenFileError):
            self.store.create("personal", "b")


class I2TokenFileUiTest(UiBase):
    def test_corrupt_tokens_shown_in_korean_and_not_wiped(self):
        self.tokens.create("personal", "a")
        path = self.tmp / "tokens.json"
        path.write_text("{broken", encoding="utf-8")
        st, _, body = self.get("/devices")
        self.assertEqual(st, 200)
        self.assertIn("토큰 파일", body)
        st, _, body = self.post_form("/tokens", {"label": "b", "mode": "personal", "host": "192.168.0.10"})
        self.assertEqual(st, 503)
        self.assertIn("토큰 파일", body)
        st, _, body = self.post_form("/tokens/revoke", {"label": "a"})
        self.assertEqual(st, 503)
        self.assertEqual(path.read_text(encoding="utf-8"), "{broken")


HAVE_OPENSSL = shutil.which("openssl") is not None


def openssl_gen(hosts):
    """cryptography 없이 openssl CLI 로 자체 서명 인증서(EC P-256)를 만든다(테스트용 생성기)."""
    with tempfile.TemporaryDirectory() as d:
        k, c = os.path.join(d, "k.pem"), os.path.join(d, "c.pem")
        san = ",".join(("IP:" if h.replace(".", "").isdigit() else "DNS:") + h for h in hosts) or "DNS:localhost"
        subprocess.run(["openssl", "req", "-x509", "-newkey", "ec", "-pkeyopt", "ec_paramgen_curve:P-256",
                        "-nodes", "-keyout", k, "-out", c, "-days", "30", "-subj", "/CN=eardrop-pc",
                        "-addext", "subjectAltName=" + san], check=True, capture_output=True)
        return Path(c).read_bytes(), Path(k).read_bytes()


class I3EnsureCertTest(unittest.TestCase):
    def setUp(self):
        self.dir = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, self.dir, True)
        self.calls = []

    def fake_gen(self, hosts):
        self.calls.append(list(hosts))
        return b"CERT-PEM", b"KEY-PEM"

    def test_existing_pair_used_without_cryptography(self):
        (self.dir / tls.CERT_NAME).write_bytes(b"c")
        (self.dir / tls.KEY_NAME).write_bytes(b"k")
        with mock.patch.dict(sys.modules, {"cryptography": None}):
            c, k = tls.ensure_cert(self.dir, ["127.0.0.1"])
        self.assertEqual((c, k), (self.dir / tls.CERT_NAME, self.dir / tls.KEY_NAME))
        self.assertEqual(c.read_bytes(), b"c")

    def test_only_one_file_refuses_instead_of_regenerating(self):
        for present in (tls.CERT_NAME, tls.KEY_NAME):
            with self.subTest(present=present):
                for n in (tls.CERT_NAME, tls.KEY_NAME):
                    (self.dir / n).unlink(missing_ok=True)
                (self.dir / present).write_bytes(b"old")
                with self.assertRaises(tls.CertError) as cm:
                    tls.ensure_cert(self.dir, ["127.0.0.1"], generate=self.fake_gen)
                self.assertIn("지문", str(cm.exception))
                self.assertEqual(self.calls, [])
                self.assertEqual((self.dir / present).read_bytes(), b"old")

    def test_regenerate_flag_replaces_files(self):
        (self.dir / tls.CERT_NAME).write_bytes(b"old")
        c, k = tls.ensure_cert(self.dir, ["127.0.0.1"], regenerate=True, generate=self.fake_gen)
        self.assertEqual((c.read_bytes(), k.read_bytes()), (b"CERT-PEM", b"KEY-PEM"))

    def test_new_cert_written_atomically(self):
        c, k = tls.ensure_cert(self.dir / "tls", ["127.0.0.1", "localhost"], generate=self.fake_gen)
        self.assertEqual(self.calls, [["127.0.0.1", "localhost"]])
        self.assertEqual((c.read_bytes(), k.read_bytes()), (b"CERT-PEM", b"KEY-PEM"))
        self.assertEqual(sorted(p.name for p in (self.dir / "tls").iterdir()), [tls.CERT_NAME, tls.KEY_NAME])
        if os.name == "posix":
            self.assertEqual(k.stat().st_mode & 0o777, 0o600)

    def test_failed_write_leaves_no_half_pair(self):
        real = os.replace
        n = {"i": 0}

        def flaky(a, b):
            n["i"] += 1
            if n["i"] == 2:
                raise OSError("disk full")
            return real(a, b)

        with mock.patch.object(tls.os, "replace", flaky):
            with self.assertRaises(OSError):
                tls.ensure_cert(self.dir, ["127.0.0.1"], generate=self.fake_gen)
        names = sorted(p.name for p in self.dir.iterdir())
        self.assertNotIn(".tmp", "".join(names))
        self.assertIn(len(names), (0, 2))  # 한쪽만 남아 다음 실행 때 조용히 새로 만드는 일이 없다

    @unittest.skipUnless(HAVE_OPENSSL, "openssl CLI 없음")
    def test_openssl_cert_serves_tls_context(self):
        c, k = tls.ensure_cert(self.dir, ["127.0.0.1"], generate=openssl_gen)
        self.assertRegex(tls.fingerprint(c), r"^[0-9a-f]{64}$")
        tls.ssl_context(c, k)


class AppEnv(unittest.TestCase):
    """EARDROP_DATA 를 임시 폴더로 바꾸고 포트 0 으로 App 을 만든다."""

    def setUp(self):
        from eardrop_pc import settings
        from eardrop_pc.settings import Settings
        self.tmp = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, self.tmp, True)
        patcher = mock.patch.dict(os.environ, {"EARDROP_DATA": str(self.tmp)})
        patcher.start()
        self.addCleanup(patcher.stop)
        settings.save(Settings(ingest_port=0, ui_port=0), self.tmp / "settings.json")

    def make_app(self, **kw):
        from eardrop_pc import app as app_mod
        a = app_mod.App(ui_port=0, **kw)
        a.start()  # stop()의 shutdown()은 serve_forever 가 돌고 있어야 끝난다
        self.addCleanup(a.stop)
        return a


class I3AppCertTest(AppEnv):
    def test_half_pair_is_reported_in_korean_and_left_alone(self):
        (self.tmp / "tls").mkdir()
        (self.tmp / "tls" / tls.CERT_NAME).write_bytes(b"old")
        a = self.make_app()
        self.assertIn("지문", a.cert_error)
        self.assertIsNone(a.ingest_srv)
        self.assertEqual(sorted(p.name for p in (self.tmp / "tls").iterdir()), [tls.CERT_NAME])

    @unittest.skipUnless(HAVE_OPENSSL, "openssl CLI 없음")
    def test_existing_cert_served_without_cryptography(self):
        tls.ensure_cert(self.tmp / "tls", ["127.0.0.1"], generate=openssl_gen)
        with mock.patch.dict(sys.modules, {"cryptography": None}):
            a = self.make_app()
        self.assertEqual(a.cert_error, "")
        self.assertIsNotNone(a.ingest_srv)
        self.assertRegex(a.fingerprint, r"^[0-9a-f]{64}$")


class I4SingleInstanceTest(AppEnv):
    def test_second_instance_refuses_and_does_not_recover(self):
        from eardrop_pc import app as app_mod
        from eardrop_pc.store import Library
        first = self.make_app()
        lib = Library(self.tmp / "library.db")
        lib.add({"recording_id": "busy", "mode": "personal", "start": "x"}, "a.wav")
        lib.set_status("busy", "processing")  # 첫 인스턴스가 처리 중
        with self.assertRaises(app_mod.AlreadyRunning) as cm:
            app_mod.App(ui_port=0)
        self.assertIn("eardrop-pc가 이미 실행 중입니다", str(cm.exception))
        self.assertEqual(lib.get("busy").status, "processing")
        self.assertIsNotNone(first.ui_srv)

    def test_lock_released_after_stop(self):
        from eardrop_pc import app as app_mod
        a = app_mod.App(ui_port=0)
        a.start()
        a.stop()
        self.make_app()  # 다시 실행할 수 있다

    def test_main_prints_korean_message_when_already_running(self):
        import contextlib
        import io
        from eardrop_pc import app as app_mod
        self.make_app()
        buf = io.StringIO()
        with contextlib.redirect_stdout(buf), \
                mock.patch.object(app_mod.time, "sleep", side_effect=KeyboardInterrupt):  # 잠금이 없으면 곧 끝낸다
            rc = app_mod.main(["--no-browser", "--ui-port", "0"])
        self.assertEqual(rc, 1)
        self.assertIn("eardrop-pc가 이미 실행 중입니다", buf.getvalue())

    @unittest.skipUnless(HAVE_OPENSSL, "openssl CLI 없음")
    def test_ingest_port_in_use_message(self):
        from eardrop_pc import settings
        from eardrop_pc.settings import Settings
        tls.ensure_cert(self.tmp / "tls", ["127.0.0.1"], generate=openssl_gen)
        busy = socket.socket()
        self.addCleanup(busy.close)
        busy.bind(("0.0.0.0", 0))
        busy.listen(1)
        settings.save(Settings(ingest_port=busy.getsockname()[1], ui_port=0), self.tmp / "settings.json")
        a = self.make_app()
        self.assertIsNone(a.ingest_srv)
        self.assertIn("이미 실행 중", a.ingest_error)

    def test_ingest_server_reuse_address_off_on_windows(self):
        for plat, want in (("win32", False), ("linux", True)):
            with self.subTest(plat=plat), mock.patch.object(ingest_http.sys, "platform", plat):
                srv = ingest_http.make_server("127.0.0.1", 0, None, None)
                srv.server_close()
                self.assertIs(srv.allow_reuse_address, want)


class I5IngestHardeningTest(unittest.TestCase):
    TIMEOUT = None

    def setUp(self):
        from eardrop_pc.ingest import Ingest
        from eardrop_pc.store import Library
        self.tmp = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, self.tmp, True)
        self.tokens = tokens_mod.TokenStore(self.tmp / "tokens.json")
        self.tok = self.tokens.create("personal", "p")
        self.lib = Library(self.tmp / "lib.db")
        self.ing = Ingest(self.tmp / "root", self.tokens, self.lib)

    def serve(self, **kw):
        srv = ingest_http.make_server("127.0.0.1", 0, self.ing, None, **kw)
        t = threading.Thread(target=srv.serve_forever, daemon=True)
        t.start()
        self.addCleanup(srv.server_close)
        self.addCleanup(srv.shutdown)
        return srv.server_address[1]

    def headers_only(self, port, method, path, length, token):
        """본문은 보내지 않고 헤더만 보낸다. 서버가 본문을 기다리면 클라이언트 시간 제한(5초)에 걸린다."""
        c = http.client.HTTPConnection("127.0.0.1", port, timeout=5)
        self.addCleanup(c.close)
        c.putrequest(method, path)
        c.putheader("Content-Length", str(length))
        if token:
            c.putheader("Authorization", "Bearer " + token)
        c.endheaders()
        r = c.getresponse()
        return r.status, json.loads(r.read())

    def test_default_handler_timeout_is_30s(self):
        self.assertEqual(ingest_http.REQUEST_TIMEOUT, 30)

    def test_unauthenticated_large_body_rejected_without_reading(self):
        port = self.serve()
        for method, path in (("PUT", "/ingest/personal/" + "0" * 32 + "?offset=0"),
                             ("POST", "/ingest/personal/start")):
            with self.subTest(method=method):
                self.assertEqual(self.headers_only(port, method, path, 50_000_000, "wrong"),
                                 (401, {"error": "unauthorized"}))

    def test_oversize_rejected_before_reading(self):
        port = self.serve()
        self.assertEqual(self.headers_only(port, "PUT", "/ingest/personal/" + "0" * 32 + "?offset=0",
                                           20_000_000, self.tok), (413, {"error": "too_large"}))
        self.assertEqual(self.headers_only(port, "POST", "/ingest/personal/start", 5_000_000, self.tok),
                         (413, {"error": "too_large"}))

    def test_slow_client_times_out(self):
        port = self.serve(timeout=0.5)
        s = socket.create_connection(("127.0.0.1", port), timeout=5)
        self.addCleanup(s.close)
        s.sendall(b"POST /ingest/personal/start HTTP/1.1\r\nHost: x\r\n")  # 헤더를 끝내지 않는다
        self.assertEqual(s.recv(100), b"")  # 서버가 0.5초 뒤 연결을 끊는다

    def test_finish_hashes_outside_global_lock(self):
        from eardrop_pc import ingest as ingest_mod
        data = os.urandom(3 << 20)
        sha = hashlib.sha256(data).hexdigest()
        _, r = self.ing.start("personal", self.tok, {"recording_id": "r" * 32, "sha256": sha,
                                                     "total_bytes": len(data)})
        uid = r["upload_id"]
        self.assertEqual(self.ing.put("personal", self.tok, uid, 0, data)[0], 200)
        held = []
        real = hashlib.sha256

        class Spy:
            def __init__(s, data=b""):  # hashlib 모듈 전체가 바뀌므로 토큰 해시(인자 있음)도 여기로 온다
                s.h = real(data)

            def update(s, b):
                held.append(self.ing._lock.locked())
                s.h.update(b)

            def hexdigest(s):
                return s.h.hexdigest()

        with mock.patch.object(ingest_mod.hashlib, "sha256", Spy):
            self.assertEqual(self.ing.finish("personal", self.tok, uid, sha), (200, {"ok": True}))
        self.assertTrue(held)
        self.assertFalse(any(held))
        self.assertEqual(self.lib.get("r" * 32).status, "received")


class I6UiErrorsTest(UiBase):
    def quiet(self):
        import contextlib
        import io
        return contextlib.redirect_stderr(io.StringIO())  # 콘솔 traceback 은 테스트 출력에서 숨긴다

    def test_unexpected_exception_gives_korean_500_without_trace(self):
        folder = self.make_done_rec("r1")
        (folder / "transcript.json").write_text('{"title": "x"}', encoding="utf-8")  # 키가 빠진 파일
        with self.quiet():
            st, _, body = self.get("/rec/r1/minutes")
        self.assertEqual(st, 500)
        self.assertIn("예상하지 못한 오류", body)
        self.assertNotIn("Traceback", body)
        self.assertNotIn("KeyError", body)
        with self.quiet():
            st, _, body = self.post_json("/rec/r1/edits", {"names": {}, "moves": {}})
        self.assertEqual(st, 500)
        self.assertEqual(json.loads(body)["ok"], False)

    def test_save_edits_restores_previous_edits_when_rerender_fails(self):
        folder = self.make_done_rec("r1")
        self.assertEqual(self.post_json("/rec/r1/edits", {"names": {"1": "김철수"}, "moves": {}})[0], 200)
        before = {n: (folder / n).read_bytes() for n in ("speakers.json", "edits.json", "minutes.md")}
        with mock.patch.object(pipeline, "rerender", side_effect=OSError(28, "No space left on device")), \
                self.quiet():
            st, _, body = self.post_json("/rec/r1/edits", {"names": {"1": "이영희"}, "moves": {"0": 2}})
        self.assertEqual(st, 500)
        self.assertIn("저장하지 못했습니다", json.loads(body)["error"])
        self.assertEqual({n: (folder / n).read_bytes() for n in before}, before)

    def test_devices_page_shows_alerts(self):
        from eardrop_pc.ui import pages
        html = pages.devices([], ["192.168.0.10"], "", 8443, "c", alerts=["기기 수신 포트 8443를 열지 못했습니다"])
        self.assertIn("기기 수신 포트 8443를 열지 못했습니다", html)


class I6AppAlertTest(AppEnv):
    def test_cert_error_shown_on_devices_page(self):
        (self.tmp / "tls").mkdir()
        (self.tmp / "tls" / tls.KEY_NAME).write_bytes(b"old")
        a = self.make_app()
        c = http.client.HTTPConnection("127.0.0.1", a.ui_srv.server_address[1], timeout=10)
        c.request("GET", "/devices")
        body = c.getresponse().read().decode("utf-8")
        c.close()
        self.assertIn("기기 수신을 끕니다", body)


class I7FinalizeTest(Base):
    def setUp(self):
        super().setUp()
        p = mock.patch.object(pipeline.time, "sleep")  # 재시도 간격을 기다리지 않는다
        self.sleep = p.start()
        self.addCleanup(p.stop)

    def test_tmp_dir_named_and_created_with_inherited_permissions(self):
        seen = []
        real = os.rename

        def spy(a, b):
            seen.append(Path(a))
            return real(a, b)

        with mock.patch.object(pipeline.os, "rename", spy):
            d = self.run_p(self.add("r1"))
        self.assertRegex(seen[0].name, r"^\.eardrop-tmp-r1-[0-9a-f]{8}$")
        self.assertTrue(seen[0].name.startswith(pipeline.TMP_PREFIX))
        if os.name == "posix":
            ref = self.out / "ref"
            os.mkdir(ref)  # 같은 부모에서 보통 방법으로 만든 폴더와 권한이 같아야 한다(mkdtemp 의 0700 이 아님)
            self.assertEqual(d.stat().st_mode & 0o777, ref.stat().st_mode & 0o777)

    def test_rename_retried_on_permission_error(self):
        real = os.rename
        n = {"i": 0}

        def flaky(a, b):
            n["i"] += 1
            if n["i"] <= 2:
                raise PermissionError(13, "The process cannot access the file")
            return real(a, b)

        with mock.patch.object(pipeline.os, "rename", flaky):
            d = self.run_p(self.add("r1"))
        self.assertEqual(d, self.out / "2026-12-04_1000_회의")
        self.assertEqual(self.lib.get("r1").status, "done")
        self.assertEqual(self.sleep.call_count, 2)

    def test_rename_never_succeeds_keeps_finished_tmp_folder(self):
        with mock.patch.object(pipeline.os, "rename", side_effect=PermissionError(13, "denied")):
            d = self.run_p(self.add("r1"))
        self.assertTrue(d.name.startswith(pipeline.TMP_PREFIX))
        for n in ("minutes.md", "minutes.html", "transcript.json", "audio.wav"):
            self.assertTrue((d / n).is_file(), n)
        r = self.lib.get("r1")
        self.assertEqual((r.status, r.out_dir), ("done", str(d)))
        self.assertIn(str(d), r.error)
        self.assertIn("임시 폴더", r.error)
        pipeline.sweep_stale_tmp(self.out)  # 다음 실행의 정리에서도 지워지지 않는다
        self.assertTrue(d.is_dir())


class M2MarkersTest(Base):
    def test_invalid_markers_dropped_with_warning_before_stt(self):
        rec = self.add("r1", markers=[1.0, "x", None, True, 2, float("nan"), {"t": 1}])
        d = self.run_p(rec)
        data = json.loads((d / "transcript.json").read_text(encoding="utf-8"))
        self.assertEqual(data["markers"], [1.0, 2])
        self.assertTrue(any("표시" in w and "5개" in w for w in data["warnings"]), data["warnings"])

    def test_non_list_markers(self):
        d = self.run_p(self.add("r1", markers="3.0"))
        data = json.loads((d / "transcript.json").read_text(encoding="utf-8"))
        self.assertEqual(data["markers"], [])
        self.assertTrue(data["warnings"])


class M1ModeFromPathTest(unittest.TestCase):
    def test_mode_comes_from_upload_path_not_meta(self):
        from eardrop_pc.ingest import Ingest
        from eardrop_pc.store import Library
        tmp = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, tmp, True)
        toks = tokens_mod.TokenStore(tmp / "t.json")
        tok = toks.create("personal", "p")
        lib = Library(tmp / "lib.db")
        ing = Ingest(tmp / "root", toks, lib)
        data = b"x" * 100
        sha = hashlib.sha256(data).hexdigest()
        for rid, extra in (("a" * 32, {}), ("b" * 32, {"mode": "meeting"})):  # 없음 / 경로와 다름
            meta = {"recording_id": rid, "sha256": sha, "total_bytes": len(data), **extra}
            uid = ing.start("personal", tok, meta)[1]["upload_id"]
            ing.put("personal", tok, uid, 0, data)
            self.assertEqual(ing.finish("personal", tok, uid, sha), (200, {"ok": True}))
            self.assertEqual(lib.get(rid).mode, "personal")


class M10LlmResponseCapTest(Base):
    def test_oversized_llm_response_rejected(self):
        from eardrop_pc import llm
        from eardrop_pc.merge import Utterance
        url = self.llm_server(json.dumps({"title": "t", "summary": "s" * 5000, "decisions": [], "todos": []}))
        with mock.patch.object(llm, "MAX_RESPONSE_BYTES", 1000):
            with self.assertRaises(llm.LlmError) as cm:
                llm.summarize(url, "", "m", [Utterance(0, 1, 1, "x")])
        self.assertIn("너무 큽니다", str(cm.exception))
        self.assertEqual(llm.MAX_RESPONSE_BYTES, 2 * 1024 * 1024)


class I9CatalogTest(unittest.TestCase):
    def test_turbo_uses_current_repo_and_legacy_cache_still_counts(self):
        from eardrop_pc.stt import catalog
        self.assertEqual(catalog._repo("large-v3-turbo"), "dropbox-dash/faster-whisper-large-v3-turbo")
        with tempfile.TemporaryDirectory() as d:
            snap = Path(d) / "models--mobiuslabsgmbh--faster-whisper-large-v3-turbo" / "snapshots" / "abc"
            snap.mkdir(parents=True)
            for n in ("model.bin", "config.json", "tokenizer.json", "vocabulary.json"):
                (snap / n).write_bytes(b"x")
            self.assertEqual(catalog.snapshot_dir("large-v3-turbo", d), snap)  # 이미 받은 1.6GB 를 다시 받지 않는다
        self.assertNotIn("저장소 이름은 추정", next(m.note for m in catalog.MODELS if m.id == "large-v3-turbo"))


class I10TransferGuideTest(UiBase):
    def test_issued_page_explains_how_to_get_values_to_device(self):
        st, _, body = self.post_form("/tokens", {"mode": "personal", "label": "폰", "host": "192.168.0.10"})
        self.assertEqual(st, 200)
        for phrase in ("휴대폰으로 보내", "EARDROP-", "192.168.4.1", "BOOT+PWR"):
            self.assertIn(phrase, body)
        self.assertIn("휴대폰", self.get("/devices")[2])  # 발급 전에도 흐름을 알려 준다


def load_send_wav():
    import importlib.util
    path = Path(__file__).resolve().parents[2] / "tools" / "send_wav.py"
    spec = importlib.util.spec_from_file_location("send_wav_under_test", path)
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


class C1SendWavPinTest(unittest.TestCase):
    def test_pin_compare_helper(self):
        sw = load_send_wav()
        der = b"fake-der-certificate"
        fp = hashlib.sha256(der).hexdigest()
        self.assertTrue(sw.pin_matches(der, fp))
        self.assertTrue(sw.pin_matches(der, fp.upper()))
        self.assertTrue(sw.pin_matches(der, ":".join(fp[i:i + 2] for i in range(0, 64, 2))))
        self.assertFalse(sw.pin_matches(der, "0" * 64))
        self.assertFalse(sw.pin_matches(None, fp))

    def test_pin_requires_https_and_valid_hex(self):
        import contextlib
        import io
        sw = load_send_wav()
        for argv in (["a.wav", "--url", "http://127.0.0.1:1", "--token", "t", "--pin", "0" * 64],
                     ["a.wav", "--url", "https://127.0.0.1:1", "--token", "t", "--pin", "xyz"]):
            with self.subTest(argv=argv), self.assertRaises(SystemExit) as cm, \
                    contextlib.redirect_stderr(io.StringIO()):
                sw.main(argv)
            self.assertNotEqual(cm.exception.code, 0)

    @unittest.skipUnless(HAVE_OPENSSL, "openssl CLI 없음")
    def test_pinned_upload_to_self_signed_receiver(self):
        import contextlib
        import io
        from eardrop_pc.ingest import Ingest
        from eardrop_pc.store import Library
        from tests.test_pipeline import make_wav
        sw = load_send_wav()
        tmp = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, tmp, True)
        cert, key = tls.ensure_cert(tmp / "tls", ["127.0.0.1"], generate=openssl_gen)
        fp = tls.fingerprint(cert)
        toks = tokens_mod.TokenStore(tmp / "t.json")
        tok = toks.create("personal", "p")
        lib = Library(tmp / "lib.db")
        srv = ingest_http.make_server("127.0.0.1", 0, Ingest(tmp / "root", toks, lib), tls.ssl_context(cert, key))
        threading.Thread(target=srv.serve_forever, daemon=True).start()
        self.addCleanup(srv.server_close)
        self.addCleanup(srv.shutdown)
        wav = tmp / "a.wav"
        make_wav(wav)
        url = f"https://127.0.0.1:{srv.server_address[1]}"
        out = io.StringIO()
        with self.assertRaises(SystemExit) as cm, contextlib.redirect_stdout(out):
            sw.main([str(wav), "--url", url, "--token", tok, "--pin", fp])
        self.assertEqual(cm.exception.code, 0, out.getvalue())
        self.assertEqual(len(lib.list()), 1)
        with self.assertRaises(SystemExit) as cm, contextlib.redirect_stdout(io.StringIO()):
            sw.main([str(wav), "--url", url, "--token", tok, "--pin", "0" * 64])
        self.assertIn("지문", str(cm.exception.code))
        self.assertEqual(len(lib.list()), 1)


if __name__ == "__main__":
    unittest.main()
