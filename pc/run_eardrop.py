"""PyInstaller 진입 스크립트. 패키지를 절대 경로로 불러온다(`python -m eardrop_pc` 도 그대로 동작)."""
import sys

from eardrop_pc.app import main

if __name__ == "__main__":
    sys.exit(main())
