import importlib.util
from pathlib import Path
import sys
import unittest
from unittest import mock

spec = importlib.util.spec_from_file_location('clr_diagnostic', Path(__file__).parents[1] / 'tools' / 'clr_diagnostic.py')
diagnostic = importlib.util.module_from_spec(spec)
spec.loader.exec_module(diagnostic)


class ClrDiagnosticTests(unittest.TestCase):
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
