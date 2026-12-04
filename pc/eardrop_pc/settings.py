import json
import os
import tempfile
from dataclasses import asdict, dataclass, fields
from pathlib import Path

DIAR_CHOICES = ("none", "nemotron")  # app.DIARIZERS 의 키와 같아야 한다


@dataclass
class Settings:
    output_dir: str = ""
    stt_model: str = "small"
    language: str = "ko"
    beam: int = 5
    diar: str = "none"
    llm_url: str = ""
    llm_key: str = ""
    llm_model: str = ""
    copy_audio: bool = True
    auto_process: bool = False
    ingest_port: int = 8443
    ui_port: int = 8765


def load(path) -> Settings:
    try:
        data = json.loads(Path(path).read_text(encoding="utf-8"))
        if not isinstance(data, dict):
            return Settings()
    except (OSError, ValueError):
        return Settings()
    known = {f.name for f in fields(Settings)}
    try:
        s = Settings(**{k: v for k, v in data.items() if k in known})
    except TypeError:
        return Settings()
    if s.diar not in DIAR_CHOICES:
        s.diar = "none"
    return s


def save(s: Settings, path) -> None:
    path = Path(path)
    path.parent.mkdir(parents=True, exist_ok=True)
    fd, tmp = tempfile.mkstemp(dir=path.parent, prefix=path.name + ".", suffix=".tmp")
    try:
        with os.fdopen(fd, "w", encoding="utf-8") as f:
            json.dump(asdict(s), f, ensure_ascii=False, indent=2)
        os.replace(tmp, path)
    except BaseException:
        if os.path.exists(tmp):
            os.unlink(tmp)
        raise
