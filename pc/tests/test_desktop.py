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
             mock.patch.object(desktop, 'show_error') as show:
            self.assertEqual(app.main([]), 1)
        fake.stop.assert_called_once()
        self.assertIn('WebView2', show.call_args.args[0])
        self.assertNotIn('secret', show.call_args.args[0])

    def test_duplicate_instance_displays_error(self):
        with mock.patch.object(app.sys, 'platform', 'win32'), \
             mock.patch.object(app.sys, 'frozen', True, create=True), \
             mock.patch.object(app, 'App', side_effect=app.AlreadyRunning('already running')), \
             mock.patch.object(desktop, 'show_error') as show:
            self.assertEqual(app.main([]), 1)
        show.assert_called_once_with('already running')

    def test_webview_downloads_and_modern_renderer(self):
        module = types.SimpleNamespace(settings={}, create_window=mock.Mock(), start=mock.Mock())
        with mock.patch.dict(sys.modules, {'webview': module}):
            desktop.run_window('http://127.0.0.1:1234/')
        self.assertTrue(module.settings['ALLOW_DOWNLOADS'])
        self.assertEqual(module.create_window.call_args.args[1], 'http://127.0.0.1:1234/')
        module.start.assert_called_once_with(gui='edgechromium')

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
