from dataclasses import dataclass
from typing import Callable, Protocol


@dataclass
class Turn:
    start: float
    end: float
    speaker: int


class Diarizer(Protocol):
    def diarize(self, wav_path: str, on_progress: Callable[[float], None],
                cancel: Callable[[], bool]) -> "list[Turn]":
        ...
