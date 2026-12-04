from typing import Callable

from .base import Turn


class NoDiarizer:
    """화자분리를 하지 않는다. 항상 빈 목록을 돌려준다."""

    def diarize(self, wav_path: str, on_progress: Callable[[float], None],
                cancel: Callable[[], bool]) -> "list[Turn]":
        on_progress(1.0)
        return []
