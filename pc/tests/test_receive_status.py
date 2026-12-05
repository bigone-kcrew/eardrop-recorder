import unittest

from eardrop_pc.ingest import ReceiveStatus


class ReceiveStatusTests(unittest.TestCase):
    def test_progress_timeout_resume_and_complete(self):
        now = [100.0]
        s = ReceiveStatus(clock=lambda: now[0], timeout=30)
        self.assertEqual(s.snapshot(), [])
        s.start('a', 'personal', 100, 0, False)
        s.progress('a', 25)
        self.assertEqual((s.snapshot()[0]['state'], s.snapshot()[0]['received']), ('receiving', 25))
        now[0] += 31
        self.assertEqual(s.snapshot()[0]['state'], 'interrupted')
        s.start('a', 'personal', 100, 25, False)
        self.assertEqual(s.snapshot()[0]['state'], 'receiving')
        s.finish('a', True)
        self.assertEqual(s.snapshot()[0]['state'], 'done')

    def test_unknown_upload_does_not_create_status(self):
        s = ReceiveStatus()
        s.progress('unknown', 10)
        s.finish('unknown', False)
        self.assertEqual(s.snapshot(), [])

import hashlib
import json
from unittest.mock import patch
from tests.test_tls_http import ServerCase


class ReceiveHttpTests(ServerCase):
    def test_authenticated_upload_and_interruption(self):
        now = [100.0]
        self.ing.receive_status = ReceiveStatus(clock=lambda: now[0], timeout=30)
        data = b'voice-data'
        digest = hashlib.sha256(data).hexdigest()
        meta = json.dumps({'recording_id': 'test', 'sha256': digest, 'total_bytes': len(data)}).encode()
        code, _ = self.call('POST', '/ingest/personal/start', meta, token='wrong')
        self.assertEqual(code, 401)
        self.assertEqual(self.ing.receive_status.snapshot(), [])
        code, _ = self.call('POST', '/ingest/personal/start', b'{}')
        self.assertEqual(code, 400)
        self.assertEqual(self.ing.receive_status.snapshot(), [])
        code, body = self.call('POST', '/ingest/personal/start', meta)
        self.assertEqual(code, 200)
        uid = json.loads(body)['upload_id']
        code, _ = self.call('PUT', f'/ingest/personal/{uid}?offset=0', data[:5], token='wrong')
        self.assertEqual(code, 401)
        self.assertEqual(self.ing.receive_status.snapshot()[0]['received'], 0)
        code, _ = self.call('PUT', f'/ingest/personal/{uid}?offset=0', data[:5])
        self.assertEqual(code, 200)
        self.assertEqual(self.ing.receive_status.snapshot()[0]['received'], 5)
        now[0] += 31
        self.assertEqual(self.ing.receive_status.snapshot()[0]['state'], 'interrupted')
        code, _ = self.call('PUT', f'/ingest/personal/{uid}?offset=5', data[5:])
        self.assertEqual(code, 200)
        self.assertEqual(self.ing.receive_status.snapshot()[0]['state'], 'receiving')
        code, _ = self.call('POST', f'/ingest/personal/{uid}/finish', json.dumps({'sha256': digest}).encode())
        self.assertEqual(code, 200)
        self.assertEqual(self.ing.receive_status.snapshot()[0]['state'], 'done')
        self.assertNotIn(self.tok, repr(self.ing.receive_status.snapshot()))

    def test_status_failure_does_not_fail_upload(self):
        digest = hashlib.sha256(b'x').hexdigest()
        meta = json.dumps({'recording_id': 'test', 'sha256': digest, 'total_bytes': 1}).encode()
        with patch.object(self.ing.receive_status, 'start', side_effect=RuntimeError('test')):
            code, body = self.call('POST', '/ingest/personal/start', meta)
        self.assertEqual(code, 200)
        uid = json.loads(body)['upload_id']
        self.assertEqual(self.call('PUT', f'/ingest/personal/{uid}?offset=0', b'x')[0], 200)
        self.assertEqual(self.call('POST', f'/ingest/personal/{uid}/finish', json.dumps({'sha256': digest}).encode())[0], 200)

    def test_ui_poll_returns_current_status(self):
        import http.client
        import threading
        from eardrop_pc.settings import Settings
        from eardrop_pc.ui.server import UiDeps, make_ui_server
        from tests.test_ui import FakeWorker
        s = Settings()
        deps = UiDeps(library=self.lib, get_settings=lambda: s, set_settings=lambda _: None,
                      tokens=self.tokens, worker=FakeWorker(), data_dir=self.tmp, fingerprint='',
                      models_dir=self.tmp / 'models', receive_status=self.ing.receive_status.snapshot)
        ui = make_ui_server(deps, port=0)
        thread = threading.Thread(target=ui.serve_forever, daemon=True)
        thread.start()
        self.addCleanup(thread.join, 5)
        self.addCleanup(ui.server_close)
        self.addCleanup(ui.shutdown)
        def get(path):
            c = http.client.HTTPConnection('127.0.0.1', ui.server_address[1], timeout=3)
            c.request('GET', path)
            r = c.getresponse()
            body = r.read()
            c.close()
            self.assertEqual(r.status, 200)
            return body
        self.assertIn(b'id="receive-status"', get('/'))
        self.assertEqual(json.loads(get('/status'))['receive'], [])
        self.ing.receive_status.start('id', 'personal', 20, 5, False)
        row = json.loads(get('/status'))['receive'][0]
        self.assertEqual((row['state'], row['received'], row['total']), ('receiving', 5, 20))
        self.assertIn(b'if (busy || rs)', get('/static/app.js'))


class ReceivePollingTests(unittest.TestCase):
    def test_poll_updates_and_refreshes_list_on_completion(self):
        import shutil
        import subprocess
        from pathlib import Path
        node = shutil.which('node')
        if not node:
            self.skipTest('node unavailable')
        script = r'''
const fs = require('fs'), vm = require('vm');
let calls = 0, reloads = 0;
const el = {textContent: ''};
global.document = {
  querySelector: s => s === '[data-poll]' ? {} : null,
  getElementById: s => s === 'receive-status' ? el : null,
  querySelectorAll: () => []
};
global.location = {reload: () => { reloads++; }};
global.fetch = () => Promise.resolve({json: () => Promise.resolve({running:false, receive:[{
  mode:'personal', state: ++calls === 1 ? 'receiving' : 'done', received:3, total:3
}]})});
global.setTimeout = fn => { setImmediate(fn); return 1; };
global.clearTimeout = () => {};
vm.runInThisContext(fs.readFileSync(process.argv[1], 'utf8'));
setTimeout(() => {}, 0);
setImmediate(() => setImmediate(() => {
  if (reloads !== 1 || calls !== 2 || !el.textContent.includes('수신 중')) process.exit(1);
}));
'''
        js = Path(__file__).resolve().parents[1] / 'eardrop_pc/ui/app.js'
        subprocess.run([node, '-e', script, str(js)], check=True, timeout=5)
