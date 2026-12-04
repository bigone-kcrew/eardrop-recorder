from dataclasses import dataclass
from typing import Optional

from .diar.base import Turn
from .stt.base import Segment

MAX_GAP = 1.5


@dataclass
class Utterance:
    start: float
    end: float
    speaker: Optional[int]
    text: str


def assign_speakers(segments: "list[Segment]", turns: "list[Turn]", *, merge_adjacent=True) -> "list[Utterance]":
    segs = sorted(segments, key=lambda s: s.start)
    trns = sorted(turns, key=lambda t: t.start)
    out: "list[Utterance]" = []
    prev: Optional[int] = None
    for seg in segs:
        overlap: "dict[int, float]" = {}
        for t in trns:
            o = min(seg.end, t.end) - max(seg.start, t.start)
            if o > 0:
                overlap[t.speaker] = overlap.get(t.speaker, 0.0) + o
        if overlap:
            # 동률(겹침 시간이 같음)이면 번호가 가장 작은 화자가 이긴다. 길이 0 세그먼트는 겹침 없음으로 본다.
            speaker: Optional[int] = min(overlap, key=lambda k: (-overlap[k], k))
        else:
            speaker = prev
        prev = speaker
        last = out[-1] if out else None
        if merge_adjacent and last and last.speaker == speaker and seg.start - last.end <= MAX_GAP:
            last.text = f"{last.text} {seg.text}"
            last.end = max(last.end, seg.end)
        else:
            out.append(Utterance(seg.start, seg.end, speaker, seg.text))
    return out
