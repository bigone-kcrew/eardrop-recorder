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


# 화자·소속 색: 고정 팔레트(키로 저장). 글자색은 대비가 큰 쪽(WCAG 대비 4.5 이상). assets.JS PALETTE 와 같다.
PALETTE = {"red": "#dc2626", "orange": "#ea580c", "yellow": "#facc15", "green": "#16a34a",
           "blue": "#2563eb", "indigo": "#4338ca", "violet": "#7c3aed", "black": "#18181b",
           "white": "#ffffff", "gray": "#6b7280"}
PALETTE_KO = {"red": "빨강", "orange": "주황", "yellow": "노랑", "green": "초록", "blue": "파랑",
              "indigo": "남색", "violet": "보라", "black": "검정", "white": "흰색", "gray": "회색"}
TEXT_DARK, TEXT_LIGHT = "#18181b", "#ffffff"
GROUP_COLOR = "gray"  # 소속 색이 없거나 팔레트 밖일 때
FACILITATOR_COLOR = "violet"  # 색을 고르지 않은 간사
MAX_GROUPS = 20
MAX_GROUP_NAME = 40
MAX_GROUP_SHORT = 8
MAX_SPEAKER = 1000
TAG_CHARS = 4  # 약칭이 없을 때 소속 태그에 보이는 글자 수(넘으면 "…")
_GID = re.compile(r"[A-Za-z0-9_-]{1,16}")
_SPK = re.compile(r"[0-9]{1,7}")


def _luminance(hx: str) -> float:
    def lin(c):
        c /= 255
        return c / 12.92 if c <= 0.03928 else ((c + 0.055) / 1.055) ** 2.4
    r, g, b = (int(hx[i:i + 2], 16) for i in (1, 3, 5))
    return 0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b)


def contrast(a: str, b: str) -> float:
    """두 색(#rrggbb)의 WCAG 대비."""
    x, y = sorted((_luminance(a), _luminance(b)))
    return (y + 0.05) / (x + 0.05)


def text_on(color: str) -> str:
    """팔레트 색 위에 쓸 글자색(어두운 글자·흰 글자 중 대비가 큰 쪽)."""
    hx = PALETTE[color]
    return TEXT_DARK if contrast(hx, TEXT_DARK) >= contrast(hx, TEXT_LIGHT) else TEXT_LIGHT


def _one_line(v: str, cap: int) -> str:
    v = v.replace("\r", " ").replace("\n", " ").replace("\t", " ")
    return trim(trim(_INFO_CTRL.sub("", v))[:cap])


def clean_groups(raw) -> "list[dict]":
    """소속 목록 정규화(순서 유지): id 형식·중복, 빈 이름은 버리고, 이름·약칭 길이 제한, 색은 팔레트 키만.

    assets.JS cleanGroups 와 같은 규칙."""
    if not isinstance(raw, list):
        return []
    out, seen = [], set()
    for g in raw:
        if not isinstance(g, dict):
            continue
        gid, name, short = g.get("id"), g.get("name"), g.get("short")
        if not isinstance(gid, str) or not _GID.fullmatch(gid) or gid in seen or not isinstance(name, str):
            continue
        name = _one_line(name, MAX_GROUP_NAME)
        if not name:
            continue
        short = _one_line(short, MAX_GROUP_SHORT) if isinstance(short, str) else ""
        color = g.get("color")
        seen.add(gid)
        out.append({"id": gid, "name": name, "short": short,
                    "color": color if isinstance(color, str) and color in PALETTE else GROUP_COLOR})
        if len(out) >= MAX_GROUPS:
            break
    return out


def clean_roles(raw, groups) -> "dict[int, dict]":
    """화자별 소속·색·간사 정규화: 모르는 소속 id·팔레트 밖 색은 버리고, 남는 것이 없으면 항목을 뺀다.

    groups 가 None 이면 소속 id 는 형식만 본다(나중에 소속 목록과 맞춰 다시 정리). assets.JS cleanRoles 와 같은 규칙."""
    if not isinstance(raw, dict):
        return {}
    ids = None if groups is None else {g["id"] for g in groups}
    out = {}
    for k, v in raw.items():
        if isinstance(k, bool) or not isinstance(v, dict):
            continue
        if isinstance(k, str) and _SPK.fullmatch(k):
            k = int(k)
        if not isinstance(k, int) or not 0 <= k <= MAX_SPEAKER:
            continue
        gid, color = v.get("group"), v.get("color")
        ok_gid = isinstance(gid, str) and (_GID.fullmatch(gid) if ids is None else gid in ids)
        r = {"group": gid if ok_gid else None,
             "color": color if isinstance(color, str) and color in PALETTE else None,
             "facilitator": v.get("facilitator") is True}
        if r["group"] or r["color"] or r["facilitator"]:
            out[k] = r
    return out


def group_tag(g: dict) -> str:
    """소속 태그 글: 약칭이 있으면 약칭, 없으면 이름(길면 앞 TAG_CHARS 글자 + "…")."""
    if g.get("short"):
        return g["short"]
    name = g.get("name") or ""
    return name if len(name) <= TAG_CHARS + 1 else name[:TAG_CHARS] + "…"


def effective_color(role) -> "str | None":
    """화자에게 쓸 팔레트 색: 고른 색, 없으면 간사 기본색, 그것도 아니면 None(화자 번호 색)."""
    role = role or {}
    return role.get("color") or (FACILITATOR_COLOR if role.get("facilitator") else None)


def has_layout(groups, roles) -> bool:
    """md·csv 에 소속·역할 줄/열을 넣을지: 소속이 있거나 간사가 있을 때만(예전 폴더는 예전 그대로)."""
    return bool(groups) or any(r.get("facilitator") for r in (roles or {}).values())


@dataclass
class Edits:
    names: "dict[int, str]" = field(default_factory=dict)
    moves: "dict[int, int]" = field(default_factory=dict)
    info: "dict[str, str]" = field(default_factory=dict)
    groups: "list[dict]" = field(default_factory=list)  # 소속(순서 = 왼쪽·오른쪽 배치 순서)
    roles: "dict[int, dict]" = field(default_factory=dict)  # 화자 → {group, color, facilitator}
    texts: "dict[int, str]" = field(default_factory=dict)  # 전사 원본은 보존하고 교정본만 별도 저장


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
        raw = json.loads((folder / "info.json").read_text(encoding="utf-8"))
    except (OSError, ValueError):
        raw = {}
    raw = raw if isinstance(raw, dict) else {}
    groups = clean_groups(raw.get("groups"))
    return Edits(names=names, moves=moves, info=clean_info(raw), groups=groups,
                 roles=clean_roles(raw.get("speakers"), groups),
                 texts={k: v for k, v in _read_map(folder / "texts.json").items()
                        if k >= 0 and isinstance(v, str) and len(v) <= 20000})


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
    _atomic_write(folder / "texts.json", e.texts)
    info = clean_info(e.info)
    groups = clean_groups(e.groups)
    roles = clean_roles(e.roles, groups)
    if groups:
        info["groups"] = groups
    if roles:  # 이름은 보기 편하게 같이 적는다(이름의 기준은 speakers.json)
        info["speakers"] = {str(k): {"name": e.names.get(k, ""), **r} for k, r in sorted(roles.items())}
    _atomic_write(folder / "info.json", info)


def apply(utts: "list[Utterance]", e: Edits) -> "list[Utterance]":
    return [replace(u, speaker=e.moves.get(i, u.speaker), text=e.texts.get(i, u.text))
            for i, u in enumerate(utts)]


def rename_all(e: Edits, speaker: int, name: str) -> Edits:
    names = dict(e.names)
    name = trim(trim(name or "")[:MAX_NAME])
    if name:
        names[speaker] = name
    else:
        names.pop(speaker, None)
    return replace(e, names=names, moves=dict(e.moves), info=dict(e.info),
                   groups=list(e.groups), roles=dict(e.roles))


def move_many(e: Edits, indices: "list[int]", speaker: int) -> Edits:
    moves = dict(e.moves)
    for i in indices:
        if i >= 0:
            moves[i] = speaker
    return replace(e, names=dict(e.names), moves=moves, info=dict(e.info),
                   groups=list(e.groups), roles=dict(e.roles))
