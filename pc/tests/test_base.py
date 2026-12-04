import json
import os
import tempfile
import unittest
from pathlib import Path

from eardrop_pc import paths, settings, tokens


class SettingsTests(unittest.TestCase):
    def test_settings_roundtrip_and_unknown_keys(self):
        with tempfile.TemporaryDirectory() as d:
            p = Path(d) / "settings.json"
            s = settings.Settings(output_dir="C:\\회의", beam=3, auto_process=True)
            settings.save(s, p)
            self.assertEqual(settings.load(p), s)
            data = json.loads(p.read_text(encoding="utf-8"))
            data["mystery"] = 1
            p.write_text(json.dumps(data), encoding="utf-8")
            self.assertEqual(settings.load(p), s)
            self.assertEqual([f.name for f in Path(d).iterdir()], ["settings.json"])

    def test_settings_corrupt_file_gives_defaults(self):
        with tempfile.TemporaryDirectory() as d:
            p = Path(d) / "settings.json"
            self.assertEqual(settings.load(p), settings.Settings())
            p.write_text("{깨진", encoding="utf-8")
            self.assertEqual(settings.load(p), settings.Settings())


class TokenTests(unittest.TestCase):
    def test_token_create_verify_revoke(self):
        with tempfile.TemporaryDirectory() as d:
            p = Path(d) / "tokens.json"
            st = tokens.TokenStore(p)
            tok = st.create("personal", "내 녹음기")
            self.assertNotIn(tok, p.read_text(encoding="utf-8"))
            self.assertEqual(st.verify(tok), "personal")
            self.assertIsNone(st.verify(tok + "x"))
            self.assertIsNone(st.verify(""))
            listed = st.list()
            self.assertEqual(len(listed), 1)
            self.assertEqual(set(listed[0]), {"label", "mode", "created"})
            self.assertTrue(st.revoke("내 녹음기"))
            self.assertIsNone(st.verify(tok))
            self.assertFalse(st.revoke("내 녹음기"))
            # persisted across instances
            tok2 = st.create("meeting", "a")
            self.assertEqual(tokens.TokenStore(p).verify(tok2), "meeting")

    def test_token_mode_is_bound(self):
        with tempfile.TemporaryDirectory() as d:
            st = tokens.TokenStore(Path(d) / "t.json")
            a = st.create("personal", "a")
            b = st.create("meeting", "b")
            self.assertEqual(st.verify(a), "personal")
            self.assertEqual(st.verify(b), "meeting")
            with self.assertRaises(ValueError):
                st.create("other", "c")


class PathsTests(unittest.TestCase):
    def test_data_dir_env_override(self):
        with tempfile.TemporaryDirectory() as d:
            target = Path(d) / "x" / "y"
            old = os.environ.get("EARDROP_DATA")
            os.environ["EARDROP_DATA"] = str(target)
            try:
                self.assertEqual(paths.data_dir(), target)
                self.assertTrue(target.is_dir())
            finally:
                if old is None:
                    del os.environ["EARDROP_DATA"]
                else:
                    os.environ["EARDROP_DATA"] = old


if __name__ == "__main__":
    unittest.main()
