<p align="center"><img src="docs/images/eardrop-icon.png" width="100" alt=""></p>

<h1 align="center">이어들어 녹음기</h1>

<p align="center">버튼 두 개로 담고, 글로 이어 보는 기록</p>

Windows 앱으로 녹음기에서 음성 메모와 회의를 가져와 전사합니다. WAV·M4A 파일을 바로 열 수도 있습니다.

## 다운로드

[**Windows 통합 키트 · CPU 엔진 포함**](https://github.com/bigone-kcrew/eardrop-recorder/releases/download/v1.0.1/eardrop-kit-1.0.1-windows-x64-cpu.zip)

처음 사용한다면 이 파일을 받으세요. Windows 앱, USB 설치용 펌웨어, 이용안내가 들어 있습니다.

- [Windows 기본 키트](https://github.com/bigone-kcrew/eardrop-recorder/releases/download/v1.0.1/eardrop-kit-1.0.1-windows-x64.zip) · 실행 엔진을 이미 마련한 경우
- [Linux USB 도구](https://github.com/bigone-kcrew/eardrop-recorder/releases/download/v1.0.1/eardrop-kit-1.0.1-linux-x64-usb.zip) · 펌웨어 설치와 기기 설정
- [상세 사용설명서 · 오프라인 HTML](https://github.com/bigone-kcrew/eardrop-recorder/releases/download/v1.0.1/eardrop-user-manual-1.0.1-ko.html) · 설치, 버튼 조작, 전송, 전사와 문제 해결
- [v1.0.1 변경사항과 확인값](https://github.com/bigone-kcrew/eardrop-recorder/releases/tag/v1.0.1)

## Windows 앱

![이어들어 녹음 목록. 왼쪽에 주 메뉴, 오른쪽 위에 녹음기 USB 연결 표시.](pc/tauri-desktop/guide-images/desktop.png)

*합성 녹음과 모의 USB 연결로 찍은 새 앱 화면입니다.*

1. ZIP 전체를 풀고 `이용안내.html`을 엽니다. `eardrop-desktop.exe`를 실행합니다.
2. **앱 설정 → 전사·화자 구분**에서 모델을 설치합니다. **녹음**에서 WAV·M4A를 열고 **전사 시작**을 누릅니다.
3. **전사 결과**에서 결과를 열거나 내보냅니다. **HTML에 음성 포함**을 고르면 HTML 하나로 공유하고 발언 구간을 들을 수 있습니다.

회의를 전사할 때 화자 구분을 켜면 발언을 화자별로 표시합니다. 이름과 소속, 간사, 색상을 편집할 수 있습니다. HTML·Markdown·TXT·CSV·JSON으로 내보낼 수 있습니다.

## 녹음기

![녹음기의 대기 화면, 녹음 중 화면, 녹음 완료가 표시된 대기 화면.](docs/images/rust-device-screens.png)

*Waveshare ESP32-S3-ePaper-1.54G용 펌웨어가 예시 데이터로 그린 화면입니다.*

**녹음기 관리 → 펌웨어**에서 USB로 백업하고 설치합니다. 설치 후 **녹음기 관리 → 기기 설정**에서 전송 대상을 고릅니다.

- **PC 단독** · 서버 없이 USB로 받습니다. PC 저장이 확인된 녹음은 SD 원본이 지워지고 대기에서 빠집니다.
- **서버 1개 또는 2개** · Wi-Fi로 서버에 전송하고 USB로도 복사할 수 있습니다. 서버가 완료를 응답하면 전송 대기에서 빠집니다.

<details>
<summary>PC 단독 설정 화면</summary>
<br>
<img src="pc/tauri-desktop/guide-images/device-delivery.png" alt="녹음기 관리에서 PC 단독 USB를 선택한 화면">
</details>

PC와 USB 케이블을 뺀 상태에서 **BOOT와 PWR을 함께 3초** 누르면 QR 설정이 열립니다. 아이폰에서 설정 창이 자동으로 열리지 않으면 EARDROP Wi-Fi에 연결한 채 Safari에 `http://192.168.4.1`을 입력하세요.

## 문서와 검증

- [기기 설치와 복구](firmware/rust-device/USB-TEST.md)
- [전사 모델과 실행 엔진](pc/rust-native-ui/LOCAL-TRANSCRIPTION.md)
- [실기기 점검표](docs/RUST_FIELD_CHECKLIST.md)
- [변경 기록](CHANGELOG.md) · [버전 관리](release/VERSIONING.md)

Windows 앱 실행과 HTML 내보내기, ESP32-S3 빌드를 CI에서 확인합니다. USB 원본 처리, 절전·깨우기 및 Wi-Fi 전송은 최신 펌웨어로 실기기 확인이 남아 있습니다.
