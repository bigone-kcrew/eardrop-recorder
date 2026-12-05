from pathlib import Path
from typing import Callable

from . import catalog
from .base import Segment


class FasterWhisperEngine:
    def __init__(self, model_id: str, cache_dir: Path, language: str, beam: int,
                 threads: int = 0, model_factory=None):
        self.model_id = model_id
        self.cache_dir = Path(cache_dir)
        self.language = language
        self.beam = beam
        self.threads = threads
        self._factory = model_factory or self._default_factory

    def _default_factory(self):
        snap = catalog.snapshot_dir(self.model_id, self.cache_dir)
        if snap is None:
            raise RuntimeError(
                f"모델 '{self.model_id}'이(가) 다운로드되지 않았습니다. "
                "설정에서 모델을 먼저 다운로드해 주세요.")
        from .av_compat import configure
        configure()  # faster-whisper 1.2.1 / PyAV 19 호환
        from faster_whisper import WhisperModel  # 지연 import
        return WhisperModel(str(snap), device="cpu", compute_type="int8",
                            cpu_threads=self.threads,  # 0 = faster-whisper 기본값
                            download_root=str(self.cache_dir))

    def transcribe(self, wav_path: str, on_progress: Callable[[float], None],
                   cancel: Callable[[], bool]) -> "list[Segment]":
        model = self._factory()
        # WAV 헤더는 검사하지 않는다(길이 0 헤더 파일도 av가 읽을 수 있어야 함).
        gen, info = model.transcribe(wav_path, language=self.language, beam_size=self.beam,
                                     vad_filter=True, condition_on_previous_text=False)
        duration = getattr(info, "duration", None) or 0.0
        out: "list[Segment]" = []
        last = 0.0
        for s in gen:
            if cancel():
                raise RuntimeError("취소됨")
            text = s.text.strip()
            if text:
                out.append(Segment(s.start, s.end, text))
            if duration > 0:
                last = max(last, min(1.0, s.end / duration))
            on_progress(last)
        if cancel():
            raise RuntimeError("취소됨")
        on_progress(1.0)
        return out
