import threading
from dataclasses import replace
from datetime import datetime, timezone

from . import pipeline


def _sort_key(r):
    try:
        t = datetime.fromisoformat(r.start_iso)
        if t.tzinfo is None:
            t = t.replace(tzinfo=timezone.utc)
        return (0, t.timestamp(), r.rid)
    except (TypeError, ValueError):
        return (1, 0.0, r.start_iso + "|" + r.rid)


class Worker:
    """녹음을 한 번에 하나씩 백그라운드 스레드에서 처리한다."""

    def __init__(self, library, settings_provider, engine_factory):
        self._lib = library
        self._settings = settings_provider
        self._factory = engine_factory
        self._lock = threading.Lock()
        self._thread = None
        self._cancel = threading.Event()
        self._again = False  # 처리 중에 start_all 이 다시 불렸다: 끝난 뒤 '받음'을 다시 확인한다
        self._st = {"running": False, "rid": "", "stage": "", "progress": 0.0}

    def status(self) -> dict:
        with self._lock:
            return dict(self._st)

    def recover(self) -> None:
        for r in self._lib.list():
            if r.status == "processing":
                self._lib.set_status(r.rid, "failed", "앱이 종료되어 중단됨")
        try:
            out = (self._settings().output_dir or "").strip()
            if out:
                # 이름을 바꾸지 못해 임시 폴더 이름 그대로 결과로 등록된 폴더는 지우지 않는다
                pipeline.sweep_stale_tmp(out, protected={r.out_dir for r in self._lib.list() if r.out_dir})
        except Exception:
            pass

    def cancel(self) -> None:
        self._cancel.set()

    def join(self, timeout=None) -> None:
        t = self._thread
        if t is not None:
            t.join(timeout)

    def _pending(self, statuses, skip=()):
        recs = [r for r in self._lib.list() if r.status in statuses and r.rid not in skip]
        recs.sort(key=_sort_key)
        return [r.rid for r in recs]

    def start_all(self, include_failed=True) -> None:
        """'처리 시작'(실패 포함) 또는 '녹음을 받으면 바로 처리'(include_failed=False, '받음'만).
        이미 처리 중이면 지금 목록이 끝난 뒤 '받음'을 다시 확인하도록 예약한다."""
        self._start(self._pending(("received", "failed") if include_failed else ("received",)), rescan=True)

    def start_one(self, rid, format_choice=None) -> None:
        if format_choice not in (None, "memo", "lecture", "meeting"):
            raise ValueError("알 수 없는 문서 형식입니다.")
        self._start([rid], format_choice=format_choice)

    def _start(self, rids, rescan=False, format_choice=None) -> None:
        with self._lock:
            if self._st["running"]:
                if rescan:
                    self._again = True
                return
            if not rids:
                return
            self._again = False
            self._cancel.clear()
            self._st = {"running": True, "rid": rids[0], "stage": "", "progress": 0.0}
            self._thread = threading.Thread(target=self._run, args=(rids, format_choice), daemon=True)
            self._thread.start()

    def _set(self, **kw) -> None:
        with self._lock:
            self._st.update(kw)

    def _run(self, rids, format_choice=None) -> None:
        tried = set()
        try:
            while True:
                for rid in rids:
                    if self._cancel.is_set():
                        return
                    tried.add(rid)
                    self._one(rid, format_choice)
                if self._cancel.is_set():
                    return
                with self._lock:
                    if not self._again:
                        self._st = {"running": False, "rid": "", "stage": "", "progress": 0.0}
                        return
                    self._again = False
                # 처리 중에 도착한 녹음: '받음'만, 이번 실행에서 이미 다룬 것은 빼고
                rids = self._pending(("received",), skip=tried)
                format_choice = None
        finally:
            # 위에서 running=False 를 기록한 직후 새 실행(_start)이 시작됐을 수 있다: 그 상태를 덮어쓰지 않는다
            with self._lock:
                if self._thread is threading.current_thread():
                    self._st = {"running": False, "rid": "", "stage": "", "progress": 0.0}

    def _one(self, rid, format_choice=None) -> None:
        rec = self._lib.get(rid)
        if rec is None:
            return
        self._set(rid=rid, stage="", progress=0.0)
        try:
            s = self._settings()
            if format_choice:
                rec = replace(rec, mode="meeting" if format_choice == "meeting" else "personal")
                if format_choice != "meeting":
                    s = replace(s, personal_style=format_choice)
            try:
                engine_settings = replace(s, diar=s.diar_personal) if rec.mode == "personal" else s
                stt, diar = self._factory(engine_settings)
            except Exception as e:
                self._lib.set_status(rid, "failed", str(e) or "엔진을 준비하지 못했습니다.")
                return
            pipeline.process(rec, s, stt, diar, self._lib,
                             lambda st, p: self._set(stage=st, progress=p), self._cancel.is_set)
        except Exception as e:
            # process()가 보통 failed를 기록했다. 기록 자체가 실패했을 수 있으니 한 번 더 시도한다.
            try:
                cur = self._lib.get(rid)
                if cur is not None and cur.status == "processing":
                    self._lib.set_status(rid, "failed", str(e) or "처리에 실패했습니다.")
            except Exception:
                pass
