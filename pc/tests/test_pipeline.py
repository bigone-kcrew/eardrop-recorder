import json
import shutil
import tempfile
import threading
import unittest
import wave
from dataclasses import replace
from http.server import BaseHTTPRequestHandler, HTTPServer
from pathlib import Path

from eardrop_pc import edits as edits_mod
from eardrop_pc import pipeline
from eardrop_pc.diar.base import Turn
from eardrop_pc.diar.none import NoDiarizer
from eardrop_pc.settings import Settings
from eardrop_pc.stt.base import Segment
from eardrop_pc.stt.fw import FasterWhisperEngine
from eardrop_pc.store import Library
from eardrop_pc.worker import Worker

SEGS = [Segment(0.0, 2.0, "안녕하세요 회의를 시작합니다"), Segment(3.0, 5.0, "첫 안건입니다")]


class FakeStt:
    def __init__(self, segs=None, boom=None):
        self.segs = SEGS if segs is None else segs
        self.boom = boom
        self.calls = 0

    def transcribe(self, wav_path, on_progress, cancel):
        self.calls += 1
        on_progress(0.5)
        if self.boom:
            raise self.boom
        on_progress(1.0)
        return list(self.segs)


class FakeDiar:
    def __init__(self):
        self.calls = 0

    def diarize(self, wav_path, on_progress, cancel):
        self.calls += 1
        on_progress(1.0)
        return [Turn(0.0, 2.5, 1), Turn(2.5, 6.0, 2)]


def make_wav(path, secs=1):
    with wave.open(str(path), "wb") as w:
        w.setnchannels(1)
        w.setsampwidth(2)
        w.setframerate(8000)
        w.writeframes(b"\x00\x00" * 8000 * secs)


class _Llm(BaseHTTPRequestHandler):
    reply = "garbage"

    def do_POST(self):
        self.rfile.read(int(self.headers.get("Content-Length", 0)))
        body = json.dumps({"choices": [{"message": {"content": type(self).reply}}]}).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *a):
        pass


class Base(unittest.TestCase):
    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, self.tmp, True)
        self.lib = Library(self.tmp / "lib.db")
        self.out = self.tmp / "출력 폴더"
        self.s = Settings(output_dir=str(self.out))
        self.progress = []

    def add(self, rid="r1", mode="meeting", start="2026-12-04T10:00:00+09:00", **kw):
        wav = self.tmp / f"{rid}.wav"
        make_wav(wav)
        meta = {"recording_id": rid, "mode": mode, "start": start, "duration_s": 6.0,
                "time_valid": True}
        meta.update(kw)
        self.lib.add(meta, str(wav))
        return self.lib.get(rid)

    def run_p(self, rec, stt=None, diar=None, s=None, cancel=lambda: False):
        return pipeline.process(rec, s or self.s, stt or FakeStt(), diar or NoDiarizer(), self.lib,
                                lambda st, p: self.progress.append((st, p)), cancel)

    def llm_server(self, reply):
        _Llm.reply = reply
        srv = HTTPServer(("127.0.0.1", 0), _Llm)
        threading.Thread(target=srv.serve_forever, daemon=True).start()
        self.addCleanup(srv.server_close)
        self.addCleanup(srv.shutdown)
        return f"http://127.0.0.1:{srv.server_port}"


class ProcessTest(Base):
    def test_process_writes_all_outputs(self):
        rec = self.add(markers=[1.0])
        d = self.run_p(rec, diar=FakeDiar())
        self.assertEqual(d, self.out / "2026-12-04_1000_회의")
        for n in ("minutes.md", "minutes.html", "transcript.json", "audio.wav"):
            self.assertTrue((d / n).is_file(), n)
        self.assertIn("첫 안건입니다", (d / "minutes.md").read_text(encoding="utf-8"))
        self.assertIn("회의 2026-12-04 10:00", (d / "minutes.md").read_text(encoding="utf-8"))
        t = json.loads((d / "transcript.json").read_text(encoding="utf-8"))
        self.assertEqual(t["markers"], [1.0])
        self.assertEqual(len(t["utterances"]), 2)
        self.assertEqual(t["utterances"][1]["speaker"], 2)
        r = self.lib.get("r1")
        self.assertEqual((r.status, r.out_dir), ("done", str(d)))
        stages = []
        for st, _p in self.progress:
            if st not in stages:
                stages.append(st)
        self.assertEqual(stages, ["전사", "화자 구분", "요약", "저장"])
        self.assertEqual([p.name for p in self.out.iterdir()], [d.name])

    def test_personal_folder_name(self):
        d = self.run_p(self.add(mode="personal"))
        self.assertEqual(d.name, "2026-12-04_1000_개인")
        self.assertIn("음성 메모 2026-12-04 10:00", (d / "minutes.md").read_text(encoding="utf-8"))

    def test_no_partial_output_on_failure(self):
        rec = self.add()
        with self.assertRaises(RuntimeError):
            self.run_p(rec, stt=FakeStt(boom=RuntimeError("엔진 오류")))
        self.assertEqual(list(self.out.iterdir()), [])
        r = self.lib.get("r1")
        self.assertEqual(r.status, "failed")
        self.assertIn("엔진 오류", r.error)

    def test_output_dir_missing_marks_failed(self):
        blocker = self.tmp / "file.txt"
        blocker.write_text("x")
        s = Settings(output_dir=str(blocker / "sub"))
        with self.assertRaises(RuntimeError):
            self.run_p(self.add(), s=s)
        r = self.lib.get("r1")
        self.assertEqual(r.status, "failed")
        self.assertIn(str(blocker / "sub"), r.error)

    def test_output_dir_empty(self):
        with self.assertRaises(RuntimeError):
            self.run_p(self.add(), s=Settings(output_dir=""))
        self.assertIn("출력 폴더가 설정되지 않았습니다", self.lib.get("r1").error)

    def test_korean_and_space_in_output_path(self):
        s = Settings(output_dir=str(self.tmp / "내 문서" / "회의 록"))
        d = self.run_p(self.add(), s=s)
        self.assertTrue((d / "minutes.html").is_file())
        self.assertEqual(self.lib.get("r1").status, "done")

    def test_model_not_downloaded_gives_korean_hint(self):
        eng = FasterWhisperEngine("small", self.tmp / "cache", "ko", 5)
        with self.assertRaises(RuntimeError):
            self.run_p(self.add(), stt=eng)
        r = self.lib.get("r1")
        self.assertEqual(r.status, "failed")
        self.assertIn("다운로드", r.error)
        self.assertEqual(list(self.out.iterdir()), [])

    def test_cancel_leaves_status_failed_not_done(self):
        flag = {"c": False}

        class Stt(FakeStt):
            def transcribe(s, wav, on_progress, cancel):
                flag["c"] = True
                return list(SEGS)

        with self.assertRaises(RuntimeError):
            self.run_p(self.add(), stt=Stt(), cancel=lambda: flag["c"])
        r = self.lib.get("r1")
        self.assertEqual((r.status, r.error), ("failed", "취소됨"))
        self.assertEqual(list(self.out.iterdir()), [])

    def test_empty_transcript_still_produces_minutes(self):
        d = self.run_p(self.add(), stt=FakeStt(segs=[]))
        self.assertIn("전사된 내용이 없습니다", (d / "minutes.md").read_text(encoding="utf-8"))
        self.assertIn("전사된 내용이 없습니다", (d / "minutes.html").read_text(encoding="utf-8"))
        self.assertEqual(self.lib.get("r1").status, "done")

    def test_llm_error_omits_summary_with_warning(self):
        s = Settings(output_dir=str(self.out), llm_url=self.llm_server("garbage"), llm_model="m")
        d = self.run_p(self.add(), s=s)
        t = json.loads((d / "transcript.json").read_text(encoding="utf-8"))
        self.assertIsNone(t["summary"])
        self.assertEqual(len(t["warnings"]), 1)
        self.assertEqual(self.lib.get("r1").status, "done")

    def test_summary_used_when_llm_ok(self):
        reply = json.dumps({"title": "예산 회의", "summary": "예산을 논의함", "decisions": ["승인"],
                            "todos": ["보고서 작성"]}, ensure_ascii=False)
        s = Settings(output_dir=str(self.out), llm_url=self.llm_server(reply), llm_model="m",
                     llm_key="SECRETKEY")
        d = self.run_p(self.add(), s=s)
        md = (d / "minutes.md").read_text(encoding="utf-8")
        self.assertIn("예산 회의", md)
        self.assertIn("예산을 논의함", md)
        t = json.loads((d / "transcript.json").read_text(encoding="utf-8"))
        self.assertEqual(t["warnings"], [])
        self.assertNotIn("SECRETKEY", json.dumps(t))

    def test_collision_suffix(self):
        d1 = self.run_p(self.add("r1"))
        d2 = self.run_p(self.add("r2"))
        d3 = self.run_p(self.add("r3"))
        self.assertEqual([d1.name, d2.name, d3.name],
                         ["2026-12-04_1000_회의", "2026-12-04_1000_회의-2", "2026-12-04_1000_회의-3"])

    def test_copy_audio_setting(self):
        s = Settings(output_dir=str(self.out), copy_audio=False)
        d = self.run_p(self.add(), s=s)
        self.assertFalse((d / "audio.wav").exists())
        self.assertNotIn("audio.wav", (d / "minutes.html").read_text(encoding="utf-8"))

    def test_rerender_applies_edits_without_running_engines(self):
        stt, diar = FakeStt(), FakeDiar()
        d = self.run_p(self.add(), stt=stt, diar=diar)
        self.assertEqual((stt.calls, diar.calls), (1, 1))
        edits_mod.save(d, edits_mod.Edits(names={1: "김철수"}, moves={1: 1}))
        pipeline.rerender(d, self.s)
        md = (d / "minutes.md").read_text(encoding="utf-8")
        self.assertIn("김철수", md)
        self.assertNotIn("화자 2", md)
        self.assertIn("김철수", (d / "minutes.html").read_text(encoding="utf-8"))
        pipeline.rerender(d, self.s)  # 반복 호출 안전
        self.assertEqual((stt.calls, diar.calls), (1, 1))
        self.assertEqual(sorted(p.name for p in d.iterdir() if p.suffix == ".tmp"), [])


class FixRound1Test(Base):
    def test_post_rename_bookkeeping_failure_rolls_back_folder(self):
        class Lib:
            def __init__(s, inner):
                s.i, s.n = inner, 0

            def __getattr__(s, k):
                return getattr(s.i, k)

            def set_output(s, rid, path):
                s.n += 1
                if s.n == 1:
                    raise OSError("db")
                s.i.set_output(rid, path)

        rec = self.add()
        lib = Lib(self.lib)
        with self.assertRaises(OSError):
            pipeline.process(rec, self.s, FakeStt(), NoDiarizer(), lib, lambda a, b: None, lambda: False)
        self.assertEqual(list(self.out.iterdir()), [])
        self.assertEqual(self.lib.get("r1").status, "failed")
        d = pipeline.process(rec, self.s, FakeStt(), NoDiarizer(), lib, lambda a, b: None, lambda: False)
        self.assertEqual(d.name, "2026-12-04_1000_회의")

    def test_real_error_not_relabelled_as_cancel(self):
        flag = {"c": False}

        class Stt(FakeStt):
            def transcribe(s, wav, on_progress, cancel):
                flag["c"] = True
                raise RuntimeError("디스크 오류")

        with self.assertRaises(RuntimeError):
            self.run_p(self.add(), stt=Stt(), cancel=lambda: flag["c"])
        self.assertEqual(self.lib.get("r1").error, "디스크 오류")

    def test_cancel_during_diarize_and_save(self):
        class D(FakeDiar):
            def diarize(s, wav, on_progress, cancel):
                flag["c"] = True
                return []

        flag = {"c": False}
        with self.assertRaises(RuntimeError):
            self.run_p(self.add(), diar=D(), cancel=lambda: flag["c"])
        self.assertEqual(self.lib.get("r1").error, "취소됨")
        # 저장 단계: 진행 보고 "저장"에서 취소 요청
        flag2 = {"c": False}

        def prog(st, p):
            if st == "저장":
                flag2["c"] = True
        with self.assertRaises(RuntimeError):
            pipeline.process(self.add("r2"), self.s, FakeStt(), NoDiarizer(), self.lib, prog,
                             lambda: flag2["c"])
        self.assertEqual(self.lib.get("r2").error, "취소됨")
        self.assertEqual(list(self.out.iterdir()), [])

    def test_recover_sweeps_only_stale_tmp(self):
        self.out.mkdir()
        (self.out / ".eardrop-tmp-abc").mkdir()
        (self.out / ".eardrop-tmp-abc" / "audio.wav").write_bytes(b"x")
        (self.out / "2026-12-04_1000_회의").mkdir()
        (self.out / "기타").mkdir()
        Worker(self.lib, lambda: self.s, lambda s: None).recover()
        self.assertEqual(sorted(p.name for p in self.out.iterdir()), ["2026-12-04_1000_회의", "기타"])
        Worker(self.lib, lambda: Settings(output_dir=str(self.tmp / "none")), lambda s: None).recover()


class WorkerTest(Base):
    def factory(self, s):
        self.stt = FakeStt()
        return self.stt, NoDiarizer()

    def test_processing_format_does_not_change_source_mode(self):
        rec = self.add("r1")
        w = Worker(self.lib, lambda: self.s, self.factory)
        w.start_one("r1", "lecture")
        w.join(20)
        saved = self.lib.get("r1")
        data = json.loads((Path(saved.out_dir) / "transcript.json").read_text(encoding="utf-8"))
        self.assertEqual(saved.mode, rec.mode)
        self.assertEqual((data["mode"], data["personal_style"]), ("personal", "lecture"))

    def test_personal_recording_can_use_meeting_format(self):
        self.add("r1", mode="personal")
        seen = []
        w = Worker(self.lib, lambda: replace(self.s, diar="pyannote", diar_personal="none"),
                   lambda s: (seen.append(s.diar) or FakeStt(), NoDiarizer()))
        w.start_one("r1", "meeting")
        w.join(20)
        saved = self.lib.get("r1")
        data = json.loads((Path(saved.out_dir) / "transcript.json").read_text(encoding="utf-8"))
        self.assertEqual(saved.mode, "personal")
        self.assertEqual(data["mode"], "meeting")
        self.assertEqual(seen, ["pyannote"])

    def test_recover_marks_processing_as_failed(self):
        self.add("r1")
        self.lib.set_status("r1", "processing")
        w = Worker(self.lib, lambda: self.s, self.factory)
        w.recover()
        r = self.lib.get("r1")
        self.assertEqual((r.status, r.error), ("failed", "앱이 종료되어 중단됨"))

    def test_output_dir_missing_marks_failed_and_continues(self):
        blocker = self.tmp / "file.txt"
        blocker.write_text("x")
        bad = Settings(output_dir=str(blocker / "sub"))
        self.add("r1", start="2026-12-04T09:00:00+09:00")
        self.add("r2", start="2026-12-04T10:00:00+09:00")
        seq = iter([bad, self.s])
        w = Worker(self.lib, lambda: next(seq), self.factory)
        w.start_all()
        w.join(20)
        self.assertEqual(self.lib.get("r1").status, "failed")
        self.assertEqual(self.lib.get("r2").status, "done")
        self.assertFalse(w.status()["running"])

    def test_second_start_ignored_and_status(self):
        gate = threading.Event()

        class Stt(FakeStt):
            def transcribe(s, wav, on_progress, cancel):
                gate.wait(10)
                return list(SEGS)

        w = Worker(self.lib, lambda: self.s, lambda s: (Stt(), NoDiarizer()))
        self.add("r1")
        w.start_one("r1")
        w.start_one("r1")
        st = w.status()
        self.assertTrue(st["running"])
        self.assertEqual(st["rid"], "r1")
        gate.set()
        w.join(20)
        self.assertEqual(w.status()["running"], False)
        self.assertEqual(self.lib.get("r1").status, "done")

    def test_worker_cancel(self):
        started = threading.Event()

        class Stt(FakeStt):
            def transcribe(s, wav, on_progress, cancel):
                started.set()
                while not cancel():
                    threading.Event().wait(0.01)
                raise RuntimeError("취소됨")

        w = Worker(self.lib, lambda: self.s, lambda s: (Stt(), NoDiarizer()))
        self.add("r1")
        w.start_one("r1")
        self.assertTrue(started.wait(10))
        w.cancel()
        w.join(20)
        self.assertEqual(self.lib.get("r1").status, "failed")
        self.assertEqual(self.lib.get("r1").error, "취소됨")


if __name__ == "__main__":
    unittest.main()
