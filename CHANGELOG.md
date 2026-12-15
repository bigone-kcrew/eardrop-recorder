# 변경 기록

## 0.1.0-tauri-preview.7

- **Fix** · USB 설정 모드 진입을 보강하고, 설정 저장 응답을 전송한 뒤 녹음기를 재시작합니다. Windows에서 포트 열기 실패와 응답 시간 초과를 구분합니다.

## 0.1.0-tauri-preview.6

- **New** · USB로 녹음기 시각·Wi-Fi·서버 모드와 오디오를 설정합니다. Windows 앱과 Windows·Linux CLI를 지원합니다.
- **New** · 전사와 화자 구분 엔진이 인식하는 CUDA·Vulkan 장치를 점검하고 자동 설정 및 장치별 선택을 제공합니다.
- **Fix** · HTML 회의록의 회의 정보, 마커, 화자·소속·간사 편집과 수정본 저장을 복원했습니다. EXAONE·NIM·OpenRouter·자체 API 요약을 연결했습니다.
- **Fix** · 기기 녹음 목록과 WAV 재생을 연결했습니다. 기록 완료 시 자동 음량 조절의 적용 정보를 저장합니다.
- **Fix** · 대기 화면은 분이 바뀌거나 배터리 값이 조금 흔들릴 때 다시 그리지 않습니다.

## 0.1.0-tauri-preview.5

- **New** · 기기 대기 화면에 날짜·시각, 배터리, SD 여유 공간과 전송 대기 건수를 표시합니다. RTC 시각이 유효하면 녹음 시작 시각도 메타데이터에 남깁니다.
- **Fix** · 녹음이 끝나면 대기 화면으로 돌아가고 하단에 잠시 녹음 완료를 표시합니다.
- **Fix** · 동봉된 펌웨어를 PC 앱의 USB 설치에서 선택할 수 있도록 앱과 이미지의 해시를 맞췄습니다.

## 0.1.0-preview.3

- **New** · Windows PC 앱의 **기기 연결 · 펌웨어 설치**에서 USB 펌웨어를 설치합니다. 기존 8MB 플래시 백업과 검증을 마친 뒤 쓰기를 시작합니다.
- **New** · Linux용 eardrop-firmware로 같은 이미지의 백업·설치·검증을 실행합니다.
- **Fix** · 수동 설치 안내에 Windows CMD에서도 동작하는 SHA-256 명령을 추가했습니다.

## 0.1.0-preview.2

- **New** · Whisper tiny와 Cohere Transcribe 2·Nano 중 한국어 전사 모델을 선택합니다.
- **New** · 회의에 Nemotron-3-Diarization을 적용해 발언에 화자 번호를 표시합니다. 음성 메모·강연은 전사만 합니다.
- **New** · Windows GUI와 Linux·Windows CLI에서 TXT, Markdown, CSV, JSON으로 저장합니다.
- **Fix** · 44.1 kHz M4A에서 기존 입력 샘플 한도로 30분 전에 처리되던 문제를 완화했습니다.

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
