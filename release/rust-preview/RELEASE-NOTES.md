# 이어들어 녹음기 0.1.0-preview.3

| 용도 | 받을 파일 |
| --- | --- |
| Windows PC 앱과 녹음기를 처음 설치 | **eardrop-kit-windows-x64-esp32s3-0.1.0-preview.3.zip** · 압축을 풀고 `설치안내.html` 열기 |
| Windows PC 앱만 업데이트 | **eardrop-pc-windows-x64-0.1.0-preview.3.zip** · 새 폴더에 풀고 `pc-guide.html` 열기 |
| Linux에서 USB 펌웨어 설치 또는 전사 | **eardrop-linux-x64-0.1.0-preview.3.tar.gz** · `USB-INSTALL.md`, `LOCAL-TRANSCRIPTION.md` 참고 |

## 변경점

- **New** · Windows PC 앱의 **기기 연결 · 펌웨어 설치**에서 COM 포트를 선택해 설치합니다. 통합 ZIP에서는 동봉된 이미지가 자동으로 표시되고, 이미지를 직접 고를 수도 있습니다.
- **New** · Linux용 `eardrop-firmware` CLI로 같은 USB 이미지를 설치합니다. Windows와 Linux 모두 이미지 해시, 8MB 전체 백업 및 기기와의 대조를 마친 뒤 설치합니다.
- **Fix** · 수동 설치 안내에 Windows CMD에서 사용할 수 있는 SHA-256 확인 명령을 넣었습니다.

펌웨어 이미지는 preview.2와 같습니다. 기기는 Waveshare ESP32-S3-ePaper-1.54G (8MB)용이며 이미 Rust 펌웨어를 쓰고 있다면 이번 업데이트 때문에 다시 설치할 필요가 없습니다. Windows 설치 창은 공식 USB 도구를 처음 실행할 때 다운로드합니다. Linux CLI는 Python 3와 esptool 4.11.0이 필요합니다.

Windows CI에서 PC 앱이 설치 창을 여는 과정을 확인했고, Linux에서는 모의 기기로 백업·설치·검증 순서와 해시 불일치 차단을 확인했습니다. 실기기 USB 설치와 복구는 시험이 남아 있습니다.
