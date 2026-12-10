import importlib.util
from pathlib import Path
import sys
import unittest
from unittest import mock

spec = importlib.util.spec_from_file_location('clr_diagnostic', Path(__file__).parents[1] / 'tools' / 'clr_diagnostic.py')
diagnostic = importlib.util.module_from_spec(spec)
spec.loader.exec_module(diagnostic)


class ClrDiagnosticTests(unittest.TestCase):
    def test_shows_only_allowlisted_failure_location_and_category(self):
        source = "def initialize():\n    raise RuntimeError('Failed to resolve Python.Runtime.Loader.Initialize from C:/Users/private/token')\ninitialize()"
        try:
            exec(compile(source, '/private/path/netfx.py', 'exec'), {'__name__': 'clr_loader.netfx'})
        except RuntimeError as error:
            result = diagnostic.describe_exception(error)
        self.assertIn('clr_loader.netfx.initialize:2', result)
        self.assertIn('managed_function', result)
        self.assertNotIn('private', result)
        self.assertNotIn('token', result)
        self.assertNotIn('/private/path', result)

    def test_does_not_expose_untrusted_modules_or_function_names(self):
        try:
            exec(compile('def private_token():\n    raise RuntimeError("private secret")\nprivate_token()', '/secret/path.py', 'exec'), {'__name__': 'private_module'})
        except RuntimeError as error:
            result = diagnostic.describe_exception(error)
        for secret in ('private_module', 'private_token', '/secret', 'private secret'):
            self.assertNotIn(secret, result)

    def test_runtime_selection_reports_only_known_values(self):
        with mock.patch.dict('os.environ', {'PYTHONNET_RUNTIME': 'coreclr', 'PYTHONNET_CORECLR_RUNTIME_CONFIG': 'private-path'}, clear=True):
            result = diagnostic.runtime_configuration()
        self.assertIn('coreclr', result)
        self.assertIn('설정됨', result)
        self.assertNotIn('private-path', result)
        with mock.patch.dict('os.environ', {'PYTHONNET_RUNTIME': 'private-value'}, clear=True):
            result = diagnostic.runtime_configuration()
        self.assertNotIn('private-value', result)
        self.assertIn('기타', result)

    def test_failure_shows_only_types_and_numeric_codes(self):
        try:
            try:
                error = OSError(2, 'private token', '/secret/file')
                error.winerror = 126
                raise error
            except OSError as inner:
                raise RuntimeError('password') from inner
        except RuntimeError as error:
            result = diagnostic.describe_exception(error)
        self.assertIn('RuntimeError', result)
        self.assertIn('FileNotFoundError', result)
        self.assertIn('winerror=126', result)
        for secret in ('password', 'private', '/secret/file'):
            self.assertNotIn(secret, result)

    def test_handles_cycles_and_ignores_non_numeric_codes(self):
        first, second = RuntimeError('secret'), OSError('secret')
        first.__cause__, second.__cause__ = second, first
        second.winerror = 'secret'
        result = diagnostic.describe_exception(first)
        self.assertNotIn('secret', result)
        self.assertLess(len(result), 300)

    def test_import_success_and_failure(self):
        with mock.patch.dict(sys.modules, {'clr': object()}):
            self.assertIn('성공', diagnostic.check_clr())
        with mock.patch.dict(sys.modules, {'clr': None}):
            self.assertIn('ModuleNotFoundError', diagnostic.check_clr())
