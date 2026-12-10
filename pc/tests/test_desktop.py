"""독립 창의 실행 수명과 다운로드 설정."""
import sys
import types
import unittest
from unittest import mock

from eardrop_pc import app, desktop


class DesktopModeTests(unittest.TestCase):
    def test_frozen_windows_window_closes_server_when_window_closes(self):
        fake = mock.Mock()
        fake.ui_url = 'http://127.0.0.1:1234/'
        with mock.patch.object(app.sys, 'platform', 'win32'), \
             mock.patch.object(app.sys, 'frozen', True, create=True), \
             mock.patch.object(app, 'App', return_value=fake), \
             mock.patch.object(desktop, 'run_window') as window, \
             mock.patch.object(app.webbrowser, 'open') as browser:
            self.assertEqual(app.main([]), 0)
        fake.start.assert_called_once()
        window.assert_called_once_with(fake.ui_url, smoke=False)
        fake.stop.assert_called_once()
        browser.assert_not_called()

    def test_window_error_still_closes_server_and_shows_message(self):
        fake = mock.Mock()
        fake.ui_url = 'http://127.0.0.1:1234/'
        with mock.patch.object(app.sys, 'platform', 'win32'), \
             mock.patch.object(app.sys, 'frozen', True, create=True), \
             mock.patch.object(app, 'App', return_value=fake), \
             mock.patch.object(desktop, 'run_window', side_effect=RuntimeError('secret')), \
             mock.patch.object(desktop, 'ask_browser_fallback', return_value=False) as ask, \
             mock.patch.object(desktop, 'webview2_runtime', return_value='확인 안 됨'):
            self.assertEqual(app.main([]), 1)
        fake.stop.assert_called_once()
        self.assertIn('WebView2', ask.call_args.args[0])
        self.assertNotIn('secret', ask.call_args.args[0])

    def test_window_failure_can_use_browser_until_user_exits(self):
        fake = mock.Mock()
        fake.ui_url = 'http://127.0.0.1:1234/'
        with mock.patch.object(app.sys, 'platform', 'win32'), \
             mock.patch.object(app.sys, 'frozen', True, create=True), \
             mock.patch.object(app, 'App', return_value=fake), \
             mock.patch.object(desktop, 'run_window', side_effect=RuntimeError('secret token')), \
             mock.patch.object(desktop, 'ask_browser_fallback', return_value=True) as ask, \
             mock.patch.object(desktop, 'wait_for_browser_shutdown') as wait, \
             mock.patch.object(app.webbrowser, 'open', return_value=True) as browser:
            self.assertEqual(app.main([]), 0)
        browser.assert_called_once_with(fake.ui_url)
        wait.assert_called_once_with(fake.ui_url)
        fake.stop.assert_called_once()
        self.assertNotIn('secret token', str(ask.call_args))

    def test_fallback_declined_stops_server_without_opening_browser(self):
        fake = mock.Mock()
        with mock.patch.object(app.sys, 'platform', 'win32'), \
             mock.patch.object(app.sys, 'frozen', True, create=True), \
             mock.patch.object(app, 'App', return_value=fake), \
             mock.patch.object(desktop, 'run_window', side_effect=RuntimeError('fail')), \
             mock.patch.object(desktop, 'ask_browser_fallback', return_value=False), \
             mock.patch.object(app.webbrowser, 'open') as browser:
            self.assertEqual(app.main([]), 1)
        browser.assert_not_called()
        fake.stop.assert_called_once()

    def test_fallback_browser_launch_error_stops_server(self):
        fake = mock.Mock()
        fake.ui_url = 'http://127.0.0.1:1234/'
        with mock.patch.object(app.sys, 'platform', 'win32'), \
             mock.patch.object(app.sys, 'frozen', True, create=True), \
             mock.patch.object(app, 'App', return_value=fake), \
             mock.patch.object(desktop, 'run_window', side_effect=RuntimeError('fail')), \
             mock.patch.object(desktop, 'ask_browser_fallback', return_value=True), \
             mock.patch.object(desktop, 'show_error') as show, \
             mock.patch.object(app.webbrowser, 'open', side_effect=OSError('fail')):
            self.assertEqual(app.main([]), 1)
        fake.stop.assert_called_once()
        show.assert_called_once()

    def test_diagnostic_never_contains_exception_message(self):
        with mock.patch.object(desktop, 'webview2_runtime', return_value='확인 안 됨'):
            diag = desktop.diagnostic(RuntimeError('token=secret'))
        self.assertIn('RuntimeError', diag)
        self.assertIn('확인 안 됨', diag)
        self.assertNotIn('secret', diag)

    def test_diagnostic_includes_cause_type_without_messages(self):
        try:
            try:
                raise OSError('private path')
            except OSError as cause:
                raise RuntimeError('secret') from cause
        except RuntimeError as exc:
            with mock.patch.object(desktop, 'webview2_runtime', return_value='확인됨'):
                diag = desktop.diagnostic(exc)
        self.assertIn('RuntimeError → OSError', diag)
        self.assertNotIn('private path', diag)
        self.assertNotIn('secret', diag)

    def test_diagnostic_handles_cycles_and_invalid_numeric_codes(self):
        first, second = RuntimeError('secret'), OSError('private')
        first.__cause__ = second
        second.__cause__ = first
        second.winerror = 'secret-code'
        with mock.patch.object(desktop, 'webview2_runtime', return_value='확인 안 됨'):
            diag = desktop.diagnostic(first)
        self.assertLess(len(diag), 1500)
        self.assertNotIn('secret', diag)
        self.assertNotIn('private', diag)

    def test_runtime_detection_accepts_per_user_install(self):
        import contextlib
        registry = types.SimpleNamespace(HKEY_LOCAL_MACHINE=1, HKEY_CURRENT_USER=2,
                                         KEY_READ=4, KEY_WOW64_32KEY=8)
        def open_key(hive, key, reserved, flags):
            if hive == registry.HKEY_LOCAL_MACHINE:
                raise FileNotFoundError()
            return contextlib.nullcontext('entry')
        registry.OpenKey = open_key
        registry.QueryValueEx = lambda entry, name: ('120.0.1.0', 1)
        with mock.patch.dict(sys.modules, {'winreg': registry}):
            self.assertEqual(desktop.webview2_runtime(), '확인됨')

    def test_runtime_detection_reports_missing_without_claiming_cause(self):
        registry = types.SimpleNamespace(HKEY_LOCAL_MACHINE=1, HKEY_CURRENT_USER=2,
                                         KEY_READ=4, KEY_WOW64_32KEY=8)
        registry.OpenKey = mock.Mock(side_effect=FileNotFoundError())
        with mock.patch.dict(sys.modules, {'winreg': registry}):
            self.assertEqual(desktop.webview2_runtime(), '확인되지 않음')

    def test_duplicate_instance_displays_error(self):
        with mock.patch.object(app.sys, 'platform', 'win32'), \
             mock.patch.object(app.sys, 'frozen', True, create=True), \
             mock.patch.object(app, 'App', side_effect=app.AlreadyRunning('already running')), \
             mock.patch.object(desktop, 'show_error') as show:
            self.assertEqual(app.main([]), 1)
        show.assert_called_once_with('already running')

    def test_smoke_does_not_show_blocking_error_dialog(self):
        fake = mock.Mock()
        with mock.patch.object(app.sys, 'platform', 'win32'), \
             mock.patch.object(app.sys, 'frozen', True, create=True), \
             mock.patch.object(app, 'App', return_value=fake), \
             mock.patch.object(desktop, 'run_window', side_effect=RuntimeError('fail')), \
             mock.patch.object(desktop, 'show_error') as show:
            self.assertEqual(app.main(['--desktop-smoke']), 1)
        fake.stop.assert_called_once()
        show.assert_not_called()


if __name__ == '__main__':
    unittest.main()
