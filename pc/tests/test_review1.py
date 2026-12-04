"""출시 전 수정 검토 1차: 해시 불일치 뒤 다시 받기, 같은 recording_id 의 두 용도, 503 경고,
send_wav 오류 처리, 이전 버전(무작위 upload_id)에서 넘어오는 경로."""
import contextlib
import hashlib
import io
import json
import os
import shutil
import tempfile
import time
import unittest
import uuid
from pathlib import Path
from unittest import mock

from eardrop_pc.ingest import Ingest
from eardrop_pc.store import Library
from eardrop_pc.tokens import TokenStore
from tests.test_pipeline import make_wav
from tests.test_prerelease import load_send_wav


class IngestBase(unittest.TestCase):
    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, self.tmp, True)
        self.root = self.tmp / "root"
        self.tokens = TokenStore(self.tmp / "t.json")
        self.tp = self.tokens.create("personal", "p")
        self.tm = self.tokens.create("meeting", "m")
        self.lib = Library(self.tmp / "lib.db")
        self.now = time.time()  # 파일 수정 시각(실제 시각)과 같은 기준
        self.ing = self.new_ing()
        self.data = os.urandom(5000)
        self.sha = hashlib.sha256(self.data).hexdigest()

    def new_ing(self):
        return Ingest(self.root, self.tokens, self.lib, clock=lambda: self.now)

    def tok(self, mode):
        return self.tp if mode == "personal" else self.tm

    def start(self, mode="personal", rid="r1", ing=None):
        return (ing or self.ing).start(mode, self.tok(mode), {"recording_id": rid, "sha256": self.sha,
                                                              "total_bytes": len(self.data), "mode": mode})

    def upload(self, mode="personal", rid="r1", body=None):
        _, b = self.start(mode, rid)
        self.ing.put(mode, self.tok(mode), b["upload_id"], 0, self.data if body is None else body)
        return b["upload_id"], self.ing.finish(mode, self.tok(mode), b["upload_id"], self.sha)


class I2HashMismatchRestartTest(IngestBase):
    def test_wrong_bytes_then_restart_from_zero(self):
        uid, res = self.upload(body=b"x" * len(self.data))
        self.assertEqual(res, (422, {"error": "sha256_mismatch"}))
        s, b = self.start()  # 예전: offset=total → finish 422 를 끝없이 반복
        self.assertEqual((s, b["offset"], b["done"]), (200, 0, False))
        self.ing.put("personal", self.tp, b["upload_id"], 0, self.data)
        self.assertEqual(self.ing.finish("personal", self.tp, b["upload_id"], self.sha), (200, {"ok": True}))
        self.assertEqual(len(self.lib.list()), 1)

    def test_finish_with_wrong_declared_sha_also_restarts(self):
        _, b = self.start()
        self.ing.put("personal", self.tp, b["upload_id"], 0, self.data)
        self.assertEqual(self.ing.finish("personal", self.tp, b["upload_id"], "0" * 64)[0], 422)
        self.assertEqual(self.start()[1]["offset"], 0)


class M2SameRidTwoModesTest(IngestBase):
    def test_same_rid_as_personal_and_meeting_both_listed(self):
        self.assertEqual(self.upload("personal")[1][0], 200)
        self.assertEqual(self.upload("meeting")[1][0], 200)
        recs = self.lib.list()
        self.assertEqual(sorted(r.mode for r in recs), ["meeting", "personal"])
        self.assertEqual(len({r.rid for r in recs}), 2)
        self.assertEqual(sorted(Path(r.wav_path).parent.name for r in recs), ["meeting", "personal"])
        # 다시 보내도(멱등) 늘지 않는다
        self.assertEqual(self.upload("meeting")[1][0], 200)
        self.assertEqual(len(self.lib.list()), 2)

    def test_library_add_same_mode_is_idempotent_other_mode_gets_own_entry(self):
        lib = Library(self.tmp / "l2.db")
        k1 = lib.add({"recording_id": "r", "mode": "personal"}, "/p/r.wav")
        lib.set_status(k1, "done")
        self.assertEqual(lib.add({"recording_id": "r", "mode": "personal"}, "/p/r.wav"), "r")
        self.assertEqual(lib.get("r").status, "done")
        k2 = lib.add({"recording_id": "r", "mode": "meeting"}, "/m/r.wav")
        self.assertNotEqual(k2, "r")
        self.assertRegex(k2, r"^[0-9A-Za-z_-]{1,64}$")
        self.assertEqual(lib.get(k2).mode, "meeting")
        self.assertEqual(lib.add({"recording_id": "r", "mode": "meeting"}, "/m/r.wav"), k2)
        long_rid = "a" * 64
        lib.add({"recording_id": long_rid, "mode": "personal"}, "/p/x.wav")
        k3 = lib.add({"recording_id": long_rid, "mode": "meeting"}, "/m/x.wav")
        self.assertRegex(k3, r"^[0-9A-Za-z_-]{1,64}$")
        self.assertEqual(len(lib.list()), 4)

    def test_existing_db_heals_missing_second_mode_on_repeat_start(self):
        # 예전 버전: 두 번째 용도는 디스크에만 있고 목록에 없다
        self.assertEqual(self.upload("personal")[1][0], 200)
        self.assertEqual(self.upload("meeting")[1][0], 200)
        with self.lib._lock, self.lib._conn() as c:
            c.execute("DELETE FROM recordings WHERE mode='meeting'")
        self.assertEqual(len(self.lib.list()), 1)
        s, b = self.start("meeting")
        self.assertTrue(b["done"])
        self.assertEqual(sorted(r.mode for r in self.lib.list()), ["meeting", "personal"])


class M3UnreadableTokenWarningTest(IngestBase):
    def test_503_logs_korean_warning_rate_limited(self):
        (self.tmp / "t.json").write_text('[{"x', encoding="utf-8")
        with self.assertLogs("eardrop_pc", "WARNING") as logs:
            self.assertEqual(self.ing.check("personal", self.tp)[0], 503)
            self.assertEqual(self.ing.check("personal", self.tp)[0], 503)
            self.now += 61
            self.assertEqual(self.ing.check("personal", self.tp)[0], 503)
        self.assertEqual(len(logs.records), 2)
        self.assertIn("토큰 파일", logs.output[0])


class M4SendWavErrorsTest(unittest.TestCase):
    def setUp(self):
        self.sw = load_send_wav()
        self.tmp = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, self.tmp, True)
        self.wav = self.tmp / "a.wav"
        make_wav(self.wav, secs=1)

    def run_with(self, replies):
        it = iter(replies)

        def fake(method, url, token, body=None, ctype="application/json"):
            return next(it)

        with mock.patch.object(self.sw, "call", fake), contextlib.redirect_stdout(io.StringIO()), \
                self.assertRaises(SystemExit) as cm:
            self.sw.main([str(self.wav), "--url", "http://127.0.0.1:1", "--token", "t", "--chunk-mb", "0.001"])
        return cm.exception.code

    def test_409_without_offset_is_clear_error(self):
        code = self.run_with([(200, {"upload_id": "u", "offset": 0, "done": False}),
                              (409, {"error": "id_conflict"})])
        self.assertIsInstance(code, str)
        self.assertIn("id_conflict", code)

    def test_no_progress_loop_is_capped(self):
        code = self.run_with([(200, {"upload_id": "u", "offset": 0, "done": False})]
                             + [(409, {"offset": 0})] * 50)
        self.assertIsInstance(code, str)
        self.assertIn("진전", code)


class M5UpgradePathTest(IngestBase):
    def old_state(self, uid, done, got=b""):
        part = self.root / ".partial"
        st = {"mode": "personal", "rid": "r1", "sha256": self.sha, "total": len(self.data), "done": done,
              "meta": {"recording_id": "r1", "sha256": self.sha, "total_bytes": len(self.data)}}
        (part / (uid + ".json")).write_text(json.dumps(st), encoding="utf-8")
        if not done:
            (part / (uid + ".part")).write_bytes(got)

    def test_old_random_uid_in_flight_upload_resumes(self):
        uid = uuid.uuid4().hex
        self.old_state(uid, False, self.data[:1000])
        ing = self.new_ing()  # 새 버전으로 재시작(최근 것이라 지우지 않음)
        s, b = self.start(ing=ing)
        self.assertEqual((s, b["upload_id"], b["offset"]), (200, uid, 1000))
        ing.put("personal", self.tp, uid, 1000, self.data[1000:])
        self.assertEqual(ing.finish("personal", self.tp, uid, self.sha), (200, {"ok": True}))

    def test_old_random_uid_finish_after_completion(self):
        uid = uuid.uuid4().hex
        self.old_state(uid, False, self.data)
        self.assertEqual(self.ing.finish("personal", self.tp, uid, self.sha), (200, {"ok": True}))
        self.old_state(uid, True)  # 예전 버전은 완료 상태 파일을 남겼다
        ing = self.new_ing()       # 새 버전 시작: 완료 상태 파일 정리
        self.assertEqual(ing.finish("personal", self.tp, uid, self.sha), (410, {"error": "gone"}))
        s, b = self.start(ing=ing)  # 기기: 410 → start 부터 1회
        self.assertEqual((s, b["done"], b["offset"]), (200, True, len(self.data)))
        self.assertEqual(ing.finish("personal", self.tp, b["upload_id"], self.sha), (200, {"ok": True}))
        self.assertEqual(len(self.lib.list()), 1)


class M6PermissionErrorRaceTest(IngestBase):
    def test_permission_error_while_hashing_is_answered_from_state(self):
        _, b = self.start()
        self.ing.put("personal", self.tp, b["upload_id"], 0, self.data)
        with mock.patch.object(self.ing, "_hash_file", side_effect=PermissionError(13, "locked")):
            s, body = self.ing.finish("personal", self.tp, b["upload_id"], self.sha)
        self.assertEqual((s, body), (503, {"error": "busy"}))  # 500 대신: 기기가 잠시 뒤 다시 보낸다(5xx 재시도)
        self.assertEqual(self.ing.finish("personal", self.tp, b["upload_id"], self.sha), (200, {"ok": True}))


class TokenNeverStartsWithDashTest(unittest.TestCase):
    """token_urlsafe 는 64번에 한 번 '-' 로 시작한다 → 명령줄에서 '--token -abc' 가 옵션으로 읽혀 실패했다
    (send_wav 이어올리기 시험이 가끔 실패한 원인)."""

    def test_create_retries_until_first_char_is_not_dash(self):
        tmp = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, tmp, True)
        st = TokenStore(tmp / "t.json")
        seq = iter(["-dash-first", "_ok-token"])
        with mock.patch("eardrop_pc.tokens.secrets.token_urlsafe", lambda n: next(seq)):
            tok = st.create("personal", "p")
        self.assertEqual(tok, "_ok-token")
        self.assertEqual(st.verify(tok), "personal")
        self.assertEqual(len(st.list()), 1)

    def test_send_wav_accepts_dash_token_with_equals_form(self):
        sw = load_send_wav()
        with mock.patch.object(sw, "upload") as up:
            sw.main(["a.wav", "--url", "http://127.0.0.1:1", "--token=-abc"])
        self.assertEqual(up.call_args[0][0].token, "-abc")


if __name__ == "__main__":
    unittest.main()
