# 변경 기록

## 0.1.0-preview.1

### Added

- Windows 네이티브 앱, Whisper 설치와 모델 해시 확인, WAV·M4A 로컬 전사 및 TXT 저장
- 기기별 토큰을 사용하는 HTTPS 수신과 수신 목록에서 선택한 녹음의 전사
- ESP32-S3 USB 설치용 이미지 및 설치·복구 안내

### Changed

- Windows 앱과 ESP32-S3 펌웨어의 실행 경로를 Rust로 전환했습니다. 음성 인식에는 Rust에서 Whisper 네이티브 엔진을 호출합니다.

### Fixed

- 전송 중 녹음을 시작하면 녹음이 SD 작업을 우선할 수 있도록 했습니다.
- 수신 재개와 결과 저장에서 기존 파일을 보존하고, 권한이 넓어진 Windows 수신 저장소의 재열기를 거부합니다.
