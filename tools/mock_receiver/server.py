#!/usr/bin/env python3
"""녹음기 업로드 모의 수신기. 서버 수신 API 명세(docs/server-api.md)를 로컬에서 흉내 낸다.

사용: python3 tools/mock_receiver/server.py --port 8080 --token-personal T1 --token-meeting T2 --out ./received
표준 라이브러리만 사용한다. 개발 시험용이며 평문 http다(기기는 -DRECORDER_DEV_HTTP 빌드에서만 접속).
"""
import argparse
import hashlib
import json
import os
import re
import shutil
import threading
import uuid
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import parse_qs, urlparse

MAX_CHUNK = 10 * 1024 * 1024  # 이 크기 이상의 본문은 413
MAX_JSON = 1024 * 1024  # start/finish 본문 상한(이상이면 413, eardrop-pc 와 같음)


class State:
    def __init__(self, tokens, out_dir):
        self.tokens = tokens
        self.out_dir = out_dir
        self.lock = threading.Lock()
        self.uploads = {}  # upload_id -> dict
        self.by_rid = {}  # (mode, recording_id) -> upload_id
        os.makedirs(os.path.join(out_dir, ".partial"), exist_ok=True)


class BadRequest(Exception):
    pass


def make_server(host, port, tokens, out_dir):
    state = State(tokens, out_dir)

    class Handler(BaseHTTPRequestHandler):
        def log_message(self, *a):
            pass

        # ---- 공통 ----
        def reply(self, code, obj=None):
            body = json.dumps(obj if obj is not None else {}).encode()
            self.send_response(code)
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)

        def read_body(self):
            try:
                n = int(self.headers.get("Content-Length") or 0)
            except ValueError:
                n = -1
            if n < 0:
                raise BadRequest()
            data = bytearray()
            left = n
            while left > 0:
                chunk = self.rfile.read(min(left, 65536))
                if not chunk:
                    break
                if len(data) < MAX_CHUNK:
                    data += chunk
                left -= len(chunk)
            return n, bytes(data)

        def authorized(self, mode):
            h = self.headers.get("Authorization", "")
            tok = h[7:] if h.startswith("Bearer ") else ""
            owner = next((m for m, t in state.tokens.items() if t and t == tok), None)
            if owner is None:
                self.reply(401, {"error": "unauthorized"})
                return False
            if owner != mode:
                self.reply(403, {"error": "forbidden"})
                return False
            return True

        # ---- 라우팅 ----
        def do_POST(self):
            try:
                self._post()
            except BadRequest:
                self.reply(400, {"error": "bad_content_length"})

        def do_PUT(self):
            try:
                self._put()
            except BadRequest:
                self.reply(400, {"error": "bad_content_length"})

        def _post(self):
            path = urlparse(self.path).path
            m = re.fullmatch(r"/ingest/(personal|meeting)/start", path)
            if m:
                return self.start_upload(m.group(1))
            m = re.fullmatch(r"/ingest/(personal|meeting)/([^/]+)/finish", path)
            if m:
                return self.finish_upload(m.group(1), m.group(2))
            self.reply(404, {"error": "not_found"})

        def _put(self):
            u = urlparse(self.path)
            m = re.fullmatch(r"/ingest/(personal|meeting)/([^/]+)", u.path)
            if not m:
                return self.reply(404, {"error": "not_found"})
            self.put_chunk(m.group(1), m.group(2), parse_qs(u.query))

        # ---- 동작 ----
        @staticmethod
        def discard(uid, up):
            """끝나지 않은 업로드를 버린다(state.lock 을 잡은 채로 부른다)."""
            state.uploads.pop(uid, None)
            state.by_rid.pop((up["mode"], up["rid"]), None)
            try:
                os.remove(up["part"])
            except OSError:
                pass

        def start_upload(self, mode):
            if not self.authorized(mode):
                self.read_body()
                return
            n, raw = self.read_body()
            if n >= MAX_JSON:
                return self.reply(413, {"error": "too_large"})
            try:
                meta = json.loads(raw)
                rid, sha, total = meta["recording_id"], meta["sha256"], int(meta["total_bytes"])
            except (ValueError, KeyError, TypeError):
                return self.reply(400, {"error": "bad_meta"})
            # 파일 이름과 해시 키로 쓰이므로 형식을 엄격히 확인한다(경로 이탈·비정상 타입 차단)
            if (not isinstance(rid, str) or not re.fullmatch(r"[0-9A-Za-z_-]{1,64}", rid) or not isinstance(sha, str)
                    or not re.fullmatch(r"[0-9a-fA-F]{64}", sha) or total < 0 or isinstance(meta["total_bytes"], (list, dict))):
                return self.reply(400, {"error": "bad_meta"})
            sha = sha.lower()
            with state.lock:
                uid = state.by_rid.get((mode, rid))
                if uid:
                    up = state.uploads[uid]
                    if up["sha256"] != sha:
                        return self.reply(409, {"error": "id_conflict"})
                    return self.reply(200, {"upload_id": uid, "offset": up["received"], "done": up["done"]})
                uid = uuid.uuid4().hex
                part = os.path.join(state.out_dir, ".partial", uid + ".part")
                open(part, "wb").close()
                state.uploads[uid] = {"mode": mode, "rid": rid, "sha256": sha, "total": total, "received": 0, "done": False, "part": part, "meta": meta}
                state.by_rid[(mode, rid)] = uid
                self.reply(200, {"upload_id": uid, "offset": 0, "done": False})

        def put_chunk(self, mode, uid, q):
            if not self.authorized(mode):
                self.read_body()
                return
            n, body = self.read_body()
            if n >= MAX_CHUNK:
                return self.reply(413, {"error": "too_large"})
            with state.lock:
                up = state.uploads.get(uid)
                if up is None or up["mode"] != mode:
                    return self.reply(410, {"error": "gone"})
                if up["done"]:
                    return self.reply(200, {"received": up["total"]})
                try:
                    off = int(q.get("offset", ["-1"])[0])
                except ValueError:
                    off = -1
                if off == up["received"]:
                    if up["received"] + n > up["total"]:
                        return self.reply(400, {"error": "beyond_total"})
                    with open(up["part"], "ab") as f:
                        f.write(body)
                    up["received"] += n
                    return self.reply(200, {"received": up["received"]})
                if 0 <= off and off + n <= up["received"]:
                    return self.reply(200, {"received": up["received"]})  # 이미 받은 조각
                self.reply(409, {"offset": up["received"]})

        def finish_upload(self, mode, uid):
            if not self.authorized(mode):
                self.read_body()
                return
            n, raw = self.read_body()
            if n >= MAX_JSON:
                return self.reply(413, {"error": "too_large"})
            try:
                sha = json.loads(raw)["sha256"]
            except (ValueError, KeyError, TypeError):
                return self.reply(400, {"error": "bad_body"})
            if not isinstance(sha, str):
                return self.reply(400, {"error": "bad_body"})
            sha = sha.lower()  # 명세: 대소문자 무시 비교
            with state.lock:
                up = state.uploads.get(uid)
                if up is None or up["mode"] != mode:
                    return self.reply(410, {"error": "gone"})
                if sha != up["sha256"]:
                    if not up["done"]:
                        self.discard(uid, up)
                    return self.reply(422, {"error": "sha256_mismatch"})  # 명세 2절: 완료 여부와 상관없이 422
                if up["done"]:
                    return self.reply(200, {"ok": True})
                if up["received"] != up["total"]:
                    return self.reply(409, {"offset": up["received"]})
                h = hashlib.sha256()
                with open(up["part"], "rb") as f:
                    for blk in iter(lambda: f.read(1 << 20), b""):
                        h.update(blk)
                if h.hexdigest() != sha or sha != up["sha256"]:
                    self.discard(uid, up)  # 받은 내용이 틀렸다: 다음 start 가 0 부터 다시 받게 한다
                    return self.reply(422, {"error": "sha256_mismatch"})
                dst_dir = os.path.join(state.out_dir, mode)
                os.makedirs(dst_dir, exist_ok=True)
                with open(os.path.join(dst_dir, up["rid"] + ".json"), "w") as f:  # 메타를 먼저, 음성은 마지막에(중간 실패 시 재시도 가능)
                    json.dump(up["meta"], f, ensure_ascii=False)
                shutil.move(up["part"], os.path.join(dst_dir, up["rid"] + ".wav"))
                up["done"] = True
                self.reply(200, {"ok": True})

    httpd = ThreadingHTTPServer((host, port), Handler)
    return httpd


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--host", default="0.0.0.0")
    ap.add_argument("--port", type=int, default=8080)
    ap.add_argument("--token-personal", default="T1")
    ap.add_argument("--token-meeting", default="T2")
    ap.add_argument("--out", default="./received")
    a = ap.parse_args()
    httpd = make_server(a.host, a.port, {"personal": a.token_personal, "meeting": a.token_meeting}, a.out)
    print(f"mock receiver on {a.host}:{httpd.server_address[1]}, out={os.path.abspath(a.out)}")
    httpd.serve_forever()


if __name__ == "__main__":
    main()
