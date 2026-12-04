"""녹음기 설정 AP와 직접 통신한다. UI에서는 주소를 바꿀 수 없다."""
import hashlib
import hmac
import json
import re
import secrets
import urllib.error
import urllib.parse
import urllib.request

DEVICE_URL = "http://192.168.4.1"
MIN_FIRMWARE_BYTES = 100000
MAX_FIRMWARE_BYTES = 0x330000  # default_8MB app slot; firmware fw_upload_check와 일치


class DeviceError(RuntimeError):
    pass


class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, req, fp, code, msg, headers, newurl):
        raise DeviceError("기기가 요청을 처리하지 못했습니다. 기기 설정 화면을 확인하세요.")


def check_firmware(data: bytes, digest: str):
    if (not isinstance(digest, str) or not re.fullmatch(r"[0-9a-f]{64}", digest)
            or not MIN_FIRMWARE_BYTES <= len(data) <= MAX_FIRMWARE_BYTES
            or data[0] != 0xe9 or data[12:14] != b"\x09\x00"
            or data[32:36] != b"\x32\x54\xcd\xab"):
        raise DeviceError("펌웨어 앱 이미지 또는 SHA-256 파일 형식이 올바르지 않습니다.")
    if not hmac.compare_digest(hashlib.sha256(data).hexdigest(), digest):
        raise DeviceError("펌웨어 SHA-256이 다릅니다. 파일을 다시 내려받으세요.")


class DeviceClient:
    def __init__(self, base_url=DEVICE_URL, opener=None):
        self.base_url = base_url.rstrip("/")
        # 사설 AP 요청에 시스템의 외부 프록시를 사용하지 않는다.
        self.opener = opener or urllib.request.build_opener(urllib.request.ProxyHandler({}), NoRedirect())

    def _request(self, path, data=None, headers=None, timeout=8):
        req = urllib.request.Request(self.base_url + path, data=data, headers=headers or {})
        try:
            with self.opener.open(req, timeout=timeout) as response:
                raw = response.read(16385)
            if len(raw) > 16384:
                raise DeviceError("기기 응답이 너무 큽니다. 올바른 녹음기에 연결했는지 확인하세요.")
            return raw
        except (OSError, ValueError, urllib.error.URLError):
            raise DeviceError("녹음기에 연결하지 못했습니다. 설정 모드를 켜고 PC를 EARDROP Wi-Fi에 연결하세요.") from None

    def status(self):
        try:
            value = json.loads(self._request("/status"))
            if (not isinstance(value, dict) or not isinstance(value.get("device_id"), str)
                    or not isinstance(value.get("firmware"), str)
                    or not isinstance(value.get("csrf"), str)
                    or not re.fullmatch(r"[0-9a-fA-F]{16,64}", value["csrf"])
                    or type(value.get("battery_mv")) is not int):
                raise ValueError
        except (ValueError, TypeError):
            raise DeviceError("기기 상태를 읽지 못했습니다. firmware-v0.4.0 이상인지 확인하세요.") from None
        return {key: value[key] for key in ("device_id", "firmware", "battery_mv", "csrf")}

    def send_server(self, mode, url, token, pin):
        try:
            parsed = urllib.parse.urlsplit(url)
            valid_url = (parsed.scheme == "https" and parsed.hostname and not parsed.username
                         and not parsed.password and not parsed.query and not parsed.fragment
                         and not any(c.isspace() for c in url) and parsed.port != 0)
        except (ValueError, TypeError):
            valid_url = False
        if (mode not in ("personal", "meeting") or not valid_url or not token
                or not re.fullmatch(r"[!-~]{1,256}", token)
                or not re.fullmatch(r"[0-9a-f]{64}", pin)):
            raise DeviceError("보낼 서버 주소·용도·토큰·인증서 지문을 확인하세요.")
        status = self.status()
        body = urllib.parse.urlencode({"t": status["csrf"], "mode": mode, "url": url,
                                       "token": token, "pin": pin}).encode()
        raw = self._request("/server", body, {"Content-Type": "application/x-www-form-urlencoded"})
        try:
            result = json.loads(raw)
            if not isinstance(result, dict) or result.get("ok") is not True:
                raise ValueError
        except (ValueError, TypeError):
            raise DeviceError("기기가 서버 설정을 저장하지 못했습니다. 설정 화면과 SD카드를 확인하세요.") from None

    def upload_firmware(self, data: bytes, digest: str):
        check_firmware(data, digest)
        status = self.status()
        if status["battery_mv"] < 3800:
            raise DeviceError("배터리를 확인할 수 없거나 3.8V 미만입니다. 충분히 충전한 뒤 다시 하세요.")
        boundary = "eardrop-" + secrets.token_hex(16)
        body = (f'--{boundary}\r\nContent-Disposition: form-data; name="firmware"; filename="firmware.bin"\r\n'
                'Content-Type: application/octet-stream\r\n\r\n').encode() + data + f'\r\n--{boundary}--\r\n'.encode()
        query = urllib.parse.urlencode({"t": status["csrf"], "sha": digest})
        raw = self._request("/fw?" + query, body,
                            {"Content-Type": "multipart/form-data; boundary=" + boundary}, timeout=120)
        if "갱신했어요" not in raw.decode("utf-8", "replace"):
            raise DeviceError("펌웨어 갱신 성공을 확인하지 못했습니다. 기기 화면을 확인하세요.")
