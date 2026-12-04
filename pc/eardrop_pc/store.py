import hashlib
import json
import sqlite3
import threading
from dataclasses import dataclass, field
from pathlib import Path

STATUSES = ("received", "processing", "done", "failed")


@dataclass
class Rec:
    rid: str
    mode: str
    start_iso: str
    duration_s: float
    wav_path: str
    status: str
    error: str
    meta: dict = field(default_factory=dict)
    out_dir: str = ""


_COLS = "rid, mode, start_iso, duration_s, wav_path, status, error, meta, out_dir"


class Library:
    """녹음 목록(SQLite). 호출마다 연결을 새로 열고 잠금으로 직렬화해 스레드에서 안전하다."""

    def __init__(self, db_path):
        self._path = Path(db_path)
        self._lock = threading.Lock()
        self._path.parent.mkdir(parents=True, exist_ok=True)
        with self._lock, self._conn() as c:
            c.execute(
                "CREATE TABLE IF NOT EXISTS recordings (rid TEXT PRIMARY KEY, mode TEXT, start_iso TEXT,"
                " duration_s REAL, wav_path TEXT, status TEXT, error TEXT, meta TEXT, out_dir TEXT DEFAULT '')")

    def _conn(self):
        return _Conn(self._path)

    @staticmethod
    def _rec(row) -> Rec:
        return Rec(row[0], row[1], row[2], row[3], row[4], row[5], row[6], json.loads(row[7]), row[8])

    def add(self, meta: dict, wav_path: str) -> str:
        """등록하고 목록 키(rid)를 돌려준다. 같은 recording_id·같은 용도가 이미 있으면 그대로 둔다(멱등).

        같은 recording_id 가 다른 용도로 이미 있으면(예: 같은 파일을 개인·회의로 각각 올림) '<용도>-<id>'
        키로 따로 등록한다(64자를 넘으면 해시로 줄임). 기존 DB 구조는 그대로라 옮기기가 필요 없다."""
        try:
            dur = float(meta.get("duration_s") or 0)
        except (TypeError, ValueError):
            dur = 0.0
        start = meta.get("start") if meta.get("time_valid", True) else meta.get("received_at")
        rid, mode = meta["recording_id"], meta.get("mode", "")
        alt = f"{mode}-{rid}"
        if len(alt) > 64:
            alt = f"{mode}-" + hashlib.sha256(rid.encode("utf-8")).hexdigest()[:32]
        with self._lock, self._conn() as c:
            for key in (rid, alt):
                row = c.execute("SELECT mode FROM recordings WHERE rid=?", (key,)).fetchone()
                if row is None:
                    c.execute(
                        "INSERT INTO recordings (rid, mode, start_iso, duration_s, wav_path, status, error, meta, out_dir)"
                        " VALUES (?,?,?,?,?,'received','',?,'')",
                        (key, mode, str(start or meta.get("start") or ""), dur,
                         wav_path, json.dumps(meta, ensure_ascii=False)))
                    return key
                if row[0] == mode:
                    return key
        raise ValueError(f"목록에 등록할 키를 정하지 못했습니다: {rid}")

    def get(self, rid):
        with self._lock, self._conn() as c:
            row = c.execute(f"SELECT {_COLS} FROM recordings WHERE rid=?", (rid,)).fetchone()
        return self._rec(row) if row else None

    def list(self) -> list:
        with self._lock, self._conn() as c:
            rows = c.execute(f"SELECT {_COLS} FROM recordings ORDER BY start_iso DESC, rid").fetchall()
        return [self._rec(r) for r in rows]

    def set_status(self, rid, status, error="") -> None:
        if status not in STATUSES:
            raise ValueError("알 수 없는 상태: " + str(status))
        with self._lock, self._conn() as c:
            c.execute("UPDATE recordings SET status=?, error=? WHERE rid=?", (status, error, rid))

    def set_output(self, rid: str, path: str) -> None:
        with self._lock, self._conn() as c:
            c.execute("UPDATE recordings SET out_dir=? WHERE rid=?", (path, rid))


class _Conn:
    """with 블록이 끝나면 커밋하고 연결을 닫는다."""

    def __init__(self, path):
        self._c = sqlite3.connect(path)

    def __enter__(self):
        return self._c

    def __exit__(self, et, ev, tb):
        try:
            if et is None:
                self._c.commit()
            else:
                self._c.rollback()
        finally:
            self._c.close()
        return False
