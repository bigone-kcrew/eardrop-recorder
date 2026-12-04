"""선택 설치 화자분리 모델 목록과 내려받기. 스냅숏 규칙은 stt/catalog.py 와 같다."""
from pathlib import Path
from typing import Callable

from ..stt.catalog import ModelInfo

DIAR_MODELS = [
    ModelInfo("nemotron", "Nemotron-3-Diarization (최대 8명)", 397, 4,
              "선택 설치. 추가 패키지(torch, transformers 개발판)가 필요합니다. 라이선스 OpenMDW-1.1. "
              "필요 RAM은 추정."),
]

_REPOS = {"nemotron": "nvidia/Nemotron-3-Diarization"}

REQUIRED = ("config.json", "processor_config.json", "model.safetensors")


def _repo(model_id: str) -> str:
    try:
        return _REPOS[model_id]
    except KeyError:
        raise ValueError(f"알 수 없는 화자분리 모델입니다: {model_id}") from None


def snapshot_dir(model_id: str, cache_dir):
    """완전한 스냅숏 폴더(가장 최근 수정본 우선). 없거나 읽을 수 없으면 None."""
    try:
        snaps = Path(cache_dir) / ("models--" + _repo(model_id).replace("/", "--")) / "snapshots"
        done = [s for s in snaps.iterdir() if all((s / n).is_file() for n in REQUIRED)]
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
        # .nemo·gguf·데모 영상은 받지 않는다(transformers 로 여는 데 필요한 세 파일만)
        snapshot_download(repo, cache_dir=str(cache_dir), allow_patterns=list(REQUIRED))
    except Exception as e:
        raise RuntimeError(f"모델을 내려받지 못했습니다. 인터넷 연결과 저장 공간을 확인해 주세요. ({e})") from e
    on_progress(1.0)
