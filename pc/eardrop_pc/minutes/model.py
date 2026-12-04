from dataclasses import dataclass, field
from typing import Optional

from ..merge import Utterance


@dataclass
class Minutes:
    title: str
    mode: str  # 'personal' | 'meeting'
    start_iso: str
    duration_s: float
    utterances: "list[Utterance]" = field(default_factory=list)
    markers: "list[float]" = field(default_factory=list)
    speaker_names: "dict[int, str]" = field(default_factory=dict)
    summary: Optional[dict] = None
    audio_rel: Optional[str] = None
    info: "dict[str, str]" = field(default_factory=dict)  # 사용자가 입력한 회의 정보(edits.clean_info)
    groups: "list[dict]" = field(default_factory=list)  # 소속(edits.clean_groups), 순서 = 배치 순서
    roles: "dict[int, dict]" = field(default_factory=dict)  # 화자 → {group, color, facilitator}
    personal_style: str = "memo"


def speaker_label(m: Minutes, speaker: Optional[int]) -> str:
    if speaker is None:
        return "화자 미상"
    name = m.speaker_names.get(speaker)
    if name and name.strip():
        return name
    return f"화자 {speaker}"


def speaker_group(m: Minutes, speaker: Optional[int]) -> Optional[dict]:
    """화자의 소속(없으면 None)."""
    gid = (m.roles.get(speaker) or {}).get("group") if speaker is not None else None
    return next((g for g in m.groups if g["id"] == gid), None) if gid else None


def speaker_role(m: Minutes, speaker: Optional[int]) -> str:
    """'간사' | '참석자' | ''(화자 미상)."""
    if speaker is None:
        return ""
    return "간사" if (m.roles.get(speaker) or {}).get("facilitator") else "참석자"
