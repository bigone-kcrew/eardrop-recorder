import hashlib
import json
import os
import shutil
import tempfile
import unittest
from pathlib import Path

from eardrop_pc.ingest import Ingest
from eardrop_pc.store import Library
from eardrop_pc.tokens import TokenStore

CHUNK = 256 * 1024
RID = "a" * 32


class IngestTest(unittest.TestCase):
    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, self.tmp, True)
        self.root = self.tmp / "root"
        self.tokens = TokenStore(self.tmp / "tokens.json")
        self.t1 = self.tokens.create("personal", "p")
        self.t2 = self.tokens.create("meeting", "m")
        self.lib = Library(self.tmp / "lib.db")
        self.ing = Ingest(self.root, self.tokens, self.lib)
        self.data = os.urandom(1024 * 1024)
        self.sha = hashlib.sha256(self.data).hexdigest()

    def meta(self, rid=RID, sha=None, total=None, **kw):
        m = {"recording_id": rid, "sha256": sha or self.sha,
             "total_bytes": len(self.data) if total is None else total,
             "mode": "personal", "start": "2026-12-04T10:00:00+09:00", "duration_s": 32.5, "time_valid": True}
        m.update(kw)
        return m

    def start(self, mode="personal", token=None, ing=None, **kw):
        return (ing or self.ing).start(mode, token or self.t1, self.meta(**kw))

    def put(self, uid, off, n=CHUNK, ing=None):
        return (ing or self.ing).put("personal", self.t1, uid, off, self.data[off:off + n])

    def finish(self, uid, sha=None, ing=None):
        return (ing or self.ing).finish("personal", self.t1, uid, sha or self.sha)

    def upload_all(self, uid, step=CHUNK):
        for off in range(0, len(self.data), step):
            self.put(uid, off, step)

    def test_start_twice_same_upload(self):
        s1, b1 = self.start()
        s2, b2 = self.start()
        self.assertEqual((s1, s2), (200, 200))
        self.assertEqual(b1["upload_id"], b2["upload_id"])
        self.assertEqual((b2["offset"], b2["done"]), (0, False))

    def test_chunk_offset_mismatch_409(self):
        _, b = self.start()
        s, body = self.ing.put("personal", self.t1, b["upload_id"], 10, b"x" * 10)
        self.assertEqual((s, body["offset"]), (409, 0))

    def test_resume_after_partial(self):
        _, b = self.start()
        self.put(b["upload_id"], 0)
        self.put(b["upload_id"], CHUNK)
        _, b2 = self.start()
        self.assertEqual(b2["upload_id"], b["upload_id"])
        self.assertEqual(b2["offset"], 2 * CHUNK)

    def test_resume_after_restart(self):
        _, b = self.start()
        self.put(b["upload_id"], 0)
        self.put(b["upload_id"], CHUNK)
        ing2 = Ingest(self.root, self.tokens, self.lib)
        s, b2 = self.start(ing=ing2)
        self.assertEqual(s, 200)
        self.assertEqual(b2["upload_id"], b["upload_id"])
        self.assertEqual(b2["offset"], 2 * CHUNK)
        for off in range(2 * CHUNK, len(self.data), CHUNK):
            self.assertEqual(self.put(b["upload_id"], off, ing=ing2)[0], 200)
        self.assertEqual(self.finish(b["upload_id"], ing=ing2), (200, {"ok": True}))

    def test_resent_chunk_ignored_ok(self):
        _, b = self.start()
        self.put(b["upload_id"], 0)
        s, body = self.put(b["upload_id"], 0)
        self.assertEqual((s, body["received"]), (200, CHUNK))

    def test_unknown_upload_id_410(self):
        self.assertEqual(self.ing.put("personal", self.t1, "nope", 0, b"x")[0], 410)
        self.assertEqual(self.ing.finish("personal", self.t1, "nope", self.sha)[0], 410)
        self.assertEqual(self.ing.put("personal", self.t1, "../x", 0, b"x")[0], 410)

    def test_finish_checks_sha256(self):
        _, b = self.start()
        self.upload_all(b["upload_id"])
        self.assertEqual(self.finish(b["upload_id"], "0" * 64)[0], 422)
        # 해시가 맞지 않은 업로드는 버려진다: 같은 upload_id 는 410, start 부터 0 으로 다시
        self.assertEqual(self.finish(b["upload_id"])[0], 410)
        _, b = self.start()
        self.assertEqual(b["offset"], 0)
        self.upload_all(b["upload_id"])
        self.assertEqual(self.finish(b["upload_id"]), (200, {"ok": True}))

    def test_finish_before_all_bytes_409(self):
        _, b = self.start()
        self.put(b["upload_id"], 0)
        s, body = self.finish(b["upload_id"])
        self.assertEqual((s, body["offset"]), (409, CHUNK))

    def test_finish_twice_ok(self):
        _, b = self.start()
        self.upload_all(b["upload_id"])
        self.finish(b["upload_id"])
        self.assertEqual(self.finish(b["upload_id"]), (200, {"ok": True}))

    def test_start_after_done_reports_complete(self):
        _, b = self.start()
        self.upload_all(b["upload_id"])
        self.finish(b["upload_id"])
        s, b2 = self.start()
        self.assertEqual(s, 200)
        self.assertEqual(b2["offset"], len(self.data))
        self.assertTrue(b2["done"])

    def test_put_after_done_ok(self):
        _, b = self.start()
        self.upload_all(b["upload_id"])
        self.finish(b["upload_id"])
        s, body = self.put(b["upload_id"], 0)
        self.assertEqual((s, body["received"]), (200, len(self.data)))

    def test_path_traversal_recording_id_rejected(self):
        for rid in ["../../../tmp/evil", "a/b", "", "x" * 65]:
            self.assertEqual(self.start(rid=rid)[0], 400, rid)

    def test_malformed_meta_rejected_400(self):
        good = self.meta()
        for bad in [dict(good, recording_id=[1]), dict(good, recording_id=123), dict(good, sha256="zz"),
                    dict(good, sha256=["a"]), dict(good, total_bytes=-5), dict(good, total_bytes="x"),
                    dict(good, total_bytes=[1]), "notadict"]:
            self.assertEqual(self.ing.start("personal", self.t1, bad)[0], 400, bad)

    def test_repeat_finish_with_wrong_sha_422(self):
        _, b = self.start()
        self.upload_all(b["upload_id"])
        self.assertEqual(self.finish(b["upload_id"])[0], 200)
        self.assertEqual(self.finish(b["upload_id"], "0" * 64)[0], 422)  # 명세 2절: 해시 불일치는 422

    def test_same_recording_id_different_sha_409(self):
        self.start()
        s, body = self.start(sha="f" * 64)
        self.assertEqual((s, body["error"]), (409, "id_conflict"))

    def test_chunk_over_10mb_413(self):
        _, b = self.start()
        s, _ = self.ing.put("personal", self.t1, b["upload_id"], 0, b"x" * (10 * 1024 * 1024))
        self.assertEqual(s, 413)

    def test_beyond_total_400(self):
        _, b = self.start(total=10)
        self.assertEqual(self.ing.put("personal", self.t1, b["upload_id"], 0, b"x" * 11)[0], 400)

    def test_auth_401_403(self):
        self.assertEqual(self.ing.start("personal", None, self.meta())[0], 401)
        self.assertEqual(self.ing.start("personal", "wrong", self.meta())[0], 401)
        self.assertEqual(self.ing.start("personal", self.t2, self.meta())[0], 403)
        _, b = self.start()
        self.assertEqual(self.ing.put("personal", "wrong", b["upload_id"], 0, b"x")[0], 401)
        self.assertEqual(self.ing.finish("personal", self.t2, b["upload_id"], self.sha)[0], 403)

    def test_wrong_mode_upload_id_410(self):
        _, b = self.start()
        self.assertEqual(self.ing.put("meeting", self.t2, b["upload_id"], 0, b"x")[0], 410)

    def test_received_file_equals_original(self):
        _, b = self.start()
        self.upload_all(b["upload_id"], 4 * CHUNK)
        self.assertEqual(self.finish(b["upload_id"])[0], 200)
        self.assertEqual((self.root / "personal" / (RID + ".wav")).read_bytes(), self.data)
        meta = json.loads((self.root / "personal" / (RID + ".json")).read_text(encoding="utf-8"))
        self.assertEqual(meta["recording_id"], RID)

    def test_done_registers_in_library(self):
        _, b = self.start()
        self.upload_all(b["upload_id"])
        self.assertIsNone(self.lib.get(RID))
        self.finish(b["upload_id"])
        rec = self.lib.get(RID)
        self.assertEqual((rec.status, rec.mode, rec.duration_s), ("received", "personal", 32.5))
        self.assertEqual(rec.start_iso, "2026-12-04T10:00:00+09:00")
        self.assertEqual(hashlib.sha256(Path(rec.wav_path).read_bytes()).hexdigest(), self.sha)
        self.assertEqual(rec.out_dir, "")
        self.assertEqual([r.rid for r in self.lib.list()], [RID])

    def test_failed_finish_not_registered(self):
        _, b = self.start()
        self.upload_all(b["upload_id"])
        self.finish(b["upload_id"], "0" * 64)
        self.assertIsNone(self.lib.get(RID))

    def test_time_invalid_records_receive_time(self):
        _, b = self.start(time_valid=False, start="2000-01-01T00:00:00+09:00")
        self.upload_all(b["upload_id"])
        self.finish(b["upload_id"])
        meta = json.loads((self.root / "personal" / (RID + ".json")).read_text(encoding="utf-8"))
        self.assertIn("received_at", meta)


class LibraryTest(unittest.TestCase):
    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, self.tmp, True)
        self.lib = Library(self.tmp / "l.db")

    def test_status_and_output(self):
        self.lib.add({"recording_id": "r1", "mode": "meeting", "start": "s", "duration_s": 1}, "/x/r1.wav")
        self.lib.set_status("r1", "failed", "오류")
        r = self.lib.get("r1")
        self.assertEqual((r.status, r.error), ("failed", "오류"))
        self.lib.set_output("r1", "/out/r1")
        self.assertEqual(Library(self.tmp / "l.db").get("r1").out_dir, "/out/r1")
        self.assertIsNone(self.lib.get("zz"))

    def test_add_is_idempotent_keeps_status(self):
        m = {"recording_id": "r1", "mode": "personal", "start": "s", "duration_s": 1}
        self.lib.add(m, "/x")
        self.lib.set_status("r1", "done")
        self.lib.add(m, "/x")
        self.assertEqual(self.lib.get("r1").status, "done")

    def test_bad_status_rejected(self):
        self.lib.add({"recording_id": "r1", "mode": "personal"}, "/x")
        with self.assertRaises(ValueError):
            self.lib.set_status("r1", "weird")


if __name__ == "__main__":
    unittest.main()
