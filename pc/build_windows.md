# 윈도우용 exe 만들기

> **이 절차는 개발 환경(리눅스)에서 실행해 보지 못했습니다.** exe는 아직 만들어지지 않았고 시험도 하지 못했습니다. 윈도우 PC에서 처음 실행할 때 오류가 나면 출력을 그대로 알려 주세요.

저장소에 추가한 `.github/workflows/pc-windows.yml`은 Windows 2022에서 Python 3.12로 시험용 EXE를 빌드하고 `--version`과 화면 파일 포함 여부를 확인합니다. 성공하면 7일간 보관되는 Actions artifact를 만듭니다. 워크플로를 GitHub에 반영하고 실행해야 실제 결과를 확인할 수 있으며, 현재는 실행하지 않았습니다. 이 artifact는 라이선스 검토를 마치기 전 내부 시험용입니다.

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

spec의 COLLECT에 두 안내 파일을 TOC 항목으로 넘긴 방식은 윈도우에서 동작을 확인하지 못했습니다(미확인). 빠져 있으면 빌드 뒤 `Copy-Item dist_files\* dist\eardrop-pc\`로 직접 복사하세요.

```powershell
Compress-Archive -Path dist\eardrop-pc -DestinationPath eardrop-pc.zip
```

## 확인
`dist\eardrop-pc\eardrop-pc.exe`를 실행해 `README.md`의 "윈도우 PC 점검표"를 따릅니다.

## 참고
- 진입 스크립트는 `run_eardrop.py`(절대 import)입니다. `__main__.py`는 상대 import라 PyInstaller 진입점으로 쓰지 않습니다.
- exe 아이콘은 `assets\eardrop.ico`이며 `python3 tools/make_icon.py`로 다시 만들 수 있습니다.
- 실행 시 검은 창(콘솔)이 보이도록 `console=True`로 설정했습니다(로그 확인용).
- `ui\style.css`, `ui\app.js`, `ui\device.js`는 spec의 `datas`로 포함합니다. 빠지면 화면 스타일·스크립트가 동작하지 않습니다.
- `faster_whisper`, `ctranslate2`, `av` 등 숨은 의존성은 spec의 `hiddenimports`/`collect_*`로 넣었습니다. 실행 중 `ModuleNotFoundError`가 나면 해당 이름을 `hiddenimports`에 추가하세요(미확인).
- **라이선스(exe 배포 전 결정 필요):** PyAV(`av`) 공식 윈도우 휠은 GPL 인코더(`libx264`/`libx265`) DLL을 함께 넣고, `avcodec` DLL이 이를 로드 시점에 직접 링크합니다(av 19.0.2 win_amd64 휠의 PE import 표로 확인). 그래서 DLL만 빼면 `import av`가 실패해 전사가 되지 않고, 이 휠로 만든 exe를 배포하면 GPL 조건이 붙습니다. exe를 배포하기 전에 방향을 정해야 합니다.
  - (a) x264·x265 없이(LGPL로) 빌드한 FFmpeg로 PyAV를 소스 빌드해 그 휠로 exe를 만든다.
  - (b) eardrop은 WAV만 읽으므로 표준 라이브러리 `wave`(+numpy)로 읽어 `WhisperModel.transcribe(ndarray)`에 넘기고, faster_whisper가 import할 때 필요한 `av`를 빼는 방법을 따로 검증한다(미확인).
  - 소스로만 배포하는 경우(사용자가 pip로 설치)는 해당하지 않습니다.
- 서명하지 않은 exe는 백신이 오탐할 수 있습니다.
