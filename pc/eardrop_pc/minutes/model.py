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


def speaker_label(m: Minutes, speaker: Optional[int]) -> str:
    if speaker is None:
        return "화자 미상"
    name = m.speaker_names.get(speaker)
    if name and name.strip():
        return name
    return f"화자 {speaker}"
