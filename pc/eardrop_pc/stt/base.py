from dataclasses import dataclass
from typing import Callable, Protocol


@dataclass
class Segment:
    start: float
    end: float
    text: str


class SttEngine(Protocol):
    def transcribe(self, wav_path: str, on_progress: Callable[[float], None],
                   cancel: Callable[[], bool]) -> "list[Segment]":
        ...
