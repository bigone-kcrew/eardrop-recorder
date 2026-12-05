import sys
import types
import unittest
from unittest.mock import patch

from eardrop_pc.stt import av_compat


class PyAvCompatibility(unittest.TestCase):
    def test_new_av_removes_only_obsolete_keyword_and_preserves_other_arguments(self):
        calls = []
        original = types.SimpleNamespace(__version__='19.0.2', audio=object(), error=object())
        original.open = lambda *args, **kwargs: calls.append((args, kwargs)) or 'result'
        audio = types.SimpleNamespace(av=original)
        av_compat._configure_audio(audio, original)
        proxy = audio.av
        self.assertEqual(proxy.open('file.wav', mode='r', metadata_errors='ignore', format='wav', timeout=7), 'result')
        self.assertEqual(calls, [(('file.wav',), {'mode':'r','format':'wav','timeout':7})])
        self.assertIs(proxy.audio, original.audio)
        self.assertIs(proxy.error, original.error)
        with self.assertRaises(TypeError):
            proxy.open('file', metadata_errors='strict')
        self.assertIs(audio.av, proxy)
        self.assertIsNot(original.open, proxy.open)

    def test_old_av_is_unchanged_and_new_av_configuration_is_idempotent(self):
        old = types.SimpleNamespace(__version__='18.1.1', open=lambda **kw: kw)
        audio = types.SimpleNamespace(av=old)
        av_compat._configure_audio(audio, old)
        self.assertIs(audio.av, old)
        self.assertEqual(audio.av.open(metadata_errors='ignore'), {'metadata_errors':'ignore'})
        new = types.SimpleNamespace(__version__='19.0.2', open=lambda **kw: kw)
        av_compat._configure_audio(audio, new)
        proxy = audio.av
        av_compat._configure_audio(audio, new)
        self.assertIs(audio.av, proxy)
        self.assertEqual(proxy.open(format='wav',metadata_errors='ignore'), {'format':'wav'})

    def test_configure_imports_modules_and_never_mutates_global_av(self):
        av = types.ModuleType('av'); av.__version__='19.0.2'; av.open=lambda *a,**kw: kw
        original = av.open
        package=types.ModuleType('faster_whisper'); package.__path__=[]
        audio=types.ModuleType('faster_whisper.audio'); audio.av=av
        with patch.dict(sys.modules, {'av':av,'faster_whisper':package,'faster_whisper.audio':audio}):
            av_compat.configure(); av_compat.configure()
            self.assertIs(av.open, original)
            self.assertEqual(audio.av.open('x', mode='r', metadata_errors='ignore'), {'mode':'r'})


if __name__ == '__main__': unittest.main()
