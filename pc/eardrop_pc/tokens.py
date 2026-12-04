import hashlib
import hmac
import json
import os
import secrets
import tempfile
import threading
from datetime import datetime, timezone
from pathlib import Path

MODES = ("personal", "meeting")


class TokenFileError(RuntimeError):
    """토큰 파일이 있는데 읽을 수 없다. 덮어쓰면 연결된 기기의 토큰이 모두 사라지므로 바꾸지 않는다."""


def _hash(token: str) -> str:
    return hashlib.sha256(token.encode("utf-8")).hexdigest()


class TokenStore:
    def __init__(self, path):
        self._path = Path(path)
        self._lock = threading.Lock()

    def _read(self) -> list[dict]:
        """파일이 없을 때만 빈 목록. 손상·읽기 실패는 TokenFileError(빈 목록으로 보고 덮어쓰지 않는다)."""
        try:
            data = json.loads(self._path.read_text(encoding="utf-8"))
        except FileNotFoundError:
            return []
        except (OSError, ValueError) as e:
            raise TokenFileError(self._msg()) from e
        if not isinstance(data, list) or not all(isinstance(i, dict) for i in data):
            raise TokenFileError(self._msg())
        return data

    def _msg(self) -> str:
        return (f"토큰 파일({self._path})을 읽을 수 없습니다(손상되었거나 다른 프로그램이 쓰고 있음). "
                "연결된 기기의 토큰을 지키기 위해 아무것도 바꾸지 않았습니다. 잠시 뒤 다시 시도하고, "
                "계속되면 그 파일을 확인해 주세요.")

    def _write(self, items: list[dict]) -> None:
        self._path.parent.mkdir(parents=True, exist_ok=True)
        fd, tmp = tempfile.mkstemp(dir=self._path.parent, prefix=self._path.name + ".", suffix=".tmp")
        try:
            with os.fdopen(fd, "w", encoding="utf-8") as f:
                json.dump(items, f, ensure_ascii=False, indent=2)
            os.replace(tmp, self._path)
        except BaseException:
            if os.path.exists(tmp):
                os.unlink(tmp)
            raise

    def create(self, mode: str, label: str) -> str:
        if mode not in MODES:
            raise ValueError("용도는 personal 또는 meeting 이어야 합니다")
        token = secrets.token_urlsafe(32)
        while token.startswith("-"):  # 명령줄(send_wav --token -…)에서 옵션으로 읽히지 않게
            token = secrets.token_urlsafe(32)
        with self._lock:
            items = self._read()
            items.append({
                "label": label,
                "mode": mode,
                "sha256": _hash(token),
                "created": datetime.now(timezone.utc).isoformat(timespec="seconds"),
            })
            self._write(items)
        return token

    def verify(self, token: str):
        try:
            return self.lookup(token)
        except TokenFileError:
            return None  # 읽지 못하면 거부

    def lookup(self, token: str):
        """토큰의 용도(personal/meeting) 또는 None. 토큰 파일을 읽지 못하면 TokenFileError
        (수신 쪽은 이것을 '잠시 뒤 다시'(503)로 답해, 기기가 인증 실패로 멈추지 않고 다시 보낸다)."""
        if not token:
            return None
        digest = _hash(token)
        found = None
        items = self._read()
        for it in items:  # no early exit: constant-ish work
            if hmac.compare_digest(it.get("sha256", ""), digest):
                found = it.get("mode")
        return found

    def revoke(self, label: str) -> bool:
        with self._lock:
            items = self._read()
            kept = [i for i in items if i.get("label") != label]
            if len(kept) == len(items):
                return False
            self._write(kept)
            return True

    def list(self) -> list[dict]:
        return [{"label": i.get("label"), "mode": i.get("mode"), "created": i.get("created")}
                for i in self._read()]
