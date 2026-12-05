import os
import struct
import sys
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest import mock

from eardrop_pc.stt import catalog

from eardrop_pc.stt.base import Segment
from eardrop_pc.stt.fw import FasterWhisperEngine


def seg(s, e, t):
    return SimpleNamespace(start=s, end=e, text=t)


class FakeModel:
    def __init__(self, segs, duration=10.0):
        self.segs, self.duration = segs, duration
        self.calls = []
        self.yielded = 0

    def transcribe(self, path, **kw):
        self.calls.append((path, kw))

        def gen():
            for s in self.segs:
                self.yielded += 1
                yield s
        return gen(), SimpleNamespace(duration=self.duration)


def engine(model, **kw):
    return FasterWhisperEngine("tiny", Path("."), "ko", 5, model_factory=lambda: model, **kw)


class FwTest(unittest.TestCase):
    def test_segments_mapped_and_progress_monotonic(self):
        m = FakeModel([seg(0, 2, " 안녕 "), seg(2, 4, "  "), seg(4, 12, "끝")])
        prog = []
        out = engine(m).transcribe("a.wav", prog.append, lambda: False)
        self.assertEqual(out, [Segment(0, 2, "안녕"), Segment(4, 12, "끝")])
        self.assertEqual(prog, sorted(prog))
        self.assertEqual(prog[-1], 1.0)
        self.assertTrue(all(0.0 <= p <= 1.0 for p in prog))
        path, kw = m.calls[0]
        self.assertEqual(path, "a.wav")
        self.assertEqual(kw, dict(language="ko", beam_size=5, vad_filter=True,
                                  condition_on_previous_text=False))

    def test_cancel_stops_midway(self):
        m = FakeModel([seg(0, 1, "a"), seg(1, 2, "b"), seg(2, 3, "c")])
        n = []
        cancel = lambda: len(n) >= 1
        with self.assertRaises(RuntimeError) as cm:
            engine(m).transcribe("a.wav", n.append, cancel)
        self.assertEqual(str(cm.exception), "취소됨")
        self.assertLess(m.yielded, 3)

    def test_empty_result_returns_empty_list(self):
        prog = []
        self.assertEqual(engine(FakeModel([])).transcribe("a.wav", prog.append, lambda: False), [])
        self.assertEqual(prog[-1], 1.0)

    def test_zero_duration_progress(self):
        prog = []
        engine(FakeModel([seg(0, 1, "a")], duration=0)).transcribe("a.wav", prog.append, lambda: False)
        self.assertEqual(prog, [0.0, 1.0])

    def test_wav_header_length_zero_still_processed(self):
        with tempfile.TemporaryDirectory() as d:
            p = Path(d) / "broken.wav"
            hdr = (b"RIFF" + struct.pack("<I", 0) + b"WAVEfmt " + struct.pack("<IHHIIHH", 16, 1, 1, 16000, 32000, 2, 16)
                   + b"data" + struct.pack("<I", 0))
            p.write_bytes(hdr + b"\x01\x00" * 1600)
            before = p.read_bytes()
            m = FakeModel([seg(0, 0.1, "복구")], duration=0.1)
            out = engine(m).transcribe(str(p), lambda x: None, lambda: False)
            self.assertEqual(out, [Segment(0, 0.1, "복구")])
            self.assertEqual(m.calls[0][0], str(p))
            self.assertEqual(p.read_bytes(), before)

    def test_model_not_downloaded_raises_korean_error(self):
        with tempfile.TemporaryDirectory() as d:
            e = FasterWhisperEngine("tiny", Path(d), "ko", 5)
            with self.assertRaises(RuntimeError) as cm:
                e.transcribe("a.wav", lambda x: None, lambda: False)
            self.assertIn("설정", str(cm.exception))
            self.assertIn("다운로드", str(cm.exception))

    def test_cancel_after_last_segment_still_cancels(self):
        m = FakeModel([seg(0, 1, "a"), seg(1, 2, "b")])
        with self.assertRaises(RuntimeError) as cm:
            engine(m).transcribe("a.wav", lambda x: None, lambda: m.yielded >= 2)
        self.assertEqual(str(cm.exception), "취소됨")

    def _mk(self, cache, rev, complete, mtime):
        d = Path(cache) / "models--Systran--faster-whisper-tiny" / "snapshots" / rev
        d.mkdir(parents=True)
        names = ["model.bin", "config.json", "tokenizer.json", "vocabulary.json"]
        for n in (names if complete else names[:1]):
            (d / n).write_bytes(b"x")
        os.utime(d, (mtime, mtime))
        return d

    def test_partial_newer_snapshot_ignored(self):
        with tempfile.TemporaryDirectory() as c:
            good = self._mk(c, "zzz_old", True, 1000)
            self._mk(c, "aaa_new", False, 2000)
            self.assertEqual(catalog.snapshot_dir("tiny", c), good)
            got = {}

            class FakeWM:
                def __init__(self, path, **kw):
                    got["path"] = path

                def transcribe(self, *a, **k):
                    return iter([]), SimpleNamespace(duration=1.0)
            fake = SimpleNamespace(WhisperModel=FakeWM)
            with mock.patch.dict(sys.modules, {"faster_whisper": fake}), \
                 mock.patch('eardrop_pc.stt.av_compat.configure') as configure:
                FasterWhisperEngine("tiny", Path(c), "ko", 5).transcribe(
                    "a.wav", lambda x: None, lambda: False)
            configure.assert_called_once_with()
            self.assertEqual(got["path"], str(good))

    def test_no_complete_snapshot_none_and_error(self):
        with tempfile.TemporaryDirectory() as c:
            self._mk(c, "r1", False, 1000)
            self.assertIsNone(catalog.snapshot_dir("tiny", c))
            with self.assertRaises(RuntimeError) as cm:
                FasterWhisperEngine("tiny", Path(c), "ko", 5).transcribe(
                    "a.wav", lambda x: None, lambda: False)
            self.assertIn("다운로드", str(cm.exception))


if __name__ == "__main__":
    unittest.main()
