"""공개 GitHub 릴리즈의 앱 이미지와 해시를 검증한다. 다운로드와 기기 쓰기는 별도 단계다."""
import json
import re
import urllib.error
import urllib.parse
import urllib.request
from dataclasses import dataclass

from .device_setup import DeviceError, check_firmware, MAX_FIRMWARE_BYTES

REPOSITORY = "bigone-kcrew/eardrop-recorder"
RELEASES_URL = f"https://api.github.com/repos/{REPOSITORY}/releases?per_page=100"
_TAG = re.compile(r"firmware-v\d+\.\d+\.\d+")
_DOWNLOAD_HOSTS = {"github.com", "release-assets.githubusercontent.com", "objects.githubusercontent.com"}


class GitHubRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, req, fp, code, msg, headers, newurl):
        target = urllib.parse.urlsplit(newurl)
        if (target.scheme != "https" or target.hostname not in _DOWNLOAD_HOSTS
                or target.username or target.password or target.port not in (None, 443)):
            raise DeviceError("GitHub 다운로드가 허용되지 않은 주소로 이동했습니다.")
        return super().redirect_request(req, fp, code, msg, headers, newurl)


@dataclass(frozen=True)
class Firmware:
    tag: str
    sha256: str
    data: bytes


def download_release(opener=None) -> Firmware:
    opener = opener or urllib.request.build_opener(GitHubRedirect())

    def read(url, limit):
        accept = "application/vnd.github+json" if url == RELEASES_URL else "application/octet-stream"
        req = urllib.request.Request(url, headers={"User-Agent": "eardrop-pc", "Accept": accept})
        try:
            with opener.open(req, timeout=120) as response:
                data = response.read(limit + 1)
        except (OSError, ValueError, urllib.error.URLError):
            raise DeviceError("GitHub에서 펌웨어를 받지 못했습니다. 인터넷 연결과 릴리즈 상태를 확인하세요.") from None
        if len(data) > limit:
            raise DeviceError("펌웨어 다운로드 응답이 허용된 크기를 넘었습니다.")
        return data

    try:
        releases = json.loads(read(RELEASES_URL, 2 * 1024 * 1024))
        if not isinstance(releases, list):
            raise ValueError
        release = next((r for r in releases if isinstance(r, dict)
                        and _TAG.fullmatch(str(r.get("tag_name", "")))
                        and not r.get("draft") and not r.get("prerelease")
                        and {"firmware.bin", "firmware.sha256"} <= {
                            a.get("name") for a in r.get("assets", []) if isinstance(a, dict)}), None)
        if release is None:
            raise DeviceError("아직 내려받을 firmware.bin·firmware.sha256 릴리즈가 없습니다. 소스 ZIP으로는 갱신할 수 없습니다.")
        tag = release["tag_name"]
        root = f"https://github.com/{REPOSITORY}/releases/download/{tag}"
        digest = read(root + "/firmware.sha256", 512).decode("ascii").strip().lower()
        data = read(root + "/firmware.bin", MAX_FIRMWARE_BYTES)
        check_firmware(data, digest)
        return Firmware(tag, digest, data)
    except (ValueError, TypeError, KeyError, StopIteration, UnicodeError):
        raise DeviceError("GitHub 릴리즈 정보나 SHA-256 파일 형식을 읽지 못했습니다.") from None
