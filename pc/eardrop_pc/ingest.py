import hashlib
import json
import logging
import os
import re
import shutil
import tempfile
import threading
import time
from datetime import datetime, timezone
from pathlib import Path

from .tokens import TokenFileError

log = logging.getLogger("eardrop_pc")
TOKEN_WARN_EVERY_S = 60  # 토큰 파일을 읽지 못할 때 콘솔 경고 간격

MAX_CHUNK = 10 * 1024 * 1024  # 이 크기 이상의 본문은 413
PARTIAL_MAX_AGE_S = 14 * 24 * 3600  # 명세 5절: 미완료 업로드 14일 보관
_RID = re.compile(r"[0-9A-Za-z_-]{1,64}")
_SHA = re.compile(r"[0-9a-fA-F]{64}")
_UID = re.compile(r"[0-9a-f]{32}")


class ReceiveStatus:
    """Accepted uploads only; progress is transient and never contains credentials."""
    def __init__(self, clock=time.monotonic, timeout=60):
        self._clock, self._timeout = clock, timeout
        self._lock = threading.Lock()
        self._items = {}

    def start(self, uid, mode, total, received, done):
        with self._lock:
            if len(self._items) >= 32 and uid not in self._items:
                del self._items[min(self._items, key=lambda k: self._items[k]['updated'])]
            self._items[uid] = {'mode': mode, 'total': total, 'received': received,
                                'state': 'done' if done else 'receiving', 'updated': self._clock()}

    def progress(self, uid, received):
        with self._lock:
            item = self._items.get(uid)
            if item and item['state'] != 'done':
                item.update(received=received, state='receiving', updated=self._clock())

    def finish(self, uid, success):
        with self._lock:
            item = self._items.get(uid)
            if item:
                item.update(state='done' if success else 'failed', updated=self._clock())

    def snapshot(self):
        with self._lock:
            now = self._clock()
            out = []
            for item in sorted(self._items.values(), key=lambda v: v['updated'], reverse=True):
                row = {k: item[k] for k in ('mode', 'total', 'received', 'state')}
                if row['state'] == 'receiving' and now - item['updated'] >= self._timeout:
                    row['state'] = 'interrupted'
                out.append(row)
            return out


class Ingest:
    """녹음기 업로드 수신(HTTP 없음). 진행 상태는 root/.partial/<upload_id>.json + .part 에 두고,
    완료되면 root/<mode>/<rid>.json·.wav 로 옮긴 뒤 진행 상태를 지운다. 완료된 건에 다시 온 start·PUT·finish 는
    완료 파일로 답한다(upload_id 는 용도·recording_id 로 정해지므로 같은 값을 다시 찾을 수 있다)."""

    def __init__(self, root, tokens, library, clock=time.time):
        self.root = Path(root)
        self.tokens = tokens
        self.library = library
        self._lock = threading.Lock()
        self.receive_status = ReceiveStatus()
        self._clock = clock
        self._token_warned = None  # 마지막 경고 시각
        self._partial = self.root / ".partial"
        self._partial.mkdir(parents=True, exist_ok=True)
        self._cleanup_partials()

    def _cleanup_partials(self):
        """시작할 때 .partial 정리: 완료 표시만 남은 상태 파일, 그리고 마지막 활동(수정 시각)이 PARTIAL_MAX_AGE_S
        보다 오래된 미완료 업로드(상태 + .part)와 짝 없는 .part·.tmp 를 지운다. 완료된 녹음(root/<mode>/)은 건드리지 않는다."""
        cutoff = self._clock() - PARTIAL_MAX_AGE_S
        groups = {}
        try:
            for p in self._partial.iterdir():
                if p.is_file() and not p.is_symlink():
                    groups.setdefault(p.name.split(".", 1)[0], []).append(p)
        except OSError:
            return
        for stem, files in groups.items():
            done = False
            try:
                done = json.loads((self._partial / (stem + ".json")).read_text(encoding="utf-8")).get("done") is True
            except (OSError, ValueError, AttributeError):
                pass
            try:
                last = max(f.stat().st_mtime for f in files)
            except OSError:
                continue
            if done or last < cutoff:
                for f in files:
                    try:
                        f.unlink()
                    except OSError:
                        pass

    # ---- 공통 ----
    def check(self, mode, token):
        """본문을 읽기 전에 HTTP 계층이 부르는 인증 검사. 문제없으면 None, 아니면 (코드, 본문)."""
        return self._auth(mode, token)

    def _auth(self, mode, token):
        if mode not in ("personal", "meeting"):
            return 404, {"error": "not_found"}
        try:
            owner = self.tokens.lookup(token or "")
        except TokenFileError as e:
            now = self._clock()
            if self._token_warned is None or now - self._token_warned >= TOKEN_WARN_EVERY_S:
                self._token_warned = now
                log.warning("[경고] 기기 업로드를 잠시 거절했습니다(503). %s", e)
            return 503, {"error": "unavailable"}  # 토큰 파일을 잠깐 읽지 못함: 기기가 잠시 뒤 다시 보낸다
        if owner is None:
            return 401, {"error": "unauthorized"}
        if owner != mode:
            return 403, {"error": "forbidden"}
        return None

    def _state_path(self, uid):
        return self._partial / (uid + ".json")

    def _part_path(self, uid):
        return self._partial / (uid + ".part")

    def _load(self, mode, uid):
        if not isinstance(uid, str) or not _UID.fullmatch(uid):
            return None
        try:
            st = json.loads(self._state_path(uid).read_text(encoding="utf-8"))
        except (OSError, ValueError):
            return None
        return st if st.get("mode") == mode else None

    def _save(self, uid, st):
        fd, tmp = tempfile.mkstemp(dir=self._partial, suffix=".tmp")
        try:
            with os.fdopen(fd, "w", encoding="utf-8") as f:
                json.dump(st, f, ensure_ascii=False)
            os.replace(tmp, self._state_path(uid))
        except BaseException:
            if os.path.exists(tmp):
                os.unlink(tmp)
            raise

    def _received(self, uid, st):
        if st["done"]:
            return st["total"]
        try:
            return self._part_path(uid).stat().st_size
        except OSError:
            return 0

    def _discard(self, uid):
        for p in (self._state_path(uid), self._part_path(uid)):
            try:
                p.unlink()
            except OSError:
                pass

    @staticmethod
    def _uid_for(mode, rid):
        return hashlib.sha256(f"{mode}/{rid}".encode("utf-8")).hexdigest()[:32]

    def _completed(self, mode, rid):
        """완료되어 root/<mode>/ 로 옮겨진 녹음의 (메타, 크기). 없으면 None."""
        d = self.root / mode
        try:
            meta = json.loads((d / (rid + ".json")).read_text(encoding="utf-8"))
            size = (d / (rid + ".wav")).stat().st_size
        except (OSError, ValueError):
            return None
        return (meta, size) if isinstance(meta, dict) else None

    def _completed_by_uid(self, mode, uid):
        """진행 상태가 지워진(완료된) 업로드를 upload_id 로 찾는다. (rid, 메타, 크기) 또는 None."""
        if mode not in ("personal", "meeting") or not isinstance(uid, str) or not _UID.fullmatch(uid):
            return None
        try:
            rids = [p.stem for p in (self.root / mode).glob("*.json")]
        except OSError:
            return None
        for rid in rids:
            if self._uid_for(mode, rid) == uid:
                c = self._completed(mode, rid)
                if c is not None:
                    return (rid,) + c
        return None

    def _register(self, mode, rid, meta):
        # 완료 직후 중단된 경우 등록을 마저 한다(같은 용도·recording_id 가 이미 있으면 Library.add 가 그대로 둔다)
        self.library.add(dict(meta, recording_id=rid, mode=mode), str(self.root / mode / (rid + ".wav")))

    def _finish_completed(self, mode, uid, sha):
        c = self._completed_by_uid(mode, uid)
        if c is None:
            return 410, {"error": "gone"}
        rid, meta, _size = c
        if sha != str(meta.get("sha256", "")).lower():
            return 422, {"error": "sha256_mismatch"}
        self._register(mode, rid, meta)
        return 200, {"ok": True}

    @staticmethod
    def _hash_file(path):
        h = hashlib.sha256()
        with open(path, "rb") as f:
            for blk in iter(lambda: f.read(1 << 20), b""):
                h.update(blk)
        return h.hexdigest()

    def _find(self, mode, rid):
        for p in self._partial.glob("*.json"):
            try:
                st = json.loads(p.read_text(encoding="utf-8"))
            except (OSError, ValueError):
                continue
            if st.get("mode") == mode and st.get("rid") == rid:
                return p.stem, st
        return None, None

    # ---- 동작 ----
    def start(self, mode, token, meta):
        err = self._auth(mode, token)
        if err:
            return err
        try:
            rid, sha, total = meta["recording_id"], meta["sha256"], meta["total_bytes"]
        except (TypeError, KeyError):
            return 400, {"error": "bad_meta"}
        if (not isinstance(rid, str) or not _RID.fullmatch(rid) or not isinstance(sha, str) or not _SHA.fullmatch(sha)
                or isinstance(total, bool) or not isinstance(total, (int, str)) or not _is_int(total) or int(total) < 0):
            return 400, {"error": "bad_meta"}
        sha, total = sha.lower(), int(total)
        with self._lock:
            uid, st = self._find(mode, rid)
            if uid:
                if st["sha256"] != sha:
                    return 409, {"error": "id_conflict"}
                return 200, {"upload_id": uid, "offset": self._received(uid, st), "done": st["done"]}
            c = self._completed(mode, rid)
            if c is not None:
                meta_done, size = c
                if str(meta_done.get("sha256", "")).lower() != sha:
                    return 409, {"error": "id_conflict"}
                self._register(mode, rid, meta_done)
                return 200, {"upload_id": self._uid_for(mode, rid), "offset": size, "done": True}
            uid = self._uid_for(mode, rid)
            self._part_path(uid).write_bytes(b"")
            self._save(uid, {"mode": mode, "rid": rid, "sha256": sha, "total": total, "done": False, "meta": meta})
            return 200, {"upload_id": uid, "offset": 0, "done": False}

    def put(self, mode, token, upload_id, offset, body):
        err = self._auth(mode, token)
        if err:
            return err
        n = len(body)
        if n >= MAX_CHUNK:
            return 413, {"error": "too_large"}
        with self._lock:
            st = self._load(mode, upload_id)
            if st is None:
                c = self._completed_by_uid(mode, upload_id)
                return (410, {"error": "gone"}) if c is None else (200, {"received": c[2]})
            if st["done"]:
                return 200, {"received": st["total"]}
            got = self._received(upload_id, st)
            if offset == got:
                if got + n > st["total"]:
                    return 400, {"error": "beyond_total"}
                with open(self._part_path(upload_id), "ab") as f:
                    f.write(body)
                return 200, {"received": got + n}
            if isinstance(offset, int) and 0 <= offset and offset + n <= got:
                return 200, {"received": got}  # 이미 받은 조각
            return 409, {"offset": got}

    def finish(self, mode, token, upload_id, sha):
        err = self._auth(mode, token)
        if err:
            return err
        if not isinstance(sha, str):
            return 400, {"error": "bad_body"}
        sha = sha.lower()
        with self._lock:
            st = self._load(mode, upload_id)
            if st is None:
                return self._finish_completed(mode, upload_id, sha)
            if sha != st["sha256"]:
                if not st["done"]:
                    self._discard(upload_id)  # 받은 내용을 버려 다음 start 가 0 부터 다시 받게 한다
                return 422, {"error": "sha256_mismatch"}  # 명세 2절: 해시 불일치는 완료 여부와 상관없이 422
            if st["done"]:
                return self._finish_done(mode, st)
            got = self._received(upload_id, st)
            if got != st["total"]:
                return 409, {"offset": got}
        # 전체 해시는 전역 잠금 밖에서 한다(큰 파일이면 수 초). 총량을 다 받았으므로 더 붙지 않는다.
        busy = False
        try:
            digest = self._hash_file(self._part_path(upload_id))
        except FileNotFoundError:
            digest = None  # 같은 업로드의 다른 finish 가 먼저 끝내 .part 를 옮겼다: 아래에서 그 결과로 답한다
        except PermissionError:
            digest, busy = None, True  # 윈도우: 다른 finish 가 옮기는 중이거나 백신이 잡고 있다
        with self._lock:
            st = self._load(mode, upload_id)  # 그사이 같은 업로드의 finish 가 끝났을 수 있다
            if st is None:
                return self._finish_completed(mode, upload_id, sha)
            if st["done"]:
                return self._finish_done(mode, st)
            if digest is not None and digest != sha:
                # 받은 바이트가 틀렸다: 버리지 않으면 다음 start 가 offset=total 을 돌려줘 422 가 끝없이 반복된다
                self._discard(upload_id)
                return 422, {"error": "sha256_mismatch"}
            if busy:
                return 503, {"error": "busy"}  # 기기는 5xx 를 잠시 뒤 다시 보낸다
            if digest is None:
                return 409, {"offset": self._received(upload_id, st)}
            got = self._received(upload_id, st)
            if got != st["total"]:
                return 409, {"offset": got}
            dst_dir = self.root / mode
            wav = dst_dir / (st["rid"] + ".wav")
            dst_dir.mkdir(parents=True, exist_ok=True)
            st["received_at"] = datetime.now(timezone.utc).astimezone().isoformat(timespec="seconds")
            meta = self._final_meta(st)
            (dst_dir / (st["rid"] + ".json")).write_text(json.dumps(meta, ensure_ascii=False), encoding="utf-8")  # 메타 먼저
            shutil.move(str(self._part_path(upload_id)), str(wav))  # 음성은 마지막에
            st["done"] = True
            self._save(upload_id, st)  # 여기서 멈춰도 다음 요청·다음 시작이 완료로 마무리한다
            self.library.add(meta, str(wav))
            self._discard(upload_id)  # 진행 상태는 더 필요 없다(완료 파일로 답한다)
            return 200, {"ok": True}

    def _finish_done(self, mode, st):
        """완료 표시까지 쓰고 진행 상태를 지우기 전에 멈춘 경우(남은 상태 파일은 다음 시작 때 지운다)."""
        self._register(mode, st["rid"], self._final_meta(st))
        return 200, {"ok": True}

    @staticmethod
    def _final_meta(st):
        meta = dict(st["meta"])
        meta["mode"] = st["mode"]  # 용도는 토큰·경로로 정해진다(메타에 없거나 달라도)
        if meta.get("time_valid") is False and "received_at" not in meta:
            meta["received_at"] = st.get("received_at", "")
        return meta


def _is_int(v):
    try:
        int(v)
        return True
    except (TypeError, ValueError):
        return False
