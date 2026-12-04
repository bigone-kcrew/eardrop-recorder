import re
from datetime import datetime, timedelta
from typing import Optional

from ..edits import has_layout, parse_attendees
from .model import Minutes, speaker_group, speaker_label, speaker_role

_CTRL = re.compile(r"[\x00-\x08\x0b-\x1f\x7f]")
_SPECIAL = re.compile(r"([\\`*_{}\[\]<>|#])")


def _clean(s: str) -> str:
    """제어 문자 제거, 줄바꿈은 공백으로, 마크다운/HTML 특수문자 이스케이프."""
    s = str(s).replace("\r", " ").replace("\n", " ").replace("\t", " ")
    s = _CTRL.sub("", s)
    return _SPECIAL.sub(r"\\\1", s)


def _clean_block(s: str, hard_breaks: bool = False) -> str:
    """문단 구분을 유지하며 줄마다 이스케이프하고, 줄머리 목록/인용 표식을 무력화한다.

    hard_breaks: 문단 안의 줄바꿈을 그대로 보이게 줄 끝에 공백 두 칸(마크다운 강제 줄바꿈)을 붙인다."""
    lines = []
    for ln in str(s).replace("\r\n", "\n").replace("\r", "\n").split("\n"):
        c = _clean(ln).strip()
        c = re.sub(r"^(\d+)([.)])", r"\1\\\2", c)
        c = re.sub(r"^([-+])(\s|$)", r"\\\1\2", c)
        lines.append(c)
    if hard_breaks:
        lines = [c + "  " if c and k + 1 < len(lines) and lines[k + 1] else c for k, c in enumerate(lines)]
    return "\n".join(lines)


def fmt_time(sec: float) -> str:
    s = max(0, int(sec))
    h, rem = divmod(s, 3600)
    mm, ss = divmod(rem, 60)
    return f"{h}:{mm:02d}:{ss:02d}" if h else f"{mm:02d}:{ss:02d}"


def _fmt_marker(sec: float) -> str:
    s = max(0, int(sec))
    if s >= 3600:
        return fmt_time(s).replace(f"{s // 3600}:", f"{s // 3600:02d}:", 1)
    return fmt_time(s)


def _fmt_duration(sec: float) -> str:
    s = max(0, int(sec))
    h, rem = divmod(s, 3600)
    mm, ss = divmod(rem, 60)
    return f"{h}:{mm:02d}:{ss:02d}" if h else f"{mm}:{ss:02d}"


_WEEKDAYS = "월화수목금토일"


def _parse_start(iso) -> Optional[datetime]:
    """시작 시각. 시간대가 붙어 있어도 변환하지 않고 기록된 현지 값(연·월·일·시·분)을 쓴다."""
    try:
        return datetime.fromisoformat(str(iso)).replace(tzinfo=None)
    except (TypeError, ValueError):
        return None


def fmt_date_ko(iso) -> str:
    """'2026년 12월 4일(금) 10:00'. 해석할 수 없으면 받은 문자열 그대로."""
    t = _parse_start(iso)
    if t is None:
        return str(iso or "")
    return f"{t.year}년 {t.month}월 {t.day}일({_WEEKDAYS[t.weekday()]}) {t:%H:%M}"


def abs_clock(iso, offset: float) -> Optional[str]:
    """녹음 시작 + 경과 초 = 실제 시각 'HH:MM:SS'(날짜가 바뀌면 'M월 D일 ' 앞붙임). 시작 시각을 모르면 None."""
    t0 = _parse_start(iso)
    if t0 is None:
        return None
    t = t0 + timedelta(seconds=max(0, int(offset)))
    day = "" if t.date() == t0.date() else f"{t.month}월 {t.day}일 "
    return f"{day}{t:%H:%M:%S}"


def marker_target(utts, t) -> "Optional[int]":
    """★(t초)가 붙는 발언의 위치 번호. 그 시각을 포함하는 발언(start <= t < end, 시작 순서로 처음),
    없으면(발언 사이) 그 뒤에 처음 시작하는 발언, 그것도 없으면 None. md·html·csv 가 같은 규칙을 쓴다."""
    order = sorted(range(len(utts)), key=lambda i: utts[i].start)
    inside = next((i for i in order if utts[i].start <= t < utts[i].end), None)
    if inside is not None:
        return inside
    return next((i for i in order if utts[i].start >= t), None)


def marked_indices(utts, markers) -> "set[int]":
    """★ 가 붙는 발언(위치 번호) 모음."""
    return {i for i in (marker_target(utts, t) for t in markers) if i is not None}


def display_title(m: Minutes) -> str:
    return (m.info or {}).get("title") or m.title or "제목 없음"


def _layout_lines(m: Minutes, speakers: "list[int]") -> "list[str]":
    """머리의 소속·역할 줄: '- 소속: 가팀(김, 이) / 나팀(없음) / 소속 없음(박)', '- 역할: 간사(김) / 참석자(이, 박)'."""
    def names(sps):
        return ", ".join(_clean(speaker_label(m, s)) for s in sps) or "없음"

    parts = [f"{_clean(g['name'])}({names([s for s in speakers if speaker_group(m, s) is g])})"
             for g in m.groups]
    loose = [s for s in speakers if speaker_group(m, s) is None]
    if loose:
        parts.append(f"소속 없음({names(loose)})")
    roles = []
    for r in ("간사", "참석자"):
        who = [s for s in speakers if speaker_role(m, s) == r]
        if who:
            roles.append(f"{r}({names(who)})")
    out = [f"- 소속: {' / '.join(parts)}"] if m.groups else []
    return out + ([f"- 역할: {' / '.join(roles)}"] if roles else [])


def render(m: Minutes) -> str:
    out: "list[str]" = []
    personal = m.mode == "personal"
    info = m.info or {}
    out.append(f"# {_clean(display_title(m)) or '제목 없음'}")
    out.append("")
    speakers = sorted({u.speaker for u in m.utterances if u.speaker is not None})
    people = ", ".join(_clean(speaker_label(m, s)) for s in speakers) or "(없음)"
    out.append(f"- 날짜: {_clean(fmt_date_ko(m.start_iso))}")
    out.append(f"- 길이: {_fmt_duration(m.duration_s)}")
    kind = ("강연" if m.personal_style == "lecture" else "음성 메모") if personal else "회의"
    out.append(f"- 구분: {kind}")
    if info.get("location"):
        out.append(f"- 장소: {_clean(info['location'])}")
    attendees = parse_attendees(info.get("attendees", ""))
    if attendees and not personal:
        out.append(f"- 참석자(입력): {', '.join(_clean(a) for a in attendees)}")
    if not personal:
        out.append(f"- 화자: {people}")
    if not personal and has_layout(m.groups, m.roles):
        out += _layout_lines(m, speakers)
    out.append("")
    if info.get("memo"):
        out += ["## 메모", "", _clean_block(info["memo"], hard_breaks=True), ""]

    if m.summary is not None:
        s = m.summary
        out += ["## 요약", "", _clean_block(s.get("summary", "")), ""]
        out += ["## 핵심 포인트" if personal else "## 결정 사항", ""]
        out += [f"- {_clean(d)}" for d in s.get("decisions", [])] or ["- (없음)"]
        out.append("")
        out += ["## 할 일", ""]
        out += [f"- [ ] {_clean(t)}" for t in s.get("todos", [])] or ["- (없음)"]
        out.append("")

    if m.markers:
        out += ["## ★ 표시한 구간", ""]
        for t in sorted(m.markers):
            k = marker_target(m.utterances, t)
            line = f"- ★ {_fmt_marker(t)}"
            if k is not None:
                text = m.utterances[k].text.strip()
                snippet = text[:40] + ("…" if len(text) > 40 else "")
                line += f" {_clean(snippet)}"
            out.append(line)
        out.append("")

    out += ["## 전체 전사", ""]
    if not m.utterances:
        out.append("전사된 내용이 없습니다(무음이거나 인식된 말이 없음).")
    else:
        for u in m.utterances:
            who = "" if personal else f"**{_clean(speaker_label(m, u.speaker))}** "
            out.append(f"{who}[{fmt_time(u.start)}] {_clean(u.text)}")
            out.append("")
    return "\n".join(out).rstrip() + "\n"
