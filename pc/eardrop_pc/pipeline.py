"""녹음 한 건을 전사 -> 화자 구분 -> 요약 -> 저장 순서로 처리해 회의록 폴더를 만든다.

실패 정책: process()는 상태를 failed(한국어 사유)로 기록한 뒤 예외를 다시 던진다(RuntimeError).
호출자(Worker)가 잡아서 다음 녹음으로 넘어간다.
"""
import json
import logging
import math
import os
import secrets
import shutil
import tempfile
import time
from datetime import datetime
from pathlib import Path
from typing import Callable

from . import edits as edits_mod
from . import llm
from .merge import Utterance, assign_speakers
from .minutes import render_csv, render_html, render_md
from .minutes.model import Minutes

log = logging.getLogger("eardrop_pc")

class Cancelled(RuntimeError):
    pass


def _atomic_text(path: Path, text: str, encoding: str = "utf-8", newline=None) -> None:
    fd, tmp = tempfile.mkstemp(dir=str(path.parent), suffix=".tmp")
    try:
        with os.fdopen(fd, "w", encoding=encoding, newline=newline) as f:
            f.write(text)
        os.replace(tmp, path)
    except BaseException:
        try:
            os.unlink(tmp)
        except OSError:
            pass
        raise


def _start_time(rec) -> datetime:
    for v in (rec.start_iso, (rec.meta or {}).get("received_at")):
        try:
            return datetime.fromisoformat(str(v))
        except (TypeError, ValueError):
            continue
    return datetime.now()


def _default_title(mode: str, t: datetime, style="memo") -> str:
    prefix = ("강연 " if style == "lecture" else "음성 메모 ") if mode == "personal" else "회의 "
    return prefix + t.strftime("%Y-%m-%d %H:%M")


def llm_args(s) -> dict:
    """설정에서 공급자별 추가 본문·대기 시간·추가 헤더를 꺼낸다(요약과 연결 시험이 같이 쓴다)."""
    preset = llm.PRESETS.get(s.llm_provider, llm.PRESETS["custom"])
    header = (s.llm_header_name, s.llm_header_value) if s.llm_header_name else None
    return {"timeout": s.llm_timeout, "extra": dict(preset["extra"]), "header": header}


def summarize_for(s, utts, mode="meeting") -> dict:
    return llm.summarize(s.llm_url, s.llm_key, s.llm_model, utts,
                         mode=mode, style=s.personal_style, **llm_args(s))


def _render_all(data: dict, e: edits_mod.Edits) -> "tuple[str, str, str]":
    """(minutes.md, minutes.html, transcript.csv) 내용. 회의 정보(e.info)의 제목이 있으면 그 제목을 쓴다."""
    orig = [Utterance(u["start"], u["end"], u["speaker"], u["text"]) for u in data["utterances"]]
    base_names = {int(k): v for k, v in (data.get("speaker_names") or {}).items()}

    def mk(utts, names):
        return Minutes(title=data["title"], mode=data["mode"], start_iso=data["start_iso"],
                       duration_s=data["duration_s"], utterances=utts,
                       markers=list(data.get("markers") or []), speaker_names=names,
                       summary=data.get("summary"), audio_rel=data.get("audio_rel"), info=dict(e.info),
                       groups=list(e.groups), roles=dict(e.roles), personal_style=data.get("personal_style", "memo"))

    html = render_html.render(mk(orig, base_names), e)
    final = mk(edits_mod.apply(orig, e), {**base_names, **e.names})
    return render_md.render(final), html, render_csv.render(final)


def csv_text(folder: Path) -> str:
    """transcript.json + 수정 내용으로 만든 CSV 내용(BOM 없음). 파일이 없는 예전 폴더용."""
    folder = Path(folder)
    data = json.loads((folder / "transcript.json").read_text(encoding="utf-8"))
    return _render_all(data, edits_mod.load(folder))[2]


def _write_csv(path: Path, text: str) -> None:
    # 엑셀이 한글을 알아보도록 BOM, 줄 끝은 csv 모듈이 만든 CRLF 그대로(newline="")
    _atomic_text(path, text, encoding="utf-8-sig", newline="")


def rerender(folder: Path, s=None) -> None:
    """저장된 transcript.json과 수정 내용으로 minutes.md/html·transcript.csv만 다시 쓴다(전사·LLM 없음).

    transcript.json 은 고치지 않고, 회의 정보의 제목이 바뀌어도 폴더 이름은 그대로 둔다."""
    folder = Path(folder)
    data = json.loads((folder / "transcript.json").read_text(encoding="utf-8"))
    md, html, csv = _render_all(data, edits_mod.load(folder))
    _atomic_text(folder / "minutes.md", md)
    _atomic_text(folder / "minutes.html", html)
    _write_csv(folder / "transcript.csv", csv)


TMP_PREFIX = ".eardrop-tmp-"
KEEP_MARK = ".eardrop-keep"  # 이름 변경에 실패해 결과로 남긴 임시 폴더 표시(정리 대상 아님)
_RENAME_TRIES = 6
_RENAME_DELAY = 0.5  # 초. OneDrive·백신이 방금 쓴 파일을 잠깐 잡고 있는 경우를 기다린다


def _norm(p) -> str:
    return os.path.normcase(os.path.abspath(str(p)))


def sweep_stale_tmp(out_dir, protected=()) -> None:
    """앱이 강제 종료되어 남은 임시 폴더(.eardrop-tmp-*)만 지운다.

    결과로 남긴 폴더는 둔다: KEEP_MARK 가 있거나, 목록(Library)이 결과 폴더로 가리키는 경로(protected)."""
    keep = {_norm(p) for p in protected if p}
    try:
        for p in Path(out_dir).iterdir():
            if (p.name.startswith(TMP_PREFIX) and p.is_dir() and not p.is_symlink()
                    and not (p / KEEP_MARK).exists() and _norm(p) not in keep):
                shutil.rmtree(p, ignore_errors=True)
    except OSError:
        pass


def _write_keep_mark(folder: Path) -> None:
    """결과로 남긴 임시 폴더에 표시를 쓴다. 한 번 더 시도하고, 그래도 안 되면 경고만 남긴다
    (목록이 이 폴더를 결과로 가리키므로 다음 실행의 정리(sweep_stale_tmp)에서도 지워지지 않는다)."""
    for _ in range(2):
        try:
            (folder / KEEP_MARK).write_bytes(b"")
            return
        except OSError as e:
            err = e
    log.warning("결과 폴더 표시(%s)를 쓰지 못했습니다(%s): %s — 목록에 결과로 등록되어 있어 지우지 않습니다.",
                KEEP_MARK, err, folder)


def _final_dir(out: Path, t: datetime, mode: str) -> Path:
    base = f"{t.strftime('%Y-%m-%d_%H%M')}_{'개인' if mode == 'personal' else '회의'}"
    d, n = out / base, 1
    while d.exists():
        n += 1
        d = out / f"{base}-{n}"
    return d


def _make_tmp(out: Path, rid: str) -> Path:
    """os.mkdir 로 만든다(상속 권한·ACL). mkdtemp 의 본인 전용 권한이 최종 폴더에 남지 않게 한다."""
    while True:
        p = out / f"{TMP_PREFIX}{rid}-{secrets.token_hex(4)}"
        try:
            os.mkdir(p)
            return p
        except FileExistsError:
            continue


def _clean_markers(raw) -> "tuple[list, int]":
    """숫자(유한값)만 남긴다. (남은 목록, 뺀 개수)."""
    if raw is None:
        return [], 0
    if not isinstance(raw, list):
        return [], 1
    ok = [x for x in raw if isinstance(x, (int, float)) and not isinstance(x, bool) and math.isfinite(x)]
    return ok, len(raw) - len(ok)


def process(rec, s, stt, diar, library, on_progress: Callable[[str, float], None],
            cancel: Callable[[], bool]) -> Path:
    tmp = None
    library.set_status(rec.rid, "processing", "")
    try:
        if not (s.output_dir or "").strip():
            raise RuntimeError("출력 폴더가 설정되지 않았습니다. 설정에서 폴더를 지정해 주세요.")
        out = Path(s.output_dir)
        try:
            out.mkdir(parents=True, exist_ok=True)
            tmp = _make_tmp(out, rec.rid)
        except OSError:
            raise RuntimeError(f"출력 폴더를 만들거나 쓸 수 없습니다: {out}") from None

        def check():
            if cancel():
                raise Cancelled("취소됨")

        warnings: "list[str]" = []
        markers, dropped = _clean_markers((rec.meta or {}).get("markers"))  # 전사 전에 검사
        if dropped:
            warnings.append(f"숫자가 아닌 표시(마커) 값 {dropped}개를 뺐습니다.")
        check()
        on_progress("전사", 0.0)
        segs = stt.transcribe(rec.wav_path, lambda p: on_progress("전사", p), cancel)
        check()
        on_progress("전사", 1.0)
        on_progress("화자 구분", 0.0)
        turns = ([] if rec.mode == "personal" and s.diar_personal == "none" else
                 diar.diarize(rec.wav_path, lambda p: on_progress("화자 구분", p), cancel))
        check()
        # 개인 기록은 연속 발화를 합치지 않아 긴 강연도 구간별 시각·교정을 유지한다.
        utts = assign_speakers(segs, turns, merge_adjacent=rec.mode != "personal")
        on_progress("화자 구분", 1.0)

        t = _start_time(rec)
        summary = None
        on_progress("요약", 0.0)
        if (s.llm_url or "").strip() and utts:
            try:
                summary = summarize_for(s, utts, rec.mode)
            except llm.LlmError as e:
                warnings.append(f"요약을 만들지 못했습니다: {e}")
        check()
        on_progress("요약", 1.0)

        on_progress("저장", 0.0)
        title = (summary or {}).get("title", "").strip() or _default_title(rec.mode, t, s.personal_style)
        audio_rel = "audio.wav" if s.copy_audio else None
        data = {
            "rid": rec.rid, "title": title, "mode": rec.mode, "start_iso": rec.start_iso,
            "personal_style": s.personal_style,
            "duration_s": rec.duration_s, "markers": markers,
            "speaker_names": {}, "summary": summary, "audio_rel": audio_rel, "warnings": warnings,
            "segments": [{"start": x.start, "end": x.end, "text": x.text} for x in segs],
            "utterances": [{"start": u.start, "end": u.end, "speaker": u.speaker, "text": u.text}
                           for u in utts],
        }
        md, html, csv = _render_all(data, edits_mod.Edits())
        (tmp / "minutes.md").write_text(md, encoding="utf-8")
        (tmp / "minutes.html").write_text(html, encoding="utf-8")
        _write_csv(tmp / "transcript.csv", csv)
        (tmp / "transcript.json").write_text(json.dumps(data, ensure_ascii=False, indent=2),
                                             encoding="utf-8")
        if s.copy_audio:
            shutil.copyfile(rec.wav_path, tmp / "audio.wav")
        check()
        final = None
        for i in range(_RENAME_TRIES):
            cand = _final_dir(out, t, rec.mode)
            try:
                os.rename(tmp, cand)
                final = cand
                break
            except OSError:
                if i + 1 < _RENAME_TRIES:
                    time.sleep(_RENAME_DELAY)
        if final is None:
            # 한 시간 걸린 결과를 버리지 않는다: 임시 폴더를 그대로 결과로 등록한다
            kept, tmp = tmp, None
            _write_keep_mark(kept)
            on_progress("저장", 1.0)
            library.set_output(rec.rid, str(kept))
            library.set_status(rec.rid, "done",
                               "결과 폴더의 이름을 바꾸지 못해(OneDrive·백신 등이 파일을 쓰는 중일 수 있음) "
                               f"임시 폴더에 그대로 두었습니다: {kept} — 폴더 이름은 직접 바꿔도 됩니다.")
            return kept
        tmp = None
        on_progress("저장", 1.0)
        try:
            library.set_output(rec.rid, str(final))
            library.set_status(rec.rid, "done", "")
        except BaseException:
            # 되돌리기: 이름 변경 뒤 기록에 실패하면 고아 폴더가 남지 않도록 지운다.
            shutil.rmtree(final, ignore_errors=True)
            raise
        return final
    except Exception as e:
        reason = "취소됨" if isinstance(e, Cancelled) else (str(e) or type(e).__name__)
        library.set_status(rec.rid, "failed", reason)
        raise
    finally:
        if tmp is not None:
            shutil.rmtree(tmp, ignore_errors=True)
