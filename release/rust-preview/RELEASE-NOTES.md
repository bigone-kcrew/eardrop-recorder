# 이어들어 녹음기 0.1.0-preview.1

Windows 네이티브 앱과 Waveshare ESP32-S3-ePaper-1.54G용 Rust 펌웨어를 묶은 첫 설치 시험판입니다.

## 다운로드

| 목적 | 파일 |
| --- | --- |
| PC와 녹음기를 함께 시험 | `eardrop-kit-windows-x64-esp32s3-rust-preview.zip`을 풀고 **설치안내.html**을 엽니다. |
| PC에서 WAV·M4A 전사만 시험 | `eardrop-pc-windows-x64-rust-preview.zip`을 풀고 **pc-guide.html**을 엽니다. |
| 녹음기 펌웨어만 설치 | `eardrop-firmware-esp32s3-usb-rust-preview.zip`을 풀고 **usb-guide.html**을 엽니다. |
| 다운로드 검증 | **SHA256SUMS.txt**에서 ZIP의 SHA-256을 확인합니다. |

## 변경점

- **New** · Windows 독립 창에서 Whisper tiny를 내려받아 WAV·M4A를 전사하고 새 TXT로 저장합니다.
- **New** · PC 수신기가 받은 녹음을 네이티브 앱에서 선택해 전사할 수 있습니다. 수신기는 기기별 토큰과 HTTPS 인증서 지문을 사용합니다.
- **New** · ESP32-S3 펌웨어가 SD에 WAV를 저장하고 같은 Wi-Fi에서 PC 수신기로 전송합니다.
- **Fix** · 진행 중인 전송보다 녹음을 우선합니다. 전송을 다시 시도할 때 서버가 확인한 위치부터 이어받습니다.

USB 설치 전 기존 SD 카드를 빼고, 안내에 따라 기기 내부 플래시를 전부 백업하고 검증하세요. 이 이미지는 USB 설치 전용입니다. Windows 전사와 수신 목록, ESP32-S3 빌드를 검증했습니다. 실제 기기의 녹음·무선 전송·복구는 실기기 시험 항목입니다. 설정 AP, 목록 재생, 절전·깨우기, OTA, PC 화자 분리와 회의록 생성은 준비 중입니다.
