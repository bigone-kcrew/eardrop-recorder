<p align="center"><img src="docs/images/eardrop-icon.png" alt="이어들어 — 4색 화면을 단 세로형 녹음기 아이콘" width="140" height="140"></p>

# 이어들어 녹음기 (Eardrop)

**버튼 두 개로 담고, 글로 이어 보는 음성 기록 도구.** 음성 메모·강연·회의를 녹음하고 글로 옮기는 데 쓰는 **ESP32-S3 전자종이 음성 녹음기 펌웨어**와 **윈도우 프로그램(eardrop-pc)** 입니다. 음성 메모·강연은 시간순 본문으로, 회의는 화자별 대화 형식으로 정리합니다. 실제 음성 인식 품질과 윈도우 실행은 아직 검증하지 않았습니다.

- 하드웨어: [Waveshare ESP32-S3-ePaper-1.54G](https://github.com/waveshareteam/ESP32-S3-ePaper-1.54G) (1.54인치 4색 전자종이, ES8311 코덱·마이크, microSD, RTC, 배터리)
- 녹음은 두 종류입니다: **음성 메모**(BOOT 버튼)와 **회의**(PWR 버튼). 녹음은 SD카드에 WAV로 저장되고, Wi‑Fi가 되면 용도별로 설정한 수신 서버(HTTPS)로 올라갑니다.
- 강연은 **음성 메모** 모드로 녹음할 수 있습니다. 별도 강연 모드는 없으며, PC의 화자 구분은 기본으로 꺼져 있습니다.
- 수신 쪽은 직접 만든 서버(규격: [`docs/server-api.md`](docs/server-api.md))이거나 eardrop-pc 입니다.

## 화면

![녹음기 화면: 대기, 녹음 중, 전송 중, 목록, 설정 QR, 전송 완료](docs/images/device-screens.png)

*녹음기 화면(왼쪽 위부터 대기, 녹음 중, 전송 중, 목록, 설정 QR, 전송 완료). 펌웨어의 화면 그리기 코드를 PC에서 돌려 만든 **호스트 렌더링**이고 내용은 예시입니다. 실제 전자종이의 색과 대비는 다릅니다. 실기 사진은 추후 추가합니다.*

### 기기에 접속한 설정 화면

기기에서 BOOT와 PWR를 함께 3초 눌러 설정 모드를 켜고, 휴대폰이나 PC를 화면에 나온 `EARDROP-XXXX` Wi-Fi에 연결한 뒤 `192.168.4.1`을 열면 다음 설정 화면이 나타납니다.

<img src="docs/images/device-setup-page.png" alt="녹음기 설정 페이지: 기기 상태, Wi-Fi, 음성 메모·회의 서버, 저장과 펌웨어 올리기" width="420">

*펌웨어 v0.4.0 개발 코드로 생성한 예시 화면입니다. 기기 이름·Wi-Fi 이름·상태는 가상 값이며 실제 기기에서 촬영한 화면은 아닙니다. 실제 기기의 Wi-Fi 암호와 서버 토큰은 공개하지 마세요.*

![eardrop-pc 받은 녹음 목록 화면](docs/images/pc-home.png)

![eardrop-pc 회의록 화면: 화자별 대화와 회의 정보](docs/images/pc-minutes.png)

![휴대폰 너비(390px)의 eardrop-pc 회의록 화면](docs/images/pc-minutes-mobile.png)

![음성 메모·강연 기록의 시간순 문단 화면](docs/images/pc-personal.png)

*eardrop-pc 화면(받은 녹음 목록, 회의록, 휴대폰 너비의 회의록). 가짜 음성 인식 결과로 만든 예시 자료이며 실제 녹음이 아닙니다. 설정·기기 연결 화면은 [`pc-settings.png`](docs/images/pc-settings.png), [`pc-devices.png`](docs/images/pc-devices.png)에 있습니다(토큰·인증서 지문은 시험용 임시 값).*

## 상태: alpha — 일부만 검증됨

| 항목 | 상태 |
|---|---|
| 펌웨어 컴파일 | v0.4.0 소스를 실제 ESP32 코어 3.2.0으로 컴파일·링크 확인 |
| 펌웨어 굽기(실제 보드) | 이전 버전에서 확인함(관리자 기기 1대). v0.4.0은 아직 |
| 기본 화면·녹음·LED | 확인함(관리자 기기 1대). 세부 항목은 [`docs/FIELD_CHECKLIST.md`](docs/FIELD_CHECKLIST.md) |
| 펌웨어 호스트 테스트(`firmware/tests`), PC 프로그램 자동 테스트(리눅스) | 통과 |
| 기기 → 공인 CA 인증서 서버 업로드 | 코드는 있음. 실제 서버로 장시간 시험은 아직 |
| 기기 → eardrop-pc 업로드 | v0.4.0 소스에 인증서 지문 고정 TLS(F2) 구현, 컴파일·호스트 시험 통과. **실기기 연결은 미확인.** 공개 v0.3.0은 지원하지 않음 |
| eardrop-pc를 실제 윈도우에서 실행 | **아직 안 함**(exe 빌드도 미확인) |
| 실제 음성 STT·화자분리 품질·속도 | **아직 안 함** |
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

## 릴리즈

펌웨어와 PC 프로그램은 따로 릴리즈합니다.

처음 설치할 때는 펌웨어 갱신 파일과 PC 프로그램 소스, 안내 문서를 함께 담은 **통합 킷 ZIP** 하나로 받을 수 있도록 준비합니다. PC 실행에는 Python 설치가 필요하며 exe는 아직 없습니다. 통합 킷에는 함께 시험할 펌웨어·PC 버전을 표시합니다.

개별 펌웨어와 PC 릴리즈도 유지합니다. 두 버전 번호는 독립적이며, 각 릴리즈에는 호환되는 상대편 버전을 명시합니다.

- 펌웨어: 태그 `firmware-vX.Y.Z`
- PC 프로그램: 태그 `pc-vX.Y.Z`

---

## English summary

**eardrop** is a two-button voice recorder firmware for the Waveshare ESP32-S3-ePaper-1.54G board (4-color e-paper, ES8311 codec, microSD) plus **eardrop-pc**, a Windows companion that receives recordings and produces local speech-to-text transcripts and meeting minutes (faster-whisper, optional speaker diarization). Recordings are stored on the SD card and uploaded over HTTPS to a receiver you configure (spec: `docs/server-api.md`).

**Status: alpha, partially verified.** Firmware v0.4.0 source compiles and links with the real ESP32 3.2.0 core. An earlier version was flashed and checked on a real board (basic UI, recording, LED). Certificate-pinned TLS (F2) for device → eardrop-pc upload is implemented and host-tested in v0.4.0, but has not been checked on hardware; the published v0.3.0 does not support it. eardrop-pc has not yet been run on Windows, and real STT/diarization runs have not been done.

Privacy: local-first; an optional LLM endpoint, if configured, receives transcript text. Get consent before recording meetings.

License: MIT (see `LICENSE`); third-party notices in `THIRD_PARTY.md`. Releases are tagged separately as `firmware-vX.Y.Z` and `pc-vX.Y.Z`.
