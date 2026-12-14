<p align="center"><img src="docs/images/eardrop-icon.png" width="100" alt=""></p>

<h1 align="center">이어들어 녹음기 (Eardrop)</h1>

<p align="center">버튼 두 개로 담고, 글로 이어 보는 음성 기록 도구</p>

Waveshare ESP32-S3-ePaper-1.54G에서 음성 메모·강연·회의를 녹음하고, Windows 앱이나 Linux CLI에서 WAV·M4A를 전사합니다. 회의는 선택한 화자 구분 모델로 발언자를 나눌 수 있고, 결과를 TXT·Markdown·CSV·JSON으로 저장할 수 있습니다.

## 다운로드

**현재 배포 · 0.1.0-preview.3** · [변경점과 전체 파일](https://github.com/bigone-kcrew/eardrop-recorder/releases/tag/v0.1.0-preview.3)

| 하려는 일 | 받을 파일 | 압축을 푼 뒤 |
| --- | --- | --- |
| Windows에 PC 앱과 녹음기를 처음 설치 | [Windows 통합 킷 ZIP](https://github.com/bigone-kcrew/eardrop-recorder/releases/download/v0.1.0-preview.3/eardrop-kit-windows-x64-esp32s3-0.1.0-preview.3.zip) | `설치안내.html` 열기 |
| Windows에서 녹음 파일만 전사 | [Windows PC 앱 ZIP](https://github.com/bigone-kcrew/eardrop-recorder/releases/download/v0.1.0-preview.3/eardrop-pc-windows-x64-0.1.0-preview.3.zip) | `pc-guide.html` 열기 |
| Linux에서 전사하거나 USB로 펌웨어 설치 | [Linux x64 패키지](https://github.com/bigone-kcrew/eardrop-recorder/releases/download/v0.1.0-preview.3/eardrop-linux-x64-0.1.0-preview.3.tar.gz) | `LOCAL-TRANSCRIPTION.md`, `USB-INSTALL.md` 열기 |

## 처음 사용하기

1. **PC에서 전사** · ZIP 전체를 풀고 `eardrop-native-prototype.exe`를 엽니다. **받은 녹음**에서 모델을 고른 뒤 **결과 → 선택 모델 설치**를 누릅니다. **파일 전사**에서 WAV·M4A를 열고 **결과 저장**에서 형식을 고릅니다. 이 과정은 녹음기 없이도 시험할 수 있습니다.
2. **녹음기 USB 설치** · 평소 쓰던 SD 카드를 빼고 기기를 연결합니다. PC 앱에서 **기기 연결 · 펌웨어 설치**를 누르고 COM 포트를 선택합니다. **백업 후 설치**는 기존 내부 플래시 8MB를 백업하고 기기와 비교한 뒤 새 이미지를 씁니다.
3. **녹음과 수신** · 빈 FAT32 시험 카드로 녹음한 뒤 WAV를 확인합니다. 무선 전송은 시험 카드의 `config.json`과 PC 수신기를 설정합니다. [수신기 연결 안내](pc/dist_files/수신기%20연결.html)

## 화면

![Windows에서 이어들어 녹음기 USB 설치 창을 연 모습. COM 포트, 펌웨어 이미지, 백업 후 설치 버튼이 보인다.](docs/images/windows-usb-installer.png)

*공개 시험판의 Windows 설치 창. USB 기기를 연결하기 전 화면입니다.*

![Rust 펌웨어가 그린 기기 화면. 왼쪽부터 녹음 대기, 녹음 중, 녹음 완료.](docs/images/rust-device-screens.png)

*왼쪽부터 녹음 대기, 녹음 중, 녹음 완료. 배포된 Rust 펌웨어의 200×200 화면 출력입니다. 실제 패널 사진은 아닙니다.*

## 회의 결과와 화자 구분

**회의**를 선택하고 Nemotron을 설치한 뒤 **회의 화자 구분**을 켜면, 결과 화면에 아래처럼 발언마다 번호가 붙습니다. 번호는 목소리를 구분한 결과이며 이름은 식별하지 않습니다.

```text
화자 0  다음 주에 초안을 공유하겠습니다.
화자 1  회의 전에 검토 의견을 남기겠습니다.
```

Markdown은 발언 시각과 화자를 읽기 좋은 문서로, CSV·JSON은 발언 데이터로 내보냅니다. 예전 Python판의 대화형 HTML 회의록은 현재 Rust 시험판의 저장 메뉴에 없습니다.

## 시험판에서 확인한 범위

Windows에서 설치 창 열기, 음성 전사와 파일 저장을 확인했습니다. ESP32-S3 이미지는 대상 기기용으로 빌드했으며 USB 설치·복구, 기기 녹음과 Wi-Fi 전송은 실기기 확인이 남아 있습니다. 기기 설정 AP·목록 재생·절전/깨우기·OTA와 PC 자동 요약은 개발 중입니다.

[Windows·Linux 설치와 복구](tools/rust-usb-installer/README.md) · [모델과 결과 형식](pc/rust-native-ui/LOCAL-TRANSCRIPTION.md) · [실기기 점검표](docs/RUST_FIELD_CHECKLIST.md) · [변경 기록](CHANGELOG.md)
