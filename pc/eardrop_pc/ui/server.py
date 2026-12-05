"""로컬 화면 서버. 127.0.0.1 에만 묶고, 모든 요청의 Host 를 확인하며(DNS 리바인딩 방어),
모든 POST 에 세션 CSRF 토큰을 요구한다. CORS 헤더는 보내지 않는다."""
import hmac
import json
import os
import re
import secrets
import sys
import threading
import traceback
from dataclasses import dataclass, field, replace
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from typing import Callable
from urllib.parse import parse_qs, unquote, urlparse

from .. import edits as edits_mod
from .. import hw, llm, pairing, pipeline
from .. import settings as settings_mod
from ..tokens import TokenFileError
from ..device_setup import DeviceClient
from ..device_update import download_release
from ..minutes import render_html
from ..minutes.model import Minutes
from ..merge import Utterance
from ..diar import catalog as diar_catalog
from ..stt import catalog
from . import pages, device_pages
from .device_routes import DeviceActions, DeviceActionError

MAX_BODY = 1024 * 1024
TIMEOUT_S = 30
MAX_SPEAKER = 1000
_RID = re.compile(r"[0-9A-Za-z_-]{1,64}")
_STATIC = Path(__file__).resolve().parent
_STATIC_FILES = {"style.css": "text/css; charset=utf-8", "app.js": "text/javascript; charset=utf-8",
                 "device.js": "text/javascript; charset=utf-8"}
_CSP = ("default-src 'self'; script-src 'self'; style-src 'self'; img-src 'self'; "
        "frame-ancestors 'none'; base-uri 'none'; form-action 'self'")


@dataclass
class UiDeps:
    library: object
    get_settings: Callable
    set_settings: Callable
    tokens: object
    worker: object
    data_dir: Path
    fingerprint: str
    models_dir: Path
    diarizers: dict = field(default_factory=lambda: {"none": "화자분리 안 함"})
    probe: Callable = hw.probe
    download: Callable = catalog.download
    diar_download: Callable = diar_catalog.download
    local_ips: Callable = pairing.local_ipv4
    device_client: Callable = DeviceClient
    firmware_download: Callable = download_release
    receive_status: Callable = list
    alerts: Callable = list  # 시작할 때 생긴 인증서·수신 포트 문제(한국어 문장 목록)


class _Reject(Exception):
    def __init__(self, code, msg):
        super().__init__(msg)
        self.code, self.msg = code, msg


class _Downloads:
    """모델 내려받기는 한 번에 하나만, 백그라운드 스레드에서."""

    def __init__(self, deps):
        self._deps = deps
        self._lock = threading.Lock()
        self._st = {"running": False, "model": "", "error": ""}

    def status(self):
        with self._lock:
            return dict(self._st)

    def start(self, model_id):
        with self._lock:
            if self._st["running"]:
                return
            self._st = {"running": True, "model": model_id, "error": ""}
        threading.Thread(target=self._run, args=(model_id,), daemon=True).start()

    def _run(self, model_id):
        err = ""
        try:
            fn = (self._deps.diar_download if model_id in {m.id for m in diar_catalog.DIAR_MODELS}
                  else self._deps.download)
            fn(model_id, self._deps.models_dir, lambda p: None)
        except Exception as e:
            err = str(e) or "알 수 없는 오류"
        with self._lock:
            self._st = {"running": False, "model": model_id, "error": err}


def parse_settings(form: dict, old, diarizers: dict):
    """폼 값을 검사해 새 Settings 를 만든다. 잘못된 값은 ValueError(한국어)."""
    def g(k, default=""):
        return (form.get(k) or [default])[0].strip()

    model = g("stt_model", old.stt_model)
    if model not in {m.id for m in catalog.MODELS}:
        raise ValueError("알 수 없는 음성 인식 모델입니다.")
    diar = g("diar", old.diar)
    if diar not in diarizers:
        raise ValueError("고를 수 없는 화자 구분 방식입니다.")
    diar_personal = g("diar_personal", old.diar_personal)
    personal_style = g("personal_style", old.personal_style)
    if diar_personal not in diarizers or personal_style not in ("memo", "lecture"):
        raise ValueError("개인 화자 구분이나 요약 형식을 다시 골라 주세요.")
    out = g("output_dir", old.output_dir)
    if out and not (os.path.isabs(out) or re.match(r"^[A-Za-z]:[\\/]", out)):
        raise ValueError("출력 폴더는 전체 경로로 적어 주세요(예: C:\\회의록).")
    provider = g("llm_provider", old.llm_provider)
    if provider not in llm.PRESETS:
        raise ValueError("알 수 없는 요약 공급자입니다.")
    changed = provider != old.llm_provider
    preset = llm.PRESETS[provider]
    llm_model = g("llm_model", old.llm_model)
    if provider == "custom":
        url = g("llm_url", old.llm_url)
    else:  # 공급자 주소는 고정, 모델은 바꿀 수 있다. 공급자를 바꿨는데 모델 칸이 예전 그대로면 새 기본값
        url = preset["url"]
        if not llm_model or (changed and llm_model == old.llm_model):
            llm_model = preset["model"]
    if url and not re.match(r"^https?://[^\s/]+", url, re.I):
        raise ValueError("LLM 주소는 http:// 또는 https:// 로 시작해야 합니다.")
    if len(llm_model) > 200 or len(url) > 2000:
        raise ValueError("LLM 주소나 모델 이름이 너무 깁니다.")
    auth_changed = changed or url != old.llm_url
    raw_timeout = g("llm_timeout", str(old.llm_timeout))
    if not re.fullmatch(r"\d{1,6}", raw_timeout):
        raise ValueError("요약 대기 시간은 초 단위 숫자로 적어 주세요(30~600).")
    timeout = settings_mod.clamp_timeout(raw_timeout)
    # 빈 인증값은 유지하되 공급자·주소가 바뀌면 지운다(이전 서버의 키를 보내지 않게).
    header_name = g("llm_header_name", old.llm_header_name)
    key, header_value = old.llm_key, old.llm_header_value
    if g("llm_key_clear"):
        key = header_value = ""
    else:
        if g("llm_key"):
            key = g("llm_key")
        elif auth_changed:
            key = ""
        if g("llm_header_value"):
            header_value = g("llm_header_value")
        elif auth_changed:
            header_value = ""
    if not header_name:
        header_value = ""
    try:
        llm.check_header(header_name, header_value)
    except llm.LlmError as ex:
        raise ValueError(str(ex)) from None
    try:
        port = int(g("ingest_port", str(old.ingest_port)))
    except ValueError:
        raise ValueError("수신 포트는 숫자여야 합니다.") from None
    if not 1024 <= port <= 65535:
        raise ValueError("수신 포트는 1024~65535 사이여야 합니다.")
    return replace(old, stt_model=model, diar=diar, diar_personal=diar_personal, personal_style=personal_style,
                   output_dir=out, llm_url=url, llm_model=llm_model,
                   llm_key=key, llm_provider=provider, llm_timeout=timeout, llm_header_name=header_name,
                   llm_header_value=header_value, ingest_port=port, copy_audio=bool(g("copy_audio")),
                   auto_process=bool(g("auto_process")))


def parse_edits(obj, n_utts: int) -> edits_mod.Edits:
    """minutes.html 의 JS 가 보내는 {"names": {"1": "이름"}, "moves": {"3": 2}} 를 검사한다."""
    if not isinstance(obj, dict):
        raise ValueError("수정 내용 형식이 잘못되었습니다.")
    names, moves = obj.get("names", {}), obj.get("moves", {})
    if not isinstance(names, dict) or not isinstance(moves, dict):
        raise ValueError("수정 내용 형식이 잘못되었습니다.")

    def as_int(v):
        if isinstance(v, bool):
            raise ValueError
        if isinstance(v, int):
            return v
        if isinstance(v, str) and re.fullmatch(r"\d{1,7}", v):
            return int(v)
        raise ValueError

    e = edits_mod.Edits()
    try:
        for k, v in names.items():
            sp = as_int(k)
            if not (0 <= sp <= MAX_SPEAKER) or not isinstance(v, str):
                raise ValueError
            e = edits_mod.rename_all(e, sp, v)
        for k, v in moves.items():
            if isinstance(v, str):  # 화자 번호는 JSON 숫자로만 받는다
                raise ValueError
            i, sp = as_int(k), as_int(v)
            if not (0 <= i < n_utts) or not (0 <= sp <= MAX_SPEAKER):
                raise ValueError
            e = edits_mod.move_many(e, [i], sp)
    except ValueError:
        raise ValueError("화자 번호나 발언 위치가 잘못되었습니다.") from None
    if "info" in obj:  # 없으면 호출자가 기존 회의 정보를 유지한다
        info = obj["info"]
        if not isinstance(info, dict) or any(
                not (v is None or isinstance(v, str)) for k, v in info.items() if k in edits_mod.INFO_CAPS):
            raise ValueError("회의 정보 형식이 잘못되었습니다.")
        e.info = edits_mod.clean_info(info)  # 모르는 키는 버리고, 제어 문자 제거·길이 제한
    # 소속·화자 역할: 없으면 호출자가 기존 값을 유지한다. 틀린 항목(모르는 소속 id, 팔레트 밖 색 등)은 버린다
    if "groups" in obj:
        if not isinstance(obj["groups"], list):
            raise ValueError("소속 형식이 잘못되었습니다.")
        e.groups = edits_mod.clean_groups(obj["groups"])
    if "speakers" in obj:
        if not isinstance(obj["speakers"], dict):
            raise ValueError("화자 소속·역할 형식이 잘못되었습니다.")
        e.roles = edits_mod.clean_roles(obj["speakers"], e.groups if "groups" in obj else None)
    if "texts" in obj:
        texts = obj["texts"]
        if not isinstance(texts, dict):
            raise ValueError("전사 교정 형식이 잘못되었습니다.")
        try:
            for k, v in texts.items():
                i = as_int(k)
                if not 0 <= i < n_utts or not isinstance(v, str) or len(v) > 20000:
                    raise ValueError
                e.texts[i] = v
        except ValueError:
            raise ValueError("전사 교정 위치나 글 길이가 잘못되었습니다(한 구간 20000자 이하).") from None
    return e


def make_ui_server(deps: UiDeps, port: int = 0):
    csrf = secrets.token_urlsafe(32)
    downloads = _Downloads(deps)
    device_actions = DeviceActions(deps)
    edit_lock = threading.Lock()

    class Handler(BaseHTTPRequestHandler):
        timeout = TIMEOUT_S
        server_version = "eardrop"
        sys_version = ""

        def log_message(self, *a):
            pass

        # ---- 응답 ----
        def send(self, code, body: bytes, ctype, extra=None, csp=_CSP):
            self.send_response(code)
            self.send_header("Content-Type", ctype)
            self.send_header("Content-Length", str(len(body)))
            self.send_header("Cache-Control", "no-store")
            self.send_header("X-Content-Type-Options", "nosniff")
            self.send_header("X-Frame-Options", "DENY")
            self.send_header("Referrer-Policy", "no-referrer")
            if csp:
                self.send_header("Content-Security-Policy", csp)
            for k, v in (extra or {}).items():
                self.send_header(k, v)
            self.end_headers()
            if self.command != "HEAD":
                self.wfile.write(body)

        def html(self, code, text, csp=_CSP):
            self.send(code, text.encode("utf-8"), "text/html; charset=utf-8", csp=csp)

        def json(self, code, obj):
            self.send(code, json.dumps(obj, ensure_ascii=False).encode("utf-8"),
                      "application/json; charset=utf-8")

        def redirect(self, to):
            self.send(303, b"", "text/plain; charset=utf-8", {"Location": to})

        def fail(self, code, msg):
            if self.wants_json():
                self.json(code, {"ok": False, "error": msg})
            else:
                self.html(code, pages.error_page("오류", msg, csrf))

        def wants_json(self):
            return bool(self.headers.get("X-CSRF") or self.headers.get("X-Eardrop-CSRF")
                        or "json" in (self.headers.get("Content-Type") or "")
                        or self.path in ("/status",) or self.path.startswith("/device/"))

        def done(self, to):
            """JS(fetch)는 JSON, 폼 제출은 303 으로 답한다."""
            if self.wants_json():
                self.json(200, {"ok": True})
            else:
                self.redirect(to)

        # ---- 검사 ----
        def host_ok(self):
            h = (self.headers.get("Host") or "").strip().lower()
            p = self.server.server_address[1]
            return h in ("127.0.0.1", "localhost", f"127.0.0.1:{p}", f"localhost:{p}")

        def read_body(self) -> bytes:
            raw = self.headers.get("Content-Length")
            if self.headers.get("Transfer-Encoding"):
                raise _Reject(411, "본문 길이가 필요합니다.")
            try:
                n = int(raw or 0)
            except ValueError:
                raise _Reject(400, "본문 길이가 잘못되었습니다.") from None
            if n < 0:
                raise _Reject(400, "본문 길이가 잘못되었습니다.")
            if n > MAX_BODY:
                self.close_connection = True
                raise _Reject(413, "보낸 내용이 너무 큽니다.")
            return self.rfile.read(n) if n else b""

        def check_csrf(self, body: bytes) -> dict:
            """폼이면 파싱한 값을 돌려준다."""
            form = {}
            ctype = (self.headers.get("Content-Type") or "").split(";")[0].strip().lower()
            if ctype == "application/x-www-form-urlencoded":
                try:
                    form = parse_qs(body.decode("utf-8"), keep_blank_values=True)
                except UnicodeDecodeError:
                    raise _Reject(400, "글자 인코딩이 잘못되었습니다.") from None
            given = (self.headers.get("X-CSRF") or self.headers.get("X-Eardrop-CSRF")
                     or (form.get("csrf") or [""])[0])
            if not hmac.compare_digest(given.encode("utf-8"), csrf.encode("utf-8")):
                raise _Reject(403, "세션 확인에 실패했습니다. 화면을 새로 고친 뒤 다시 해 주세요.")
            return form

        # ---- 진입 ----
        def do_GET(self):
            self.dispatch("GET")

        def do_HEAD(self):
            self.dispatch("GET")

        def do_POST(self):
            self.dispatch("POST")

        def dispatch(self, method):
            try:
                if not self.host_ok():
                    self.close_connection = True
                    return self.send(403, "허용되지 않은 주소입니다.".encode("utf-8"), "text/plain; charset=utf-8")
                path = urlparse(self.path).path
                if method == "GET":
                    return self.route_get(path)
                body = self.read_body()
                form = self.check_csrf(body)
                return self.route_post(path, body, form)
            except _Reject as r:
                self.fail(r.code, r.msg)
            except (BrokenPipeError, ConnectionResetError):
                pass
            except Exception:
                traceback.print_exc()  # 자세한 내용은 콘솔에만. 화면에는 한국어 문장만 보낸다
                self.close_connection = True
                try:
                    self.fail(500, "처리 중 예상하지 못한 오류가 났습니다. 다시 시도해 보고, 계속되면 "
                                   "검은 창에 나온 내용을 알려 주세요.")
                except Exception:
                    pass

        # ---- 공통 ----
        def rec_folder(self, rid_raw):
            """rid 가 형식에 맞고 완료된 회의록 폴더가 있을 때만 폴더를 준다. 아니면 404."""
            rid = unquote(rid_raw)
            if not _RID.fullmatch(rid):
                raise _Reject(404, "찾을 수 없습니다.")
            rec = deps.library.get(rid)
            if rec is None or rec.status != "done" or not rec.out_dir:
                raise _Reject(404, "찾을 수 없습니다.")
            folder = Path(rec.out_dir)
            if not (folder / "transcript.json").is_file():
                raise _Reject(404, "회의록 폴더를 찾을 수 없습니다.")
            return rid, folder

        def status_obj(self):
            st = dict(deps.worker.status())
            counts = {k: 0 for k in ("received", "processing", "done", "failed")}
            for r in deps.library.list():
                counts[r.status] = counts.get(r.status, 0) + 1
            st["counts"] = counts
            st["download"] = downloads.status()
            st["receive"] = deps.receive_status()
            return st

        # ---- GET ----
        def route_get(self, path):
            if path == "/device":
                return self.html(200, device_pages.page(csrf))
            if path == "/device/firmware":
                return self.json(200, device_actions.status())
            if path == "/":
                return self.html(200, pages.home(deps.library.list(), deps.worker.status(), csrf))
            if path == "/status":
                return self.json(200, self.status_obj())
            if path == "/results":
                return self.html(200, pages.results(self.result_items(), csrf))
            if path == "/settings":
                return self.html(200, self.settings_html())
            if path == "/devices":
                return self.html(200, self.devices_html())
            m = re.fullmatch(r"/static/([a-z]+\.(?:css|js))", path)
            if m and m.group(1) in _STATIC_FILES:
                data = (_STATIC / m.group(1)).read_bytes()
                return self.send(200, data, _STATIC_FILES[m.group(1)])
            m = re.fullmatch(r"/rec/([^/]+)/minutes", path)
            if m:
                return self.minutes(m.group(1))
            m = re.fullmatch(r"/rec/([^/]+)/audio\.wav", path)
            if m:
                return self.audio(m.group(1))
            m = re.fullmatch(r"/rec/([^/]+)/transcript\.csv", path)
            if m:
                return self.csv_file(m.group(1))
            raise _Reject(404, "찾을 수 없습니다.")

        def result_items(self):
            items = []
            for r in deps.library.list():
                if r.status != "done" or not r.out_dir:
                    continue
                try:
                    title = json.loads((Path(r.out_dir) / "transcript.json").read_text(encoding="utf-8"))["title"]
                    title = edits_mod.load(Path(r.out_dir)).info.get("title") or title
                except (OSError, ValueError, KeyError, TypeError):
                    title = "(회의록 파일을 읽을 수 없음)"
                items.append((r, title, r.out_dir))
            return items

        def settings_html(self, error=""):
            s = deps.get_settings()
            models = [(m, catalog.is_downloaded(m.id, deps.models_dir)) for m in catalog.MODELS]
            diar_models = [(m, diar_catalog.is_downloaded(m.id, deps.models_dir))
                           for m in diar_catalog.DIAR_MODELS if m.id in deps.diarizers]
            info = deps.probe(deps.data_dir)
            return pages.settings_page(s, models, deps.diarizers, info, hw.problems(info), hw.recommend(info),
                                       csrf, downloads.status(), error, diar_models)

        def devices_html(self, issued="", error="", device_panel="", ips=None):
            try:
                toks = deps.tokens.list()
            except TokenFileError as ex:
                toks, error = [], (error + " " if error else "") + str(ex)
            return pages.devices(toks, deps.local_ips() if ips is None else ips, deps.fingerprint,
                                 deps.get_settings().ingest_port, csrf, issued, error, deps.alerts(), device_panel)

        def minutes(self, rid_raw):
            rid, folder = self.rec_folder(rid_raw)
            data = json.loads((folder / "transcript.json").read_text(encoding="utf-8"))
            m = Minutes(title=data["title"], mode=data["mode"], start_iso=data["start_iso"],
                        duration_s=data["duration_s"],
                        utterances=[Utterance(u["start"], u["end"], u["speaker"], u["text"])
                                    for u in data["utterances"]],
                        markers=list(data.get("markers") or []),
                        speaker_names={int(k): v for k, v in (data.get("speaker_names") or {}).items()},
                        summary=data.get("summary"), audio_rel=data.get("audio_rel"),
                        personal_style=data.get("personal_style", "memo"))
            page = render_html.render(m, edits_mod.load(folder), save_url=f"/rec/{rid}/edits")
            page = page.replace('<meta charset="utf-8">',
                                f'<meta charset="utf-8"><meta name="eardrop-csrf" content="{pages.e(csrf)}">', 1)
            # 회의록 html 은 인라인 스타일·스크립트를 쓰므로 프레임 금지만 건다
            self.html(200, page, csp="frame-ancestors 'none'")

        def csv_file(self, rid_raw):
            _, folder = self.rec_folder(rid_raw)
            p = folder / "transcript.csv"
            if p.is_file():
                data = p.read_bytes()
            else:  # 이 기능 전에 만든 폴더: 저장하지 않고 그 자리에서 만들어 준다
                data = pipeline.csv_text(folder).encode("utf-8-sig")
            self.send(200, data, "text/csv; charset=utf-8",
                      {"Content-Disposition": 'attachment; filename="transcript.csv"'})

        def audio(self, rid_raw):
            _, folder = self.rec_folder(rid_raw)
            p = folder / "audio.wav"
            if not p.is_file():
                raise _Reject(404, "음성 파일이 없습니다.")
            size = p.stat().st_size
            start, end, code = 0, size - 1, 200
            m = re.fullmatch(r"bytes=(\d*)-(\d*)", (self.headers.get("Range") or "").strip())
            if m and size and (m.group(1) or m.group(2)):
                if m.group(1):
                    start = int(m.group(1))
                    end = min(int(m.group(2)), size - 1) if m.group(2) else size - 1
                else:
                    start = max(0, size - int(m.group(2)))
                if start > end or start >= size:
                    return self.send(416, b"", "text/plain", {"Content-Range": f"bytes */{size}"})
                code = 206
            self.send_response(code)
            self.send_header("Content-Type", "audio/wav")
            self.send_header("Accept-Ranges", "bytes")
            self.send_header("Content-Length", str(end - start + 1))
            self.send_header("X-Content-Type-Options", "nosniff")
            if code == 206:
                self.send_header("Content-Range", f"bytes {start}-{end}/{size}")
            self.end_headers()
            if self.command == "HEAD":
                return
            with open(p, "rb") as f:
                f.seek(start)
                left = end - start + 1
                while left > 0:
                    chunk = f.read(min(left, 1 << 16))
                    if not chunk:
                        break
                    self.wfile.write(chunk)
                    left -= len(chunk)

        # ---- POST ----
        def route_post(self, path, body, form):
            if path in ("/device/server", "/device/firmware/download", "/device/firmware/upload"):
                try:
                    if path == "/device/server":
                        device_actions.send_server(form)
                    elif path == "/device/firmware/download":
                        device_actions.start_download()
                        return self.json(202, {"ok": True})
                    else:
                        device_actions.upload()
                except DeviceActionError as ex:
                    return self.json(ex.code, {"ok": False, "error": str(ex)})
                return self.json(200, {"ok": True})
            if path == "/process":
                deps.worker.start_all()
                return self.done("/")
            m = re.fullmatch(r"/process/([^/]+)", path)
            if m:
                rid = unquote(m.group(1))
                if not _RID.fullmatch(rid) or deps.library.get(rid) is None:
                    raise _Reject(404, "찾을 수 없습니다.")
                choice = form.get("format", [""])[0]
                if choice and choice not in ("memo", "lecture", "meeting"):
                    raise _Reject(400, "알 수 없는 문서 형식입니다.")
                if choice:
                    deps.worker.start_one(rid, choice)
                else:
                    deps.worker.start_one(rid)
                return self.done("/")
            if path == "/cancel":
                deps.worker.cancel()
                return self.done("/")
            if path == "/settings":
                try:
                    s = parse_settings(form, deps.get_settings(), deps.diarizers)
                except ValueError as e:
                    return self.html(400, self.settings_html(str(e)))
                deps.set_settings(s)
                return self.redirect("/settings")
            if path == "/settings/llm-test":
                return self.llm_test(form)
            m = re.fullmatch(r"/models/([^/]+)/download", path)
            if m:
                mid = unquote(m.group(1))
                if mid not in {x.id for x in catalog.MODELS + diar_catalog.DIAR_MODELS}:
                    raise _Reject(404, "알 수 없는 모델입니다.")
                downloads.start(mid)
                return self.done("/settings")
            if path in ("/tokens", "/tokens/revoke"):
                try:
                    if path == "/tokens":
                        return self.issue_token(form)
                    if not deps.tokens.revoke((form.get("label") or [""])[0]):
                        raise _Reject(404, "그 이름의 토큰이 없습니다.")
                except TokenFileError as ex:
                    raise _Reject(503, str(ex)) from None
                return self.redirect("/devices")
            m = re.fullmatch(r"/rec/([^/]+)/edits", path)
            if m:
                return self.save_edits(m.group(1), body)
            raise _Reject(404, "찾을 수 없습니다.")

        def llm_test(self, form):
            """화면에 적힌 값(저장 전)으로 짧은 대화 한 번. 저장하지 않는다. 키는 응답·로그에 넣지 않는다."""
            ok, msg = False, ""
            try:
                s = parse_settings(form, deps.get_settings(), deps.diarizers)
                llm.test_connection(s.llm_url, s.llm_key, s.llm_model, **pipeline.llm_args(s))
                ok, msg = True, "연결되었습니다. 이 설정으로 요약을 만들 수 있습니다(저장을 눌러야 적용됩니다)."
            except (ValueError, llm.LlmError) as ex:
                msg = str(ex)
            # 화면의 "연결 시험" 단추(app.js)만 부른다. 결과는 늘 JSON
            self.json(200, {"ok": True, "message": msg} if ok else {"ok": False, "error": msg})

        def issue_token(self, form):
            def g(k):
                return (form.get(k) or [""])[0].strip()

            label, mode, host = g("label"), g("mode"), g("host")
            err = ""
            if mode not in ("personal", "meeting"):
                err = "용도는 개인 또는 회의 중에서 골라 주세요."
            elif not label or len(label) > 40:
                err = "이름을 1~40자로 적어 주세요."
            elif any(t.get("label") == label for t in deps.tokens.list()):
                err = "같은 이름의 토큰이 이미 있습니다. 다른 이름을 써 주세요."
            ips = deps.local_ips()
            if not err and host not in ips:
                host = ips[0] if ips else "<이 PC의 IP>"
            if err:
                return self.html(400, self.devices_html(error=err))
            token = deps.tokens.create(mode, label)
            port = deps.get_settings().ingest_port
            url = f"https://{host}:{port}"
            text = pairing.device_config(host, port, token, deps.fingerprint)
            panel = (device_pages.transfer_form(mode, url, token, deps.fingerprint, csrf)
                     + device_pages.firmware_panel() + device_pages.script())
            # 토큰 원문은 해시만 저장되므로 이 응답에서 한 번만 보인다
            self.html(200, self.devices_html(issued=text, device_panel=panel, ips=ips))

        def save_edits(self, rid_raw, body):
            _, folder = self.rec_folder(rid_raw)
            try:
                obj = json.loads(body.decode("utf-8"))
            except (UnicodeDecodeError, ValueError):
                raise _Reject(400, "수정 내용(JSON)을 읽을 수 없습니다.") from None
            with edit_lock:
                data = json.loads((folder / "transcript.json").read_text(encoding="utf-8"))
                try:
                    e = parse_edits(obj, len(data.get("utterances") or []))
                except ValueError as ex:
                    raise _Reject(400, str(ex)) from None
                old = edits_mod.load(folder)
                if "info" not in obj:
                    e.info = old.info
                if "groups" not in obj:
                    e.groups = old.groups
                if "speakers" not in obj:
                    e.roles = old.roles
                if "texts" not in obj:
                    e.texts = old.texts
                e.roles = edits_mod.clean_roles(e.roles, e.groups)  # 지운 소속을 가리키던 화자 소속은 뺀다
                prev = {}
                for n in ("speakers.json", "edits.json", "info.json", "texts.json"):
                    try:
                        prev[n] = (folder / n).read_bytes()
                    except FileNotFoundError:
                        prev[n] = None
                try:
                    edits_mod.save(folder, e)
                    pipeline.rerender(folder, deps.get_settings())
                except Exception:
                    traceback.print_exc()
                    # 수정 파일과 회의록이 서로 어긋나지 않게 이전 수정 내용으로 되돌린다
                    for n, raw in prev.items():
                        try:
                            if raw is None:
                                (folder / n).unlink(missing_ok=True)
                            else:
                                (folder / n).write_bytes(raw)
                        except OSError:
                            pass
                    try:
                        pipeline.rerender(folder, deps.get_settings())
                    except Exception:
                        pass
                    raise _Reject(500, "수정 내용을 저장하지 못했습니다(디스크 공간·폴더 권한을 확인하세요). "
                                       "이전 상태로 되돌렸습니다.") from None
            self.json(200, {"ok": True})

    class Server(ThreadingHTTPServer):
        daemon_threads = True
        # 리눅스·맥: 재시작 직후 TIME_WAIT 때문에 같은 포트를 못 여는 일을 막는다.
        # 윈도우의 SO_REUSEADDR 는 다른 프로그램이 같은 포트를 가로챌 수 있게 하므로 끈다.
        allow_reuse_address = sys.platform != "win32"

    srv = Server(("127.0.0.1", port), Handler)
    srv.csrf = csrf
    return srv
