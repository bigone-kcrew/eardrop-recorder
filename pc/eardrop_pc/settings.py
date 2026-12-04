import json
import os
import tempfile
from dataclasses import asdict, dataclass, fields
from pathlib import Path

DIAR_CHOICES = ("none", "nemotron")  # app.DIARIZERS 의 키와 같아야 한다
LLM_PROVIDERS = ("exaone", "openrouter", "nim", "custom")  # llm.PRESETS 의 키와 같아야 한다
TIMEOUT_MIN, TIMEOUT_MAX, TIMEOUT_DEFAULT = 30, 600, 180


def clamp_timeout(v) -> int:
    """요약 대기 시간(초)을 30~600 으로. 숫자가 아니면 기본값 180."""
    if isinstance(v, bool):
        return TIMEOUT_DEFAULT
    try:
        n = int(v)
    except (TypeError, ValueError):
        return TIMEOUT_DEFAULT
    return max(TIMEOUT_MIN, min(TIMEOUT_MAX, n))


@dataclass
class Settings:
    output_dir: str = ""
    stt_model: str = "small"
    language: str = "ko"
    beam: int = 5
    diar: str = "none"
    diar_personal: str = "none"
    personal_style: str = "memo"  # memo | lecture (기기 mode는 personal 그대로)
    llm_url: str = ""
    llm_key: str = ""
    llm_model: str = ""
    llm_provider: str = "custom"  # 옛 settings.json 에는 없다: 직접 지정(llm_url 그대로)
    llm_timeout: int = TIMEOUT_DEFAULT
    llm_header_name: str = ""  # 직접 지정 서버용 추가 인증 헤더(선택). 값은 키처럼 화면에 다시 보이지 않는다
    llm_header_value: str = ""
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
    if s.diar_personal not in DIAR_CHOICES:
        s.diar_personal = "none"
    if s.personal_style not in ("memo", "lecture"):
        s.personal_style = "memo"
    if s.llm_provider not in LLM_PROVIDERS:
        s.llm_provider = "custom"
    s.llm_timeout = clamp_timeout(s.llm_timeout)
    return s


def save(s: Settings, path) -> None:
    path = Path(path)
    path.parent.mkdir(parents=True, exist_ok=True)
    fd, tmp = tempfile.mkstemp(dir=path.parent, prefix=path.name + ".", suffix=".tmp")
    try:
        with os.fdopen(fd, "w", encoding="utf-8") as f:
            json.dump(asdict(s), f, ensure_ascii=False, indent=2)
        try:
            os.chmod(tmp, 0o600)  # 키가 들어 있다: 소유자만(윈도우에서는 읽기 전용 해제 정도만 된다)
        except OSError:
            pass
        os.replace(tmp, path)
    except BaseException:
        if os.path.exists(tmp):
            os.unlink(tmp)
        raise
