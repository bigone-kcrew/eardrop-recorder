"""기기 AP 작업과 앱 실행 동안만 보관하는 펌웨어. HTTP 보호는 UI dispatch가 맡는다."""
import hmac
import re
import threading

from ..device_setup import DeviceError, check_firmware
from ..device_update import Firmware

_DOWNLOAD_ERROR = "펌웨어를 내려받지 못했습니다. 인터넷 연결과 공식 릴리즈를 확인하세요."
_UPLOAD_ERROR = "기기에 펌웨어를 보내지 못했습니다. 배터리(3.8V 이상)와 기기 설정 화면을 확인하세요."
_PAIR_ERROR = "기기에 설정을 보내지 못했습니다. EARDROP Wi-Fi 연결과 기기 설정 화면을 확인하세요."


class DeviceActionError(RuntimeError):
    def __init__(self, code, message):
        super().__init__(message)
        self.code = code


class DeviceActions:
    def __init__(self, deps):
        self._deps = deps
        self._client = deps.device_client()
        self._lock = threading.Lock()
        self._ap_lock = threading.Lock()
        self._running = False
        self._firmware = None
        self._error = ""

    def status(self):
        with self._lock:
            return {"running": self._running, "ready": self._firmware is not None,
                    "tag": self._firmware.tag if self._firmware else "", "error": self._error}

    def start_download(self):
        with self._lock:
            if self._running:
                raise DeviceActionError(409, "기기 펌웨어 작업이 진행 중입니다. 끝난 뒤 다시 해 주세요.")
            self._running = True
            self._firmware = None
            self._error = ""
        threading.Thread(target=self._download, daemon=True).start()

    def _download(self):
        firmware, error = None, ""
        try:
            result = self._deps.firmware_download()
            if not isinstance(result, Firmware) or not re.fullmatch(r"firmware-v\d+\.\d+\.\d+", result.tag):
                raise ValueError
            candidate = Firmware(result.tag, result.sha256, bytes(result.data))
            check_firmware(candidate.data, candidate.sha256)
            firmware = candidate
        except DeviceError as ex:
            error = str(ex)  # Transport exposes fixed Korean messages; raw exceptions stay private.
        except Exception:
            error = _DOWNLOAD_ERROR
        with self._lock:
            self._firmware, self._error, self._running = firmware, error, False

    def upload(self):
        with self._lock:
            if self._running or self._firmware is None:
                raise DeviceActionError(409, "먼저 펌웨어 내려받기가 끝날 때까지 기다려 주세요.")
            firmware = self._firmware
            self._running, self._error = True, ""
        error = ""
        try:
            # Immutable snapshot; transport checks the hash and measured battery again before writing.
            with self._ap_lock:
                self._client.upload_firmware(firmware.data, firmware.sha256)
        except DeviceError as ex:
            error = str(ex)
        except Exception:
            error = _UPLOAD_ERROR
        finally:
            with self._lock:
                self._running, self._error = False, error
        if error:
            raise DeviceActionError(502, error)

    def send_server(self, form):
        def value(key):
            return (form.get(key) or [""])[0]

        mode, token = value("mode"), value("token")
        try:
            valid = mode in ("personal", "meeting") and self._deps.tokens.lookup(token) == mode
        except Exception:
            valid = False
        if not valid:
            raise DeviceActionError(403, "유효한 같은 용도의 토큰이 필요합니다. 기기 연결에서 다시 준비하세요.")
        pin = value("pin")
        if not re.fullmatch(r"[0-9a-f]{64}", pin) or not hmac.compare_digest(pin, self._deps.fingerprint):
            raise DeviceActionError(400, "이 PC의 인증서 지문과 다릅니다. 기기 연결에서 다시 준비하세요.")
        try:
            with self._ap_lock:
                self._client.send_server(mode, value("url"), token, pin)
        except DeviceError as ex:
            raise DeviceActionError(502, str(ex)) from None
        except Exception:
            raise DeviceActionError(502, _PAIR_ERROR) from None
