<p align="center"><img src="docs/images/eardrop-icon.png" alt="이어들어 — 4색 화면을 단 세로형 녹음기 아이콘" width="140" height="140"></p>

# 이어들어 녹음기 (Eardrop)

**버튼 두 개로 담고, 글로 이어 보는 음성 기록 도구.** 음성 메모·강연·회의를 녹음하고 글로 옮기는 데 쓰는 **ESP32-S3 전자종이 음성 녹음기 펌웨어**와 **윈도우 프로그램(eardrop-pc)** 입니다. 음성 메모·강연은 시간순 본문으로, 회의는 대화 형식으로 정리합니다. 화자 구분은 선택 사항입니다. 실제 음성 인식 품질과 일반 사용자 환경에서의 전체 사용 과정은 아직 검증하지 않았습니다.

- 하드웨어: [Waveshare ESP32-S3-ePaper-1.54G](https://github.com/waveshareteam/ESP32-S3-ePaper-1.54G) (1.54인치 4색 전자종이, ES8311 코덱·마이크, microSD, RTC, 배터리)
- 녹음은 SD카드에 WAV로 저장되고, Wi‑Fi가 되면 설정한 수신 서버(HTTPS)로 올라갑니다. 기본 버튼 방식에서는 BOOT로 녹음하고 PWR로 목록을 엽니다. 일반 녹음은 음성 메모 서버로 전송됩니다.
- 강연은 **일반 녹음**으로 기록할 수 있습니다. 별도 강연 모드는 없으며, PC의 화자 구분은 기본으로 꺼져 있습니다.
- 수신 쪽은 직접 만든 서버(규격: [`docs/server-api.md`](docs/server-api.md))이거나 eardrop-pc 입니다.

## 화면

녹음기 화면과 PC 화면은 아래에서 펼쳐 볼 수 있습니다. 화면 이미지는 개발 코드로 만든 예시이며 실제 기기의 색이나 음성 인식 결과와 다를 수 있습니다.

<details>
<summary>녹음기 화면 보기</summary>

<img src="docs/images/device-screens.png" alt="녹음기 화면: 대기, 녹음 중, 전송 중, 목록, 설정 QR, SD 카드 없음" width="640">

펌웨어 화면 그리기 코드로 생성한 예시입니다. 실기기 사진은 아직 없습니다.

</details>

<details>
<summary>기기 설정 화면 보기</summary>

<img src="docs/images/device-setup-page.png" alt="녹음기 설정 페이지" width="420">

기기 설정 페이지를 개발 코드로 생성한 예시입니다. 기기 이름과 설정값은 가상 값입니다.

</details>

<details>
<summary>PC 화면 보기</summary>

<img src="docs/images/pc-home.png" alt="받은 녹음 목록" width="640">
<img src="docs/images/pc-minutes.png" alt="회의록 화면" width="640">
<img src="docs/images/pc-personal.png" alt="음성 메모 기록 화면" width="640">

화면에는 가상의 음성 인식 결과를 사용했습니다. [휴대폰 화면](docs/images/pc-minutes-mobile.png) · [PC 설정](docs/images/pc-settings.png) · [기기 연결](docs/images/pc-devices.png)

</details>

## 버튼과 기기 설정

버튼 방식은 기기 설정 페이지의 **② 버튼과 서버 → 버튼 방식**에서 선택합니다. 변경 후 저장하면 기기에 바로 적용됩니다. 설정 파일이 없는 새 기기는 일반 방식이며, 기존 설정 파일에 이 항목이 없으면 기존 두 서버 방식을 유지합니다.

| 방식 | 대기 중 BOOT | 대기 중 PWR | 목록과 재생 |
|---|---|---|---|
| 일반 | 녹음 시작 | 목록 열기 | PWR을 번호만큼 눌러 재생, BOOT로 페이지 이동 |
| 두 서버 | 음성 메모 녹음 | 회의 녹음 | BOOT 길게 목록 열기, BOOT를 번호만큼 눌러 재생, PWR로 페이지 이동 |

두 방식 모두 녹음 중 BOOT는 정지, PWR은 중요 표시입니다. 일반 방식 녹음은 음성 메모 서버로 전송하며, 목록 화면에서 재생 버튼을 길게 누르면 돌아갑니다. 반대쪽 버튼을 길게 누르면 지금 전송합니다. 새 버튼 방식은 아직 실기기 검증이 필요합니다.

녹음 시작은 낮은 음 다음 높은 음(동딩), 종료는 높은 음 다음 낮은 음(띵동)으로 알려줍니다. 시작 확인음이 끝난 뒤 녹음이 시작되므로 소리가 끝나면 말하세요. 음량과 음색은 실기기에서 아직 확인하지 않았습니다.

전자종이 화면은 절전 중에도 마지막 화면을 그대로 보여 줍니다. 절전 상태에서 일반 방식의 BOOT는 녹음, PWR은 목록을 열며, 깨어 있는 때와 같은 역할입니다. 이는 완전히 전원이 꺼진 상태와는 다릅니다. 절전 중에는 길게 눌러도 누른 시간은 구분하지 않고 해당 버튼의 짧은 동작이 실행됩니다. 절전 복귀 동작은 실기기 검증이 필요합니다.

기기에서 BOOT와 PWR를 함께 3초 눌러 설정 모드를 켜고, 휴대폰이나 PC를 화면에 나온 `EARDROP-XXXX` Wi-Fi에 연결한 뒤 `192.168.4.1`을 열면 설정 화면이 나타납니다. 화면 예시는 위의 **기기 설정 화면 보기**에서 확인할 수 있습니다.

## 상태: alpha — 일부만 검증됨

| 항목 | 상태 |
|---|---|
| 펌웨어 컴파일 | v0.4.1 소스를 실제 ESP32 코어 3.2.0으로 컴파일·링크 확인 |
| 펌웨어 굽기(실제 보드) | 한 기기에서 SD로 v0.2.0 → v0.4.0 갱신 확인. v0.4.1은 아직 |
| 기본 화면·녹음·LED | 확인함(관리자 기기 1대). 세부 항목은 [`docs/FIELD_CHECKLIST.md`](docs/FIELD_CHECKLIST.md) |
| 펌웨어 호스트 테스트(`firmware/tests`), PC 프로그램 자동 테스트(리눅스) | 통과 |
| 기기 → 공인 CA 인증서 서버 업로드 | 코드는 있음. 실제 서버로 장시간 시험은 아직 |
| 기기 → eardrop-pc 업로드 | 한 기기에서 v0.4.0 설정 전송 및 녹음 3건의 PC 수신 확인. 지문 불일치 거부와 v0.4.1은 미확인 |
| Windows EXE 시험 | Windows CI에서 독립 창과 WAV·M4A 디코딩 통과. 사용자 PC 한 대에서 v0.2.1 독립 창 실행 실패; v0.2.2의 브라우저 대체는 해당 PC에서 미확인 |
| 실제 음성 STT·화자분리 품질·속도 | Linux CPU에서 실제 녹음 전사·화자 분리 실행. 정확도와 Windows EXE 실음성 처리는 미검증 |
| 배터리 시간·대기 전류 | 미측정 |

## 구성

| 폴더·문서 | 내용 |
|---|---|
| [`firmware/`](firmware/) | 녹음기 펌웨어(Arduino, ESP32 코어 3.2.0). 설정 예: [`firmware/config.example.json`](firmware/config.example.json) |
| [`docs/firmware-flash-guide.html`](docs/firmware-flash-guide.html) | 윈도우에서 펌웨어 굽기 안내(따라 하기용) |
| [`docs/BUILD.md`](docs/BUILD.md) | 빌드·테스트 명령 요약 |
| [`docs/server-api.md`](docs/server-api.md) | 기기 → 수신 서버 통신 규격(직접 서버를 만들 때) |
| [`pc/`](pc/) | eardrop-pc: 녹음 수신, 로컬 STT(faster-whisper), 선택 화자분리, 회의록 md/html/csv. 안내: [`pc/README.md`](pc/README.md) |
| [`tools/`](tools/) | 시험·개발 도구(모의 수신기, WAV 전송, 글꼴 생성, STT 측정) |

## 개인정보

- **로컬 우선:** 녹음은 기기 SD카드와, 사용자가 지정한 수신 서버 또는 자기 PC(eardrop-pc)에만 저장됩니다. eardrop-pc의 STT는 PC 안에서 돌고, 처음에 모델 파일만 Hugging Face에서 내려받습니다.
- **선택 LLM:** eardrop-pc 설정에 요약용 LLM 주소를 넣으면 **전사 글이 그 주소로 전송됩니다.** 외부 서비스라면 내용이 밖으로 나갑니다. 비워 두거나 로컬 LLM을 쓰세요.
- **회의 녹음:** 다른 사람의 목소리를 녹음합니다. 녹음 전에 참석자에게 알리고 동의를 받으세요. 녹음 관련 법은 나라마다 다릅니다.
- 업로드 토큰·Wi‑Fi 비밀번호는 기기 SD카드의 `config.json`에만 둡니다. 저장소나 이슈에 올리지 마세요.

## 라이선스

eardrop 코드는 [MIT](LICENSE)입니다. 함께 들어 있는 드라이버·글꼴(Noto Sans CJK KR, SIL OFL 1.1)과 의존 패키지·모델의 라이선스는 [`THIRD_PARTY.md`](THIRD_PARTY.md)에 있습니다.

## 다운로드

[최신 릴리즈](https://github.com/bigone-kcrew/eardrop-recorder/releases/latest)에서 변경점과 검증 상태를 확인하고 필요한 파일을 받으세요. Windows에서 처음 사용한다면 **통합 킷 ZIP 하나**를 받으면 됩니다.

| 파일 | 용도 |
|---|---|
| `eardrop-kit-windows-…zip` | **일반 사용자용.** Windows PC 프로그램, 기기 갱신 파일, USB 최초 설치 도구, HTML 안내서를 함께 담았습니다. 압축을 푼 뒤 `펌웨어-설치안내.html`을 여세요. |
| `eardrop-usb-first-install-windows-…zip` | PC 프로그램은 빼고 **새 보드의 USB 최초 설치 도구와 안내서만** 필요한 경우. 설치할 때 인터넷이 필요합니다. |
| `firmware.bin` + `firmware.sha256` | **기존 이어들어 기기의 SD카드 갱신용.** 두 파일을 함께 받아 SD카드 최상위에 둡니다. 빈 보드의 USB 최초 설치용 파일은 아닙니다. |
| `SHA256SUMS.txt` | 받은 파일이 게시된 파일과 일치하는지 확인하는 해시 목록입니다. 설치 프로그램이 아닙니다. |
| `windows-lgpl-sources-and-recipes.zip` | 배포된 Windows 프로그램의 LGPL 라이브러리 소스와 빌드 자료입니다. 일반 설치에는 필요하지 않습니다. |
| `Source code (zip/tar.gz)` | GitHub가 자동으로 제공하는 **프로젝트 소스**입니다. 실행 파일이 들어 있는 통합 킷이 아닙니다. |

펌웨어와 PC 프로그램의 버전 번호는 서로 다릅니다. 새 기기의 USB 최초 설치와 기존 기기의 SD 갱신은 [펌웨어 설치 안내](docs/firmware-install.html), PC 사용법은 [PC 안내](pc/README.md)를 참고하세요. USB 최초 설치 도구와 최신 버전의 실기기 동작은 아직 시험하지 못했습니다.

---

## English summary

**eardrop** is a two-button voice recorder firmware for the Waveshare ESP32-S3-ePaper-1.54G board (4-color e-paper, ES8311 codec, microSD) plus **eardrop-pc**, a Windows companion that receives recordings and produces local speech-to-text transcripts and meeting minutes (faster-whisper, optional speaker diarization). Recordings are stored on the SD card and uploaded over HTTPS to a receiver you configure (spec: `docs/server-api.md`).

**Status: alpha, partially verified.** Firmware v0.4.1 source compiles and links with the real ESP32 3.2.0 core. An earlier version was flashed and checked on a real board (basic UI, recording, LED). Certificate-pinned TLS (F2) for device → eardrop-pc upload is implemented and host-tested in v0.4.0, and three recordings were received on one device with v0.4.0; the published v0.3.0 does not support it. The Windows CI build passed version and WAV decoding smoke tests; v0.2.1 desktop UI failed on one user PC; the v0.2.2 browser fallback has not yet been tested there. Local CPU STT and diarization ran on a real recording, but accuracy has not been evaluated.

Privacy: local-first; an optional LLM endpoint, if configured, receives transcript text. Get consent before recording meetings.

License: MIT (see `LICENSE`); third-party notices in `THIRD_PARTY.md`. See the GitHub releases page for downloads and compatibility notes.
