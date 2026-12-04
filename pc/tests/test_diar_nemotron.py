import subprocess
import sys
import tempfile
import unittest
import wave
from pathlib import Path
from unittest import mock

from eardrop_pc import app, settings as settings_mod
from eardrop_pc.diar import catalog as diar_catalog
from eardrop_pc.diar.base import Turn
from eardrop_pc.diar.nemotron import NemotronDiarizer, frames_to_turns, load_wav_16k
from eardrop_pc.merge import assign_speakers
from eardrop_pc.stt.base import Segment

PC = Path(__file__).resolve().parents[1]
SR = 16000


def row(*active, p=0.9, n=8):
    r = [0.0] * n
    for k in active:
        r[k] = p
    return r


def write_wav(path, secs=1.0, rate=SR, ch=1, width=2):
    with wave.open(str(path), "wb") as w:
        w.setnchannels(ch)
        w.setsampwidth(width)
        w.setframerate(rate)
        w.writeframes(b"\x00" * width * ch * int(rate * secs))


class FramesToTurns(unittest.TestCase):
    def ft(self, frames, frame_s=0.1, threshold=0.5, min_gap_s=0.25, min_turn_s=0.15):
        return frames_to_turns(frames, frame_s, threshold, min_gap_s, min_turn_s)

    def test_empty_and_silent(self):
        self.assertEqual(self.ft([]), [])
        self.assertEqual(self.ft([row()] * 50), [])
        self.assertEqual(self.ft([row(0, p=0.49)] * 50), [])  # 문턱 아래

    def test_two_speakers_in_order(self):
        frames = [row(0)] * 10 + [row()] * 5 + [row(1)] * 10
        self.assertEqual(self.ft(frames), [Turn(0.0, 1.0, 0), Turn(1.5, 2.5, 1)])

    def test_renumber_by_first_appearance(self):
        frames = [row(5)] * 10 + [row(2)] * 10 + [row(5)] * 10
        self.assertEqual(self.ft(frames), [Turn(0.0, 1.0, 0), Turn(1.0, 2.0, 1), Turn(2.0, 3.0, 0)])

    def test_short_gap_merged_long_gap_kept(self):
        frames = [row(0)] * 10 + [row()] * 2 + [row(0)] * 10 + [row()] * 5 + [row(0)] * 10
        self.assertEqual(self.ft(frames), [Turn(0.0, 2.2, 0), Turn(2.7, 3.7, 0)])

    def test_tiny_turn_dropped_and_neighbours_rejoined(self):
        frames = [row(0)] * 10 + [row(1)] * 1 + [row(0)] * 10
        self.assertEqual(self.ft(frames), [Turn(0.0, 2.1, 0)])
        self.assertEqual(self.ft([row(0)] * 1), [])

    def test_overlap_picks_dominant_speaker(self):
        a = [0.0] * 8
        a[0], a[1] = 0.6, 0.9
        b = [0.0] * 8
        b[0], b[1] = 0.95, 0.7
        frames = [row(0)] * 10 + [a] * 10 + [b] * 10
        self.assertEqual(self.ft(frames), [Turn(0.0, 1.0, 0), Turn(1.0, 2.0, 1), Turn(2.0, 3.0, 0)])

    def test_overlap_tie_lowest_channel(self):
        self.assertEqual(self.ft([row(3, 6)] * 10), [Turn(0.0, 1.0, 0)])

    def test_eight_speakers(self):
        frames = []
        for k in (7, 6, 5, 4, 3, 2, 1, 0):
            frames += [row(k)] * 5
        turns = self.ft(frames)
        self.assertEqual([t.speaker for t in turns], list(range(8)))
        self.assertEqual(turns[-1], Turn(3.5, 4.0, 7))

    def test_merge_assign_speakers_uses_turns(self):
        turns = self.ft([row(0)] * 10 + [row()] * 5 + [row(1)] * 10)
        utts = assign_speakers([Segment(0.1, 0.9, "안녕하세요"), Segment(1.6, 2.4, "네")], turns)
        self.assertEqual([(u.speaker, u.text) for u in utts], [(0, "안녕하세요"), (1, "네")])


class Tape:
    """가짜 음성. 실제 샘플 대신 '진짜 화자' 구간만 들고 있어 긴 녹음도 가볍다."""

    def __init__(self, segs, start, end):
        self.segs, self.start, self.end = segs, start, end  # segs: [(s0, s1, who)], 샘플 단위

    def __len__(self):
        return self.end - self.start

    def __getitem__(self, sl):
        a, b, _ = sl.indices(len(self))
        return Tape(self.segs, self.start + a, self.start + max(a, b))

    def who(self, i):
        x = self.start + i
        for s0, s1, w in self.segs:
            if s0 <= x < s1:
                return w
        return None


def tape(seconds_per_speaker):
    segs, t = [], 0
    for secs, who in seconds_per_speaker:
        n = int(secs * SR)
        if who is not None:
            segs.append((t, t + n, who))
        t += n
    return Tape(segs, 0, t)


class FakeModel:
    """실제 모델처럼 채널을 '등장 순서'로 매긴다. 캐시가 이어지지 않으면 청크마다 번호가 다시 매겨진다."""
    frame_s = 0.5
    step = 60 * SR

    def __init__(self):
        self.calls = []

    def _frames(self, samples, cache):
        n = int(self.frame_s * SR)
        out = []
        for i in range(0, len(samples) - n + 1, n):
            w = samples.who(i)
            out.append(row() if w is None else row(cache.setdefault(w, len(cache))))
        return out

    def offline(self, samples):
        self.calls.append(("offline", len(samples)))
        return self._frames(samples, {})

    def stream_plan(self, n):
        return [(a, min(a + self.step, n), a == 0, a + self.step >= n) for a in range(0, n, self.step)]

    def stream_step(self, samples, first, last, cache):
        self.calls.append(("stream", len(samples), first, last, cache is not None))
        cache = {} if cache is None else cache
        return self._frames(samples, cache), cache


def make(model, samples, **kw):
    return NemotronDiarizer(cache_dir="unused", model_factory=lambda: model,
                            audio_loader=lambda p: samples, **kw)


class Diarizer(unittest.TestCase):
    def run_d(self, d, cancel=lambda: False):
        prog = []
        turns = d.diarize("x.wav", prog.append, cancel)
        return turns, prog

    def test_short_audio_offline_single_pass(self):
        m = FakeModel()
        turns, prog = self.run_d(make(m, tape([(10, "A"), (5, None), (10, "B")])))
        self.assertEqual(m.calls, [("offline", 25 * SR)])
        self.assertEqual(turns, [Turn(0.0, 10.0, 0), Turn(15.0, 25.0, 1)])
        self.assertEqual(prog[-1], 1.0)

    def test_threshold_900s(self):
        m = FakeModel()
        make(m, tape([(900, "A")])).diarize("x", lambda p: None, lambda: False)
        self.assertEqual([c[0] for c in m.calls], ["offline"])
        m = FakeModel()
        make(m, tape([(901, "A")])).diarize("x", lambda p: None, lambda: False)
        self.assertEqual({c[0] for c in m.calls}, {"stream"})
        self.assertEqual(len(m.calls), 16)

    def test_streaming_keeps_speaker_numbers_across_chunks(self):
        m = FakeModel()  # 첫 청크는 A→B, 둘째 청크는 B→A 순서
        t = tape([(30, "A"), (30, "B"), (30, "B"), (30, "A"), (900, "B")])
        turns, prog = self.run_d(make(m, t))
        self.assertEqual(turns, [Turn(0.0, 30.0, 0), Turn(30.0, 90.0, 1),
                                 Turn(90.0, 120.0, 0), Turn(120.0, 1020.0, 1)])
        self.assertEqual([c[4] for c in m.calls], [False] + [True] * (len(m.calls) - 1))
        self.assertTrue(m.calls[0][2] and m.calls[-1][3])
        self.assertEqual(prog, sorted(prog))
        self.assertTrue(all(0.0 <= p <= 1.0 for p in prog))
        self.assertGreater(len(set(prog)), 5)
        self.assertEqual(prog[-1], 1.0)

    def test_cancel_midway(self):
        m = FakeModel()
        n = [0]

        def cancel():
            n[0] += 1
            return n[0] > 3

        with self.assertRaisesRegex(RuntimeError, "취소"):
            make(m, tape([(1200, "A")])).diarize("x", lambda p: None, cancel)
        self.assertLess(len(m.calls), 5)

    def test_empty_audio_returns_empty_without_model(self):
        def boom():
            raise AssertionError("모델을 열면 안 됨")
        d = NemotronDiarizer(cache_dir="unused", model_factory=boom, audio_loader=lambda p: tape([]))
        prog = []
        self.assertEqual(d.diarize("x", prog.append, lambda: False), [])
        self.assertEqual(prog[-1], 1.0)


class WavLoading(unittest.TestCase):
    def setUp(self):
        self.d = Path(tempfile.mkdtemp())

    def tearDown(self):
        import shutil
        shutil.rmtree(self.d, True)

    def test_16k_mono_pcm16_read(self):
        p = self.d / "a.wav"
        write_wav(p, secs=2)
        self.assertEqual(len(load_wav_16k(p)), 2 * SR)

    def test_zero_length_header_reads_remaining_data(self):
        p = self.d / "z.wav"
        write_wav(p, secs=1)
        raw = bytearray(p.read_bytes())
        raw[40:44] = b"\x00\x00\x00\x00"  # 녹음 중 꺼져 길이가 기록되지 않은 헤더
        p.write_bytes(bytes(raw))
        self.assertEqual(len(load_wav_16k(p)), SR)

    def test_wrong_formats_rejected_in_korean(self):
        for name, kw in (("r.wav", {"rate": 8000}), ("c.wav", {"ch": 2}), ("w.wav", {"width": 1})):
            p = self.d / name
            write_wav(p, **kw)
            with self.assertRaisesRegex(RuntimeError, "16 ?kHz"):
                load_wav_16k(p)
        p = self.d / "bad.wav"
        p.write_bytes(b"not a wav")
        with self.assertRaisesRegex(RuntimeError, "[가-힣]"):
            load_wav_16k(p)

    def test_diarizer_uses_real_wav_reader_by_default(self):
        p = self.d / "a.wav"
        write_wav(p, secs=3)
        calls = []

        class M:
            frame_s = 0.01

            def offline(self, samples):
                calls.append(len(samples))
                return []

        d = NemotronDiarizer(cache_dir=self.d, model_factory=M)
        self.assertEqual(d.diarize(str(p), lambda x: None, lambda: False), [])
        self.assertEqual(calls, [3 * SR])
        bad = self.d / "b.wav"
        write_wav(bad, rate=8000)
        with self.assertRaisesRegex(RuntimeError, "16 ?kHz"):
            d.diarize(str(bad), lambda x: None, lambda: False)


class RealFactoryErrors(unittest.TestCase):
    def setUp(self):
        self.d = Path(tempfile.mkdtemp())
        self.wav = self.d / "a.wav"
        write_wav(self.wav, secs=1)

    def tearDown(self):
        import shutil
        shutil.rmtree(self.d, True)

    def fake_snapshot(self):
        s = self.d / "models--nvidia--Nemotron-3-Diarization" / "snapshots" / "abc"
        s.mkdir(parents=True)
        for n in diar_catalog.REQUIRED:
            (s / n).write_text("{}")
        return s

    def test_not_downloaded_fails_at_construction(self):
        with self.assertRaisesRegex(RuntimeError, "설정.*내려받기"):
            NemotronDiarizer(cache_dir=self.d)

    def test_missing_packages_fail_at_construction_no_auto_install(self):
        self.fake_snapshot()
        self.assertTrue(diar_catalog.is_downloaded("nemotron", self.d))
        with mock.patch.dict(sys.modules, {"torch": None, "transformers": None, "numpy": None}):
            with self.assertRaises(RuntimeError) as cm:
                NemotronDiarizer(cache_dir=self.d)
        msg = str(cm.exception)
        self.assertRegex(msg, "[가-힣]")
        self.assertIn("requirements-diar.txt", msg)
        for name in ("torch", "transformers", "numpy"):
            self.assertIn(name, msg)

    def test_ready_when_downloaded_and_packages_found(self):
        self.fake_snapshot()
        with mock.patch("eardrop_pc.diar.nemotron._missing_packages", return_value=[]):
            self.assertIsInstance(NemotronDiarizer(cache_dir=self.d), NemotronDiarizer)

    def test_worker_fails_before_stt_with_korean_reason(self):
        from eardrop_pc.store import Library
        from eardrop_pc.worker import Worker
        lib = Library(self.d / "lib.db")
        lib.add({"recording_id": "r1", "mode": "meeting", "start": "2026-12-04T10:00:00+09:00",
                 "duration_s": 1}, str(self.wav))
        called = []

        class Stt:
            def __init__(self, *a, **k):
                called.append("init")

            def transcribe(self, *a):
                called.append("transcribe")
                return []

        s = settings_mod.Settings(output_dir=str(self.d / "out"), diar="nemotron")
        with mock.patch("eardrop_pc.stt.fw.FasterWhisperEngine", Stt):
            w = Worker(lib, lambda: s, app.make_engine_factory(self.d / "models"))
            w.start_one("r1")
            w.join(10)
        rec = lib.get("r1")
        self.assertEqual(rec.status, "failed")
        self.assertIn("내려받기", rec.error)
        self.assertNotIn("transcribe", called)


class AdapterErrors(unittest.TestCase):
    """실제 패키지 대신 가짜 모듈로 _TransformersAdapter 의 오류 안내만 확인한다."""

    def adapter_error(self, exc):
        import types
        from eardrop_pc.diar.nemotron import _TransformersAdapter
        tf = types.ModuleType("transformers")

        class Auto:
            @staticmethod
            def from_pretrained(path):
                raise exc

        tf.AutoProcessor = tf.AutoModelForAudioFrameClassification = Auto
        torch = types.ModuleType("torch")
        torch.set_num_threads = lambda n: None
        with mock.patch.dict(sys.modules, {"numpy": types.ModuleType("numpy"), "torch": torch,
                                           "transformers": tf}):
            with self.assertRaises(RuntimeError) as cm:
                _TransformersAdapter("snap", 0)
        return str(cm.exception)

    def test_missing_sub_dependency_named(self):
        msg = self.adapter_error(ImportError("No module named 'librosa'", name="librosa"))
        self.assertIn("librosa", msg)
        self.assertNotIn("모름", msg)

    def test_corrupt_model_file_korean(self):
        msg = self.adapter_error(OSError("Error while deserializing header"))
        self.assertIn("다시 내려받", msg)

    def test_unknown_model_type(self):
        msg = self.adapter_error(ValueError("model type nemotron3_diarization not recognized"))
        self.assertIn("transformers", msg)

    def test_module_import_needs_no_heavy_packages(self):
        code = ("import sys; import eardrop_pc.diar.nemotron, eardrop_pc.diar.catalog, eardrop_pc.app; "
                "bad=[m for m in ('torch','transformers','numpy') if m in sys.modules]; "
                "sys.exit(1 if bad else 0)")
        r = subprocess.run([sys.executable, "-I", "-c", f"import sys; sys.path.insert(0, {str(PC)!r}); {code}"],
                           capture_output=True, text=True, timeout=60)
        self.assertEqual(r.returncode, 0, r.stderr)


class Catalog(unittest.TestCase):
    def test_entry_and_download_calls_hub(self):
        self.assertEqual([m.id for m in diar_catalog.DIAR_MODELS], ["nemotron"])
        got = {}

        class Hub:
            @staticmethod
            def snapshot_download(repo, cache_dir, allow_patterns):
                got.update(repo=repo, pats=allow_patterns)

        prog = []
        with mock.patch.dict(sys.modules, {"huggingface_hub": Hub}):
            diar_catalog.download("nemotron", Path("x"), prog.append)
        self.assertEqual(got["repo"], "nvidia/Nemotron-3-Diarization")
        self.assertTrue(set(diar_catalog.REQUIRED) <= set(got["pats"]))
        self.assertEqual(prog, [0.0, 1.0])
        with self.assertRaises(ValueError):
            diar_catalog.download("bogus", Path("x"), prog.append)

    def test_is_downloaded_missing(self):
        self.assertFalse(diar_catalog.is_downloaded("nemotron", Path("/nonexistent/zzz")))


class Registration(unittest.TestCase):
    def test_registered_and_factory_builds_it(self):
        self.assertEqual(set(app.DIARIZERS), {"none", "nemotron"})
        self.assertEqual(set(app.DIARIZERS), set(settings_mod.DIAR_CHOICES))
        with tempfile.TemporaryDirectory() as t:
            snap = Path(t) / "models--nvidia--Nemotron-3-Diarization" / "snapshots" / "abc"
            snap.mkdir(parents=True)
            for n in diar_catalog.REQUIRED:
                (snap / n).write_text("{}")
            with mock.patch("eardrop_pc.diar.nemotron._missing_packages", return_value=[]):
                _, d = app.make_engine_factory(Path(t))(settings_mod.Settings(diar="nemotron"))
        self.assertIsInstance(d, NemotronDiarizer)

    def test_invalid_stored_choice_falls_back_to_none(self):
        with tempfile.TemporaryDirectory() as t:
            p = Path(t) / "s.json"
            p.write_text('{"diar": "pyannote"}', encoding="utf-8")
            self.assertEqual(settings_mod.load(p).diar, "none")
            p.write_text('{"diar": "nemotron"}', encoding="utf-8")
            self.assertEqual(settings_mod.load(p).diar, "nemotron")


if __name__ == "__main__":
    unittest.main()
