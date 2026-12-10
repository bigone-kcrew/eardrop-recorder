"""Exercise a real WebView2 download on a Windows CI runner."""
import http.server
import subprocess
import sys
import tempfile
import threading
from pathlib import Path


class Handler(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        if self.path == '/':
            data = b'<a id="d" href="/file" download>download</a><script>document.getElementById("d").click()</script>'
            content_type = 'text/html'
        else:
            data = b'eardrop-download-check'
            content_type = 'application/octet-stream'
        self.send_response(200)
        self.send_header('Content-Type', content_type)
        self.send_header('Content-Length', str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def log_message(self, *_):
        pass


with tempfile.TemporaryDirectory() as temp:
    destination = (Path(temp) / 'check.bin').resolve()
    server = http.server.HTTPServer(('127.0.0.1', 0), Handler)
    thread = threading.Thread(target=server.serve_forever, daemon=True)
    thread.start()
    try:
        url = f'http://127.0.0.1:{server.server_address[1]}/'
        result = subprocess.run([sys.argv[1], url, '--smoke-download', str(destination)], timeout=45)
        if result.returncode or destination.read_bytes() != b'eardrop-download-check':
            raise RuntimeError('WebView2 download smoke test failed')
    finally:
        server.shutdown()
        server.server_close()
        thread.join()
