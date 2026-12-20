<p align="center"><img src="docs/images/eardrop-icon.png" width="100" alt=""></p>

<h1 align="center">이어들어 녹음기 (Eardrop)</h1>

<p align="center">버튼 두 개로 담고, 글로 이어 보는 음성 기록 도구</p>

Waveshare ESP32-S3-ePaper-1.54G에서 음성 메모와 회의를 녹음하고, Windows 앱이나 Linux CLI에서 WAV·M4A를 전사합니다. 회의는 선택한 화자 구분 모델로 발언자를 나눌 수 있고, Windows 앱에서 결과를 HTML·TXT·Markdown·CSV·JSON으로 저장할 수 있습니다.

## 다운로드

**통합 키트 v0.2.0-rc.1** · [변경점과 전체 파일](https://github.com/bigone-kcrew/eardrop-recorder/releases/tag/v0.2.0-rc.1)

| 하려는 일 | 받을 파일 |
| --- | --- |
| Windows 앱과 녹음기 설치를 처음 시작 | [CPU 엔진 포함 통합 키트](https://github.com/bigone-kcrew/eardrop-recorder/releases/download/v0.2.0-rc.1/eardrop-kit-0.2.0-rc.1-windows-x64-cpu.zip) |
| Windows에서 기존 실행 엔진 사용 | [기본 통합 키트](https://github.com/bigone-kcrew/eardrop-recorder/releases/download/v0.2.0-rc.1/eardrop-kit-0.2.0-rc.1-windows-x64.zip) |
| Linux에서 USB로 녹음기 설치·설정 | [Linux USB 도구](https://github.com/bigone-kcrew/eardrop-recorder/releases/download/v0.2.0-rc.1/eardrop-kit-0.2.0-rc.1-linux-x64-usb.zip) |

## 처음 사용하기

1. **PC에서 전사** · Windows ZIP 전체를 풀고 `eardrop-desktop.exe`를 실행합니다. **앱 설정 → 전사·화자 구분**에서 전사 모델을 설치한 뒤 **녹음**에서 WAV 또는 M4A를 엽니다.
2. **녹음기 USB 설치** · 기기를 끄고 FAT32 microSD를 넣습니다. 기존 카드를 쓰면 녹음과 설정을 먼저 PC에 복사합니다. BOOT를 누른 채 USB를 연결한 뒤 **녹음기 관리 → 펌웨어**에서 COM 포트를 고릅니다. 필요하면 **백업**을 먼저 실행하고, **설치**로 동봉된 펌웨어를 씁니다.
3. **녹음과 수신** · 짧게 녹음하고 SD의 WAV를 확인합니다. Wi-Fi로 받으려면 키트의 `이용안내.html`에 따라 수신기를 실행하고 USB 또는 휴대폰 QR로 녹음기를 설정합니다. BOOT와 PWR을 함께 눌러 USB 데이터 연결 중에는 PC 설정, 연결을 끊으면 휴대폰 QR 설정을 엽니다.

## 녹음 목록 관리

Windows 앱의 **녹음 목록**에서 녹음기 SD 카드, Wi-Fi 수신본과 직접 연 파일을 함께 확인합니다. 대기 중인 녹음기를 USB로 연결하면 이 PC에 없는 녹음을 자동으로 가져옵니다. USB로 녹음기가 응답하면 화면 위에 초록색 연결 표시가 뜹니다. **녹음기 관리**에서 자동 가져오기, Wi-Fi 수신과 펌웨어를 관리합니다. 전사를 마친 녹음은 해당 행에서 문서를 다시 열 수 있습니다.

## 화면

![Windows 앱의 USB 펌웨어 화면. COM 포트와 별도의 백업·설치 버튼이 보인다.](pc/tauri-desktop/guide-images/usb-inline.png)

*Windows 앱의 기기 연결 메뉴에서 USB로 백업하거나 설치할 수 있습니다.*

![왼쪽부터 정보형 대기 화면, 녹음 중 화면, 하단에 녹음 완료가 표시된 대기 화면.](docs/images/rust-device-screens.png)

*Rust 펌웨어가 예시 데이터로 그린 200×200 화면입니다. 대기 화면에서 날짜·시각, 배터리, SD 여유 공간과 전송 대기 건수를 확인할 수 있습니다.*

## 회의 결과와 화자 구분

**회의**를 선택하고 Nemotron을 설치한 뒤 **회의 화자 구분**을 켜면, 결과 화면에 아래처럼 발언마다 번호가 붙습니다. 번호는 목소리를 구분한 결과이며 이름은 식별하지 않습니다.

```text
화자 0  다음 주에 초안을 공유하겠습니다.
화자 1  회의 전에 검토 의견을 남기겠습니다.
```

Markdown은 발언 시각과 화자를 읽기 좋은 문서로, CSV·JSON은 발언 데이터로 내보냅니다. HTML에 원본 WAV·M4A를 포함하면 HTML 하나로 공유할 수 있고, 발언을 눌러 해당 구간을 재생할 수 있습니다. 화자 이름과 소속, 회의 정보를 편집하면 수정본 HTML로 저장할 수 있습니다.

## 시험판에서 확인한 범위

Windows에서 앱 실행, 전사와 파일 저장을 확인했습니다. 앞선 Rust 진단판은 실기기에서 부팅과 녹음 종료 후 화면 전환을 확인했습니다. USB 설정 저장 응답은 실기기에서 확인했습니다. 목록 재생은 추가 확인이 필요합니다. 처리 장치는 PC 앱이 엔진을 검사해 추천하고 사용 가능한 목록을 표시합니다. 휴대폰 QR 설정, SD 목록과 파일 관리 및 포맷은 실기기 확인이 남았습니다. 절전·깨우기는 실기기 확인이 남았으며 OTA는 개발 중입니다.

[Windows·Linux 설치와 복구](tools/rust-usb-installer/README.md) · [모델과 결과 형식](pc/rust-native-ui/LOCAL-TRANSCRIPTION.md) · [실기기 점검표](docs/RUST_FIELD_CHECKLIST.md) · [변경 기록](CHANGELOG.md)

[버전 관리 기준](release/VERSIONING.md) · [구성품 빌드 정보](release/components.json) · [이전 저장소와 릴리즈](https://github.com/bigone-kcrew/eardrop-recorder-archive)
