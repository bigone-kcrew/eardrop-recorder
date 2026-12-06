"""프로그램 조립: 설정·목록·토큰·인증서·기기 수신(HTTPS)·로컬 화면(127.0.0.1)·처리 작업자."""
import argparse
import os
import sys
import threading
import time
import webbrowser

from . import __version__, paths, pairing, settings as settings_mod, tls
from .ingest import Ingest
from .ingest_http import make_server as make_ingest_server
from .store import Library
from .tokens import TokenStore
from .ui.server import UiDeps, make_ui_server
from .worker import Worker

INGEST_BIND = "0.0.0.0"  # 같은 공유기의 녹음기가 접속해야 하므로 모든 주소에서 받는다(인증서 지문 고정 + 토큰)
DIARIZERS = {  # 키는 settings.DIAR_CHOICES 와 같아야 한다
    "none": "화자분리 안 함",
    "nemotron": "Nemotron 화자분리 (선택 설치: 모델을 내려받고 추가 패키지를 직접 설치해야 합니다)",
}


ALREADY_RUNNING = ("eardrop-pc가 이미 실행 중입니다. 열린 이어들어 창을 확인하세요. "
                   "다시 시작하려면 기존 프로그램을 종료한 뒤 실행하세요.")


class AlreadyRunning(RuntimeError):
    pass


def acquire_instance_lock(path):
    """데이터 폴더당 한 프로세스만 실행되게 잠근다. 프로세스가 끝나면 OS가 잠금을 푼다."""
    path.parent.mkdir(parents=True, exist_ok=True)
    f = open(path, "a+b")
    try:
        if sys.platform == "win32":
            import msvcrt
            f.seek(0)
            msvcrt.locking(f.fileno(), msvcrt.LK_NBLCK, 1)
        else:
            import fcntl
            fcntl.flock(f.fileno(), fcntl.LOCK_EX | fcntl.LOCK_NB)
    except OSError:
        f.close()
        raise AlreadyRunning(ALREADY_RUNNING) from None
    return f


class SettingsHolder:
    """여러 스레드가 읽는 현재 설정. 바꿀 때는 파일에 먼저 저장한다."""

    def __init__(self, path):
        self._path = path
        self._lock = threading.Lock()
        self._s = settings_mod.load(path)

    def get(self):
        with self._lock:
            return self._s

    def set(self, s):
        with self._lock:
            settings_mod.save(s, self._path)
            self._s = s


def make_engine_factory(models_dir):
    def factory(s):
        from .diar.nemotron import NemotronDiarizer  # torch·transformers 는 모델을 열 때 불러온다
        from .diar.none import NoDiarizer
        from .stt.fw import FasterWhisperEngine  # faster_whisper 자체는 모델을 열 때 불러온다
        if s.diar == "nemotron":
            diar = NemotronDiarizer(models_dir)
        elif s.diar == "none":
            diar = NoDiarizer()
        else:
            raise RuntimeError(f"화자 구분 방식 '{s.diar}'을(를) 쓸 수 없습니다. 설정에서 다시 골라 주세요.")
        return FasterWhisperEngine(s.stt_model, models_dir, s.language, s.beam), diar
    return factory


class _AutoIngest(Ingest):
    """업로드가 끝나면(finish 200) '녹음을 받으면 바로 처리'가 켜져 있을 때 처리를 시작한다."""

    def __init__(self, root, tokens, library, on_received):
        super().__init__(root, tokens, library)
        self._on_received = on_received

    def finish(self, mode, token, upload_id, sha):
        code, body = super().finish(mode, token, upload_id, sha)
        if code == 200:
            try:
                self._on_received()
            except Exception:
                pass
        return code, body


class App:
    def __init__(self, ui_port=None, new_cert=False):
        self.data = paths.data_dir()
        self._instance_lock = acquire_instance_lock(self.data / "eardrop.lock")  # recover() 보다 먼저
        self.models_dir = self.data / "models"
        self.settings = SettingsHolder(self.data / "settings.json")
        self.library = Library(self.data / "library.db")
        self.tokens = TokenStore(self.data / "tokens.json")
        self.worker = Worker(self.library, self.settings.get, make_engine_factory(self.models_dir))
        self.worker.recover()  # 처리 중에 꺼진 녹음을 실패로 돌린다. 어떤 start_all 보다 먼저.
        self.cert_error = ""
        self.fingerprint = ""
        self.ingest_srv = None
        self.ingest_error = ""
        try:
            cert, key = tls.ensure_cert(self.data / "tls", pairing.local_ipv4() + ["localhost"],
                                        regenerate=new_cert)
            self.fingerprint = tls.fingerprint(cert)
            ctx = tls.ssl_context(cert, key)
        except Exception as e:  # cryptography 가 없거나 인증서 파일이 깨진 경우: 화면은 띄운다
            ctx = None
            if isinstance(e, tls.CertError):
                why = str(e)
            elif isinstance(e, ImportError):
                why = "인증서를 새로 만드는 데 필요한 cryptography 패키지가 없습니다."
            else:
                why = f"인증서 파일을 읽지 못했습니다({type(e).__name__})."
            self.cert_error = "기기 수신을 끕니다. " + why
        ingest = None
        if ctx is not None:
            ingest = _AutoIngest(self.data / "recordings", self.tokens, self.library, self._on_received)
            try:
                self.ingest_srv = make_ingest_server(INGEST_BIND, self.settings.get().ingest_port, ingest, ctx)
            except OSError as e:
                self.ingest_error = (f"기기 수신 포트 {self.settings.get().ingest_port}를 열지 못했습니다"
                                     f"({e.strerror or e}). eardrop-pc가 이미 실행 중이거나 다른 프로그램이 "
                                     "이 포트를 쓰고 있습니다. 설정에서 다른 포트를 고른 뒤 다시 시작하세요.")
        deps = UiDeps(library=self.library, get_settings=self.settings.get, set_settings=self.settings.set,
                      tokens=self.tokens, worker=self.worker, data_dir=self.data,
                      fingerprint=self.fingerprint, models_dir=self.models_dir, diarizers=DIARIZERS,
                      alerts=lambda: [m for m in (self.cert_error, self.ingest_error) if m],
                      receive_status=ingest.receive_status.snapshot if ingest else list)
        port = self.settings.get().ui_port if ui_port is None else ui_port
        try:
            self.ui_srv = make_ui_server(deps, port=port)
        except OSError:
            self.ui_srv = make_ui_server(deps, port=0)  # 포트가 쓰이고 있으면 남는 포트로
        self._threads = []

    def _on_received(self):
        if self.settings.get().auto_process:
            self.worker.start_all(include_failed=False)  # 취소·실패한 건은 자동으로 다시 넣지 않는다

    @property
    def ui_url(self):
        return f"http://127.0.0.1:{self.ui_srv.server_address[1]}/"

    def start(self):
        for srv in (self.ui_srv, self.ingest_srv):
            if srv is not None:
                t = threading.Thread(target=srv.serve_forever, daemon=True)
                t.start()
                self._threads.append(t)

    def stop(self):
        self.worker.cancel()
        for srv in (self.ingest_srv, self.ui_srv):
            if srv is not None:
                srv.shutdown()
                srv.server_close()
        self.worker.join(5)
        self._instance_lock.close()


def main(argv=None) -> int:
    # PyInstaller windowed 빌드에는 표준 출력 스트림이 없을 수 있다.
    if sys.stdout is None:
        sys.stdout = open(os.devnull, "w")
    if sys.stderr is None:
        sys.stderr = open(os.devnull, "w")
    ap = argparse.ArgumentParser(prog="eardrop_pc", description="eardrop 녹음 받기·회의록 만들기")
    ap.add_argument("--version", action="version", version=f"eardrop-pc {__version__}")
    ap.add_argument("--check-audio", metavar="WAV", help=argparse.SUPPRESS)
    ap.add_argument("--desktop-smoke", action="store_true", help=argparse.SUPPRESS)
    ap.add_argument("--no-browser", action="store_true", help="브라우저를 자동으로 열지 않음")
    ap.add_argument("--ui-port", type=int, default=None, help="로컬 화면 포트(기본: 설정값)")
    ap.add_argument("--new-cert", action="store_true",
                    help="기기 수신용 인증서를 새로 만듦(지문이 바뀌어 모든 기기에 다시 넣어야 함)")
    args = ap.parse_args(argv)

    if args.check_audio:
        try:
            from .stt.av_compat import configure
            configure()
            from faster_whisper.audio import decode_audio
            samples = decode_audio(args.check_audio)
            if not len(samples):
                raise ValueError("empty audio")
            print(f"audio decoder OK ({len(samples)} samples)")
            return 0
        except Exception as exc:
            print(f"audio decoder check failed: {exc}", file=sys.stderr)
            return 1

    desktop_mode = sys.platform == "win32" and getattr(sys, "frozen", False) and not args.no_browser
    try:
        app = App(ui_port=args.ui_port, new_cert=args.new_cert)
    except AlreadyRunning as e:
        if desktop_mode:
            from .desktop import show_error
            if not args.desktop_smoke:
                show_error(str(e))
        else:
            print(str(e), flush=True)
        return 1
    except Exception as e:
        if not desktop_mode:
            raise
        from .desktop import show_error
        if not args.desktop_smoke:
            show_error(f"이어들어 프로그램을 시작하지 못했습니다. ({type(e).__name__})")
        return 1
    try:
        app.start()
    except Exception as e:
        if not desktop_mode:
            raise
        if not args.desktop_smoke:
            from .desktop import show_error
            show_error(f"서버를 시작하지 못했습니다. ({type(e).__name__})")
        return 1
    if desktop_mode:
        from .desktop import run_window, show_error, diagnostic, ask_browser_fallback, wait_for_browser_shutdown
        try:
            run_window(app.ui_url, smoke=args.desktop_smoke)
        except Exception as e:
            if args.desktop_smoke or not ask_browser_fallback(diagnostic(e)):
                return 1
            try:
                opened = webbrowser.open(app.ui_url)
            except Exception:
                opened = False
            if not opened:
                show_error("브라우저를 열지 못해 프로그램을 종료합니다. 기본 브라우저 설정을 확인하세요.")
                return 1
            wait_for_browser_shutdown(app.ui_url)
        finally:
            app.stop()
        return 0
    print("eardrop PC 프로그램이 실행 중입니다. 끝내려면 Ctrl+C를 누르세요.", flush=True)
    print(f"  로컬 화면: {app.ui_url}", flush=True)
    for msg in (app.cert_error, app.ingest_error):
        if msg:
            print("  [알림] " + msg, flush=True)
    if app.ingest_srv is not None:
        port = app.ingest_srv.server_address[1]
        ips = pairing.local_ipv4() or ["<이 PC의 IP>"]
        for ip in ips:
            print(f"  기기 수신 주소: https://{ip}:{port}", flush=True)
        print(f"  인증서 지문(SHA-256): {app.fingerprint}", flush=True)
    if not args.no_browser:
        try:
            webbrowser.open(app.ui_url)
        except Exception:
            pass
    try:
        while True:  # Windows 에서 Ctrl+C 를 받으려면 끝없는 wait() 대신 짧은 sleep 을 되풀이한다
            time.sleep(1)
    except KeyboardInterrupt:
        print("끝내는 중…", flush=True)
    finally:
        app.stop()
    return 0


if __name__ == "__main__":
    sys.exit(main())
