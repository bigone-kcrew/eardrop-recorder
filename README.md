<p align="center"><img src="docs/images/eardrop-icon.png" width="128" alt="이어들어 녹음기 아이콘"></p>

# 이어들어 녹음기 (Eardrop)

버튼 두 개로 담고, 글로 이어 보는 음성 기록 도구입니다. Waveshare ESP32-S3-ePaper-1.54G로 녹음하고, Windows 네이티브 앱에서 받은 녹음이나 WAV·M4A 파일을 로컬에서 전사합니다.

첫 Rust 릴리즈는 **설치 시험판**입니다. [Rust 시험판 다운로드](https://github.com/bigone-kcrew/eardrop-recorder/releases/tag/v0.1.0-preview.3)에서 처음 시작할 때는 통합 킷 ZIP을 받으세요. PC만 시험하려면 PC 전용 ZIP으로 시작할 수 있습니다. 압축 안에 PC 실행, 모델 설치, 수신 설정, 기기 USB 설치와 복구 순서를 담았습니다.

공개 음성으로 Windows 전사·TXT 저장과 수신 목록을 검증했습니다. ESP32-S3 펌웨어는 타깃 컴파일을 확인했으며 실제 기기의 녹음·Wi-Fi 전송·재부팅 복구는 실기기 시험 항목입니다. 설정 AP, OTA, 녹음 목록 재생, 절전·깨우기, PC 자동 요약은 시험판의 실행 경로에 연결되어 있지 않습니다.

- [설치 순서](release/rust-preview/README.md)
- [펌웨어 설치와 복구 · Windows 앱과 Linux CLI](tools/rust-usb-installer/README.md)
- [한국어 모델, 회의 화자 구분, 결과 저장과 Linux CLI](pc/rust-native-ui/LOCAL-TRANSCRIPTION.md)
- [수신기 연결](pc/dist_files/수신기%20연결.html)
- [실기기 점검표](docs/RUST_FIELD_CHECKLIST.md)
- [ESP32 펌웨어 빌드](firmware/rust-device/README.md)
- [Windows 앱 빌드](pc/rust-native-ui/README.md)
- [변경 기록](CHANGELOG.md)
