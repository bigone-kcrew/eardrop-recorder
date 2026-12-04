import os
import sys
from pathlib import Path


def data_dir() -> Path:
    env = os.environ.get("EARDROP_DATA")
    if env:
        p = Path(env)
    elif sys.platform == "win32":
        base = os.environ.get("LOCALAPPDATA") or str(Path.home() / "AppData" / "Local")
        p = Path(base) / "eardrop-pc"
    else:
        p = Path.home() / ".local" / "share" / "eardrop-pc"
    p.mkdir(parents=True, exist_ok=True)
    return p
