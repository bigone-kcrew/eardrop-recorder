"""녹음기 업로드 HTTP(S) 어댑터. 검증·저장은 Ingest 가 하고, 여기서는 URL·본문·JSON 만 다룬다."""
import json
import logging
import re
import socket
import ssl
import sys
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import parse_qs, urlparse

from .ingest import MAX_CHUNK

REQUEST_TIMEOUT = 30  # 초. 아무것도 보내지 않는 연결이 스레드를 붙잡지 못하게 한다(TLS 핸드셰이크 포함)
MAX_JSON = 1024 * 1024  # start/finish 본문 상한


class _BadLength(Exception):
    pass


def make_server(host, port, ingest, ctx, timeout=REQUEST_TIMEOUT):
    req_timeout = timeout

    class Handler(BaseHTTPRequestHandler):
        timeout = req_timeout

        def log_message(self, *a):  # 토큰이 로그에 남지 않게 한다
            pass

        def reply(self, code, obj):
            body = json.dumps(obj, ensure_ascii=False).encode("utf-8")
            self.send_response(code)
            self.send_header("Content-Type", "application/json; charset=utf-8")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)

        def token(self):
            h = self.headers.get("Authorization", "")
            return h[7:] if h.startswith("Bearer ") else ""

        def admit(self, mode, cap):
            """본문을 읽기 전에 인증과 크기를 확인한다. 통과하면 본문 길이, 아니면 답하고 None.
            거절할 때는 본문을 읽지 않고 연결을 닫는다(토큰 없는 대용량 요청이 메모리·시간을 쓰지 못하게)."""
            err = ingest.check(mode, self.token())
            if err is None:
                try:
                    n = int(self.headers.get("Content-Length") or 0)
                except ValueError:
                    raise _BadLength() from None
                if n < 0:
                    raise _BadLength()
                if n < cap:
                    return n
                err = 413, {"error": "too_large"}
            self.close_connection = True
            self.reply(*err)
            return None

        def read_exact(self, n):
            data = bytearray()
            while len(data) < n:
                chunk = self.rfile.read(min(n - len(data), 65536))
                if not chunk:
                    break
                data += chunk
            return bytes(data)

        def handle_any(self, method):
            try:
                self.route(method)
            except _BadLength:
                self.reply(400, {"error": "bad_content_length"})

        def do_POST(self):
            self.handle_any("POST")

        def do_PUT(self):
            self.handle_any("PUT")

        def route(self, method):
            u = urlparse(self.path)
            if method == "POST":
                m = re.fullmatch(r"/ingest/([^/]+)/start", u.path)
                if m:
                    return self.do_start(m.group(1))
                m = re.fullmatch(r"/ingest/([^/]+)/([^/]+)/finish", u.path)
                if m:
                    return self.do_finish(m.group(1), m.group(2))
            else:
                m = re.fullmatch(r"/ingest/([^/]+)/([^/]+)", u.path)
                if m:
                    return self.do_put(m.group(1), m.group(2), parse_qs(u.query))
            self.reply(404, {"error": "not_found"})

        @staticmethod
        def parse_json(raw):
            try:
                return json.loads(raw) if raw is not None else None
            except ValueError:
                return None

        @staticmethod
        def observe(method, *args):
            # Status is diagnostic: a display failure must not break accepted uploads.
            try:
                getattr(ingest.receive_status, method)(*args)
            except Exception:
                logging.getLogger("eardrop_pc").exception("수신 상태 표시를 갱신하지 못했습니다")

        def do_start(self, mode):
            n = self.admit(mode, MAX_JSON)
            if n is None:
                return
            doc = self.parse_json(self.read_exact(n))
            code, body = ingest.start(mode, self.token(), doc)
            if code == 200:
                self.observe("start", body["upload_id"], mode, int(doc["total_bytes"]), body["offset"], body["done"])
            self.reply(code, body)

        def do_finish(self, mode, uid):
            n = self.admit(mode, MAX_JSON)
            if n is None:
                return
            doc = self.parse_json(self.read_exact(n))
            sha = doc.get("sha256") if isinstance(doc, dict) else None
            code, body = ingest.finish(mode, self.token(), uid, sha)
            if code in (200, 422):
                self.observe("finish", uid, code == 200)
            self.reply(code, body)

        def do_put(self, mode, uid, q):
            n = self.admit(mode, MAX_CHUNK)
            if n is None:
                return
            raw = self.read_exact(n)
            try:
                off = int(q.get("offset", ["-1"])[0])
            except ValueError:
                off = -1
            code, body = ingest.put(mode, self.token(), uid, off, raw)
            if code == 200:
                self.observe("progress", uid, body["received"])
            self.reply(code, body)

    class Server(ThreadingHTTPServer):
        daemon_threads = True
        # 리눅스·맥: 재시작 직후 TIME_WAIT 때문에 포트를 못 여는 일을 막는다.
        # 윈도우의 SO_REUSEADDR 는 두 번째 실행이 같은 포트를 또 열게 하므로 끄고, 배타적 사용을 요청한다.
        allow_reuse_address = sys.platform != "win32"

        def server_bind(self):
            excl = getattr(socket, "SO_EXCLUSIVEADDRUSE", None)
            if sys.platform == "win32" and excl is not None:
                self.socket.setsockopt(socket.SOL_SOCKET, excl, 1)
            super().server_bind()

    srv = Server((host, port), Handler)
    if ctx is not None:
        # 핸드셰이크는 요청 처리 스레드에서 하게 해, 느린 클라이언트가 accept 를 막지 못하게 한다
        srv.socket = ctx.wrap_socket(srv.socket, server_side=True, do_handshake_on_connect=False)
    return srv
