import ast
import struct
import unittest
from pathlib import Path

PC = Path(__file__).resolve().parents[1]


class Packaging(unittest.TestCase):
    def test_audio_diagnostic_uses_real_decoder_without_starting_server(self):
        import contextlib
        import io
        import sys
        from types import ModuleType
        from unittest.mock import patch
        from eardrop_pc import app
        pkg, audio = ModuleType('faster_whisper'), ModuleType('faster_whisper.audio')
        audio.decode_audio = lambda path: [0.0, 0.5] if path == 'demo.wav' else []
        with patch.dict(sys.modules, {'faster_whisper': pkg, 'faster_whisper.audio': audio}), \
             patch('eardrop_pc.stt.av_compat.configure'), \
             patch.object(app, 'App', side_effect=AssertionError('must not start server')), \
             contextlib.redirect_stdout(io.StringIO()):
            self.assertEqual(app.main(['--check-audio', 'demo.wav']), 0)

    def test_launcher_uses_absolute_import_and_guard(self):
        tree = ast.parse((PC / "run_eardrop.py").read_text(encoding="utf-8"))
        imps = [n for n in tree.body if isinstance(n, ast.ImportFrom)]
        self.assertTrue(any(n.module == "eardrop_pc.app" and n.level == 0
                            and [a.name for a in n.names] == ["main"] for n in imps))
        guard = [n for n in tree.body if isinstance(n, ast.If)]
        self.assertEqual(len(guard), 1)  # main() 은 __main__ 일 때만 실행

    def test_launcher_import_does_not_run(self):
        import runpy
        ns = runpy.run_path(str(PC / "run_eardrop.py"), run_name="not_main")
        self.assertTrue(callable(ns["main"]))

    def test_ico_has_four_png_sizes(self):
        d = (PC / "assets" / "eardrop.ico").read_bytes()
        self.assertEqual(struct.unpack("<HHH", d[:6]), (0, 1, 4))
        sizes = [d[6 + 16 * i] or 256 for i in range(4)]
        self.assertEqual(sizes, [16, 32, 48, 256])
        for i in range(4):
            ln, off = struct.unpack("<II", d[6 + 16 * i + 8:6 + 16 * i + 16])
            self.assertEqual(d[off:off + 8], b"\x89PNG\r\n\x1a\n")

    def test_spec_references_existing_files(self):
        spec = (PC / "eardrop-pc.spec").read_text(encoding="utf-8")
        for rel in ("run_eardrop.py", "assets/eardrop.ico", "dist_files/읽어보세요.txt",
                    "dist_files/사용설명서.html", "eardrop_pc/ui/style.css", "eardrop_pc/ui/app.js", "eardrop_pc/ui/device.js"):
            self.assertIn(rel, spec)
            self.assertTrue((PC / rel).is_file(), rel)


if __name__ == "__main__":
    unittest.main()
