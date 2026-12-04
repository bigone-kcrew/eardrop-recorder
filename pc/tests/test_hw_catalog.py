import builtins
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from eardrop_pc import hw
from eardrop_pc.stt import catalog


def info(cores=4, ram=8.0, avx2=True, disk=6.0):
    return hw.HwInfo(cores=cores, ram_gb=ram, avx2=avx2, free_disk_gb=disk)


class HwTest(unittest.TestCase):
    def test_recommend_by_spec(self):
        self.assertEqual(hw.recommend(info(cores=8, ram=16)), "large-v3")
        self.assertEqual(hw.recommend(info(cores=4, ram=8)), "medium")
        self.assertEqual(hw.recommend(info(cores=2, ram=32)), "small")
        self.assertEqual(hw.recommend(info(cores=16, ram=6.9)), "small")

    def test_ram_tolerance(self):
        self.assertEqual(hw.problems(info(ram=7.4)), [])
        self.assertEqual(hw.recommend(info(cores=4, ram=7.4)), "medium")
        self.assertEqual(hw.recommend(info(cores=8, ram=15.4)), "large-v3")
        self.assertEqual(hw.recommend(info(cores=6, ram=16)), "medium")
        self.assertEqual(hw.recommend(info(cores=4, ram=32)), "medium")
        self.assertEqual(hw.recommend(info(cores=8, ram=6.2)), "small")
        p = hw.problems(info(ram=6.2))
        self.assertEqual(len(p), 1)
        self.assertIn("6.2", p[0])

    def test_problems_text_lists_each_shortfall(self):
        self.assertEqual(hw.problems(info(avx2=None)), [])
        p = hw.problems(info(cores=2, ram=4, avx2=False, disk=1))
        self.assertEqual(len(p), 4)
        self.assertTrue(any("코어" in s and "2" in s and "4" in s for s in p))
        self.assertTrue(any("RAM" in s and "8" in s for s in p))
        self.assertTrue(any("디스크" in s and "6" in s for s in p))
        self.assertTrue(any("AVX2" in s for s in p))

    def test_probe_never_raises(self):
        with tempfile.TemporaryDirectory() as d:
            with mock.patch.object(hw, "_read_ram_gb", side_effect=OSError), \
                 mock.patch.object(hw, "_read_avx2", side_effect=OSError):
                r = hw.probe(Path(d) / "no" / "such")
        self.assertIsNone(r.avx2)
        self.assertGreater(r.free_disk_gb, 0)


class CatalogTest(unittest.TestCase):
    def test_catalog_ids_unique_and_have_labels(self):
        ids = [m.id for m in catalog.MODELS]
        self.assertEqual(ids, ["tiny", "base", "small", "medium", "large-v3", "large-v3-turbo"])
        self.assertEqual(len(set(ids)), len(ids))
        for m in catalog.MODELS:
            self.assertTrue(m.label)
            self.assertGreater(m.size_mb, 0)

    def test_download_without_dependency_raises_korean_message(self):
        real = builtins.__import__

        def fake(name, *a, **k):
            if name.startswith("huggingface_hub"):
                raise ImportError(name)
            return real(name, *a, **k)

        with mock.patch("builtins.__import__", fake):
            with self.assertRaises(RuntimeError) as cm:
                catalog.download("tiny", Path("x"), lambda f: None)
        self.assertRegex(str(cm.exception), "[가-힣]")

    def test_is_downloaded_missing_cache_dir(self):
        self.assertFalse(catalog.is_downloaded("tiny", Path("/nonexistent/zzz")))
        with tempfile.TemporaryDirectory() as d:
            snap = Path(d) / "models--Systran--faster-whisper-tiny" / "snapshots" / "abc"
            snap.mkdir(parents=True)
            self.assertFalse(catalog.is_downloaded("tiny", Path(d)))
            (snap / "model.bin").write_bytes(b"x")
            self.assertFalse(catalog.is_downloaded("tiny", Path(d)))
            for n in ("config.json", "tokenizer.json", "vocabulary.txt"):
                (snap / n).write_bytes(b"x")
            self.assertTrue(catalog.is_downloaded("tiny", Path(d)))


if __name__ == "__main__":
    unittest.main()
