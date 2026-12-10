import subprocess
import unittest
from unittest import mock

from eardrop_pc import desktop


class RustWindowTests(unittest.TestCase):
    def test_uses_bundled_window_and_passes_actual_port(self):
        with mock.patch.object(desktop.sys, 'executable', r'C:\kit\eardrop-pc.exe'), \
             mock.patch.object(desktop.subprocess, 'run', return_value=mock.Mock(returncode=0)) as run:
            desktop.run_window('http://127.0.0.1:23456/', smoke=True)
        self.assertEqual(run.call_args.args[0][-2:], ['http://127.0.0.1:23456/', '--smoke'])
        self.assertTrue(str(run.call_args.args[0][0]).endswith('eardrop-window.exe'))

    def test_failed_window_is_reported_to_caller(self):
        with mock.patch.object(desktop.subprocess, 'run', return_value=mock.Mock(returncode=1)):
            with self.assertRaises(RuntimeError):
                desktop.run_window('http://127.0.0.1:8765/')
