# 윈도우용 exe 만들기

[통합 릴리즈](https://github.com/bigone-kcrew/eardrop-recorder/releases/tag/firmware-v0.4.0)에서 Windows EXE를 받을 수 있습니다. Windows CI에서 EXE 실행과 WAV 디코딩은 확인했지만 실제 PC와 기기 연결은 미검증입니다.

공개 EXE의 재현 가능한 빌드 설정과 의존성 고지 수집 절차는 `.github/workflows/pc-windows.yml`을 참고하세요. PC v0.2.1 빌드는 conda-forge의 PyAV 19.0.2와 LGPL FFmpeg 9.0.2를 사용하도록 준비 중입니다. 이전 v0.2.0은 PyAV 18.1.0을 사용했습니다. 아래 pip 가상환경 절차는 개발용이며, 공식 배포물과 다른 FFmpeg가 포함될 수 있습니다.

## 준비
- Windows 10/11 64비트
- Python 3.12 64비트 (python.org에서 설치, "Add python.exe to PATH" 체크)

## 단계
PowerShell에서 저장소의 `pc` 폴더로 이동해 실행합니다.

```powershell
cd pc
py -3.12 -m venv .venv
.venv\Scripts\Activate.ps1
pip install -r requirements.txt pyinstaller
pyinstaller eardrop-pc.spec
```

결과는 `dist\eardrop-pc\` 폴더(one-folder)입니다. spec이 `읽어보세요.txt`, `사용설명서.html`을 exe 옆에 함께 넣습니다. 이 폴더째 zip으로 묶어 배포합니다.

zip 안의 구성(폴더째 묶으므로 압축을 풀면 `eardrop-pc` 폴더가 생깁니다):

```
eardrop-pc.zip
  eardrop-pc\eardrop-pc.exe   (아이콘 assets\eardrop.ico)
  eardrop-pc\읽어보세요.txt
  eardrop-pc\사용설명서.html
  eardrop-pc\_internal\...    (PyInstaller 6 기준 의존 파일, ui\style.css·app.js·device.js 포함)
```

Windows CI는 빌드 후 두 안내 파일을 exe 옆에 복사하고 존재 여부를 확인합니다. 직접 빌드에서 빠지면 `Copy-Item dist_files\* dist\eardrop-pc\`로 복사하세요.

```powershell
Compress-Archive -Path dist\eardrop-pc -DestinationPath eardrop-pc.zip
```

## 확인
`dist\eardrop-pc\eardrop-pc.exe`를 실행해 `README.md`의 "윈도우 PC 점검표"를 따릅니다.

## 참고
- 진입 스크립트는 `run_eardrop.py`(절대 import)입니다. `__main__.py`는 상대 import라 PyInstaller 진입점으로 쓰지 않습니다.
- exe 아이콘은 `assets\eardrop.ico`이며 `python3 tools/make_icon.py`로 다시 만들 수 있습니다.
- 개발 중인 v0.2.1 Windows EXE는 `console=False`와 WebView2 기반 독립 창을 사용합니다. 창을 닫으면 프로그램과 기기 수신이 종료됩니다. WebView2 런타임이 필요하며 실제 사용자 PC 시험은 남아 있습니다.
- `ui\style.css`, `ui\app.js`, `ui\device.js`는 spec의 `datas`로 포함합니다. 빠지면 화면 스타일·스크립트가 동작하지 않습니다.
- `faster_whisper`, `ctranslate2`, `av` 등 숨은 의존성은 spec의 `hiddenimports`/`collect_*`로 넣었습니다. 실행 중 `ModuleNotFoundError`가 나면 해당 이름을 `hiddenimports`에 추가하세요(미확인).
- **라이선스:** 공식 배포물의 의존성 고지와 LGPL 소스·빌드 레시피는 통합 킷과 릴리즈 첨부 파일을 확인하세요. PyAV의 공식 pip 휠은 GPL 코덱을 포함할 수 있으므로 이 개발용 절차로 만든 파일을 배포하기 전에는 별도 확인이 필요합니다.
- 서명하지 않은 exe는 백신이 오탐할 수 있습니다.
