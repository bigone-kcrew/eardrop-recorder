"""받을 수 있는 음성 인식 모델 목록과 내려받기."""
from dataclasses import dataclass
from pathlib import Path
from typing import Callable


@dataclass(frozen=True)
class ModelInfo:
    id: str
    label: str
    size_mb: int
    min_ram_gb: int
    note: str


MODELS = [
    ModelInfo("tiny", "아주 작음 (tiny)", 75, 2, "빠르지만 정확도가 낮습니다. 용량은 추정."),
    ModelInfo("base", "작음 (base)", 145, 2, "가벼운 PC용. 용량은 추정."),
    ModelInfo("small", "보통 (small)", 480, 4, "저사양 PC 권장. 용량은 추정."),
    ModelInfo("medium", "정확 (medium)", 1500, 8, "일반 PC 권장. 용량은 추정."),
    ModelInfo("large-v3", "가장 정확 (large-v3)", 3100, 16, "고사양 PC 권장. 용량은 추정."),
    ModelInfo("large-v3-turbo", "정확하고 빠름 (large-v3-turbo)", 1600, 8,
              "large-v3보다 빠름. 용량은 추정."),
]

_REPOS = {
    "tiny": "Systran/faster-whisper-tiny",
    "base": "Systran/faster-whisper-base",
    "small": "Systran/faster-whisper-small",
    "medium": "Systran/faster-whisper-medium",
    "large-v3": "Systran/faster-whisper-large-v3",
    # 2026-12-04 Hugging Face API 확인: mobiuslabsgmbh/... 는 307 로 이 이름으로 넘어간다(MIT, 필요한 파일 있음).
    # faster-whisper 1.2.1 소스는 아직 옛 이름을 쓴다(넘김에 의존).
    "large-v3-turbo": "dropbox-dash/faster-whisper-large-v3-turbo",
}
# 옛 이름으로 이미 받은 캐시(models--<옛 이름>)도 받은 것으로 본다(1.6GB 재다운로드 방지)
_LEGACY_REPOS = {
    "large-v3-turbo": ("mobiuslabsgmbh/faster-whisper-large-v3-turbo",),
}


_REQUIRED = ("model.bin", "config.json", "tokenizer.json")


def _repo(model_id: str) -> str:
    try:
        return _REPOS[model_id]
    except KeyError:
        raise ValueError(f"알 수 없는 모델입니다: {model_id}") from None


def snapshot_dir(model_id: str, cache_dir):
    """완전한 스냅샷 폴더(가장 최근 수정본 우선). 없거나 읽을 수 없으면 None."""
    done = []
    for repo in (_repo(model_id),) + _LEGACY_REPOS.get(model_id, ()):
        try:
            snaps = Path(cache_dir) / ("models--" + repo.replace("/", "--")) / "snapshots"
            done += [s for s in snaps.iterdir()
                     if all((s / n).is_file() for n in _REQUIRED) and any(s.glob("vocabulary.*"))]
        except OSError:
            continue
    try:
        return max(done, key=lambda s: s.stat().st_mtime) if done else None
    except OSError:
        return None


def is_downloaded(model_id: str, cache_dir) -> bool:
    return snapshot_dir(model_id, cache_dir) is not None


def download(model_id: str, cache_dir, on_progress: Callable[[float], None]) -> None:
    repo = _repo(model_id)
    try:
        from huggingface_hub import snapshot_download
    except ImportError:
        raise RuntimeError(
            "모델을 내려받는 데 필요한 huggingface_hub 가 설치되어 있지 않습니다. "
            "프로그램을 다시 설치하거나 'pip install huggingface_hub' 를 실행해 주세요."
        ) from None
    on_progress(0.0)
    try:
        snapshot_download(
            repo, cache_dir=str(cache_dir),
            allow_patterns=["config.json", "preprocessor_config.json", "model.bin",
                            "tokenizer.json", "vocabulary.*"],
        )
    except Exception as e:
        raise RuntimeError(f"모델을 내려받지 못했습니다. 인터넷 연결과 저장 공간을 확인해 주세요. ({e})") from e
    on_progress(1.0)
