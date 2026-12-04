import json
import os
import re
import tempfile
from dataclasses import dataclass, field, replace
from pathlib import Path

from .merge import Utterance

MAX_NAME = 40
# 회의 정보(사용자가 회의록 화면에서 입력): 키별 최대 글자 수
INFO_CAPS = {"title": 200, "location": 200, "attendees": 1000, "memo": 5000}
_ONE_LINE = ("title", "location")
_INFO_CTRL = re.compile(r"[\x00-\x08\x0b-\x1f\x7f]")
# 앞뒤에서 지우는 공백: Python str.strip() 의 공백 ∪ JS trim() 의 공백(U+FEFF). assets.JS TRIM_RE 와 같은 집합.
TRIM_CHARS = ("\t\n\x0b\x0c\r\x1c\x1d\x1e\x1f \x85\xa0\u1680"
              + "".join(chr(c) for c in range(0x2000, 0x200B))
              + "\u2028\u2029\u202f\u205f\u3000\ufeff")


def trim(s: str) -> str:
    return s.strip(TRIM_CHARS)


@dataclass
class Edits:
    names: "dict[int, str]" = field(default_factory=dict)
    moves: "dict[int, int]" = field(default_factory=dict)
    info: "dict[str, str]" = field(default_factory=dict)


def clean_info(raw) -> "dict[str, str]":
    """회의 정보 정규화: 아는 키의 문자열만, 제어 문자 제거, 길이 제한, 빈 값은 뺀다.

    제목·장소는 한 줄(줄바꿈→공백), 참석자·메모는 줄바꿈(\\n)을 유지한다. assets.JS cleanInfo 와 같은 규칙.
    """
    if not isinstance(raw, dict):
        return {}
    out = {}
    for k, cap in INFO_CAPS.items():
        v = raw.get(k)
        if not isinstance(v, str):
            continue
        v = v.replace("\r\n", "\n").replace("\r", "\n").replace("\t", " ")
        if k in _ONE_LINE:
            v = v.replace("\n", " ")
        v = trim(trim(_INFO_CTRL.sub("", v))[:cap])
        if v:
            out[k] = v
    return out


def parse_attendees(text: str) -> "list[str]":
    """참석자 입력(쉼표·줄바꿈 구분)을 이름 목록으로."""
    return [trim(x) for x in re.split(r"[,\n]", text or "") if trim(x)]


def _read_map(path: Path) -> "dict[int, object]":
    try:
        raw = json.loads(path.read_text(encoding="utf-8"))
        if not isinstance(raw, dict):
            return {}
        return {int(k): v for k, v in raw.items()}
    except (OSError, ValueError, TypeError):
        return {}


def load(folder: Path) -> Edits:
    folder = Path(folder)
    names = {k: v for k, v in _read_map(folder / "speakers.json").items()
             if isinstance(v, str)}
    moves = {k: v for k, v in _read_map(folder / "edits.json").items()
             if isinstance(v, int) and not isinstance(v, bool) and k >= 0}
    try:
        info = clean_info(json.loads((folder / "info.json").read_text(encoding="utf-8")))
    except (OSError, ValueError):
        info = {}
    return Edits(names=names, moves=moves, info=info)


def _atomic_write(path: Path, data: dict) -> None:
    fd, tmp = tempfile.mkstemp(dir=str(path.parent), suffix=".tmp")
    try:
        with os.fdopen(fd, "w", encoding="utf-8") as f:
            json.dump({str(k): v for k, v in data.items()}, f, ensure_ascii=False)
        os.replace(tmp, path)
    except BaseException:
        try:
            os.unlink(tmp)
        except OSError:
            pass
        raise


def save(folder: Path, e: Edits) -> None:
    folder = Path(folder)
    folder.mkdir(parents=True, exist_ok=True)
    _atomic_write(folder / "speakers.json", e.names)
    _atomic_write(folder / "edits.json", e.moves)
    _atomic_write(folder / "info.json", clean_info(e.info))


def apply(utts: "list[Utterance]", e: Edits) -> "list[Utterance]":
    return [replace(u, speaker=e.moves.get(i, u.speaker)) for i, u in enumerate(utts)]


def rename_all(e: Edits, speaker: int, name: str) -> Edits:
    names = dict(e.names)
    name = trim(trim(name or "")[:MAX_NAME])
    if name:
        names[speaker] = name
    else:
        names.pop(speaker, None)
    return replace(e, names=names, moves=dict(e.moves), info=dict(e.info))


def move_many(e: Edits, indices: "list[int]", speaker: int) -> Edits:
    moves = dict(e.moves)
    for i in indices:
        if i >= 0:
            moves[i] = speaker
    return replace(e, names=dict(e.names), moves=moves, info=dict(e.info))
