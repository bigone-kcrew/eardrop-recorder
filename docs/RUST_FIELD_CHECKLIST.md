# 이어들어 Rust 통합 검증

Windows 네이티브 앱, Rust 수신기, ESP32-S3 녹음기 실험 빌드의 검증 기록이다. 기기 설치와 복구 절차는 [USB 설치 안내](../firmware/rust-device/USB-TEST.md)에 있다.

| 확인한 범위 | 근거 |
|---|---|
| Windows 기본 앱 빌드, 모델 설치와 해시 검증, 공개 WAV·M4A의 전사 미리보기 | [Windows CI](https://github.com/bigone-kcrew/eardrop-recorder/actions) |
| 전사 결과를 새 TXT로 저장하고 원본 해시 유지 | [Windows 저장 CI](https://github.com/bigone-kcrew/eardrop-recorder/actions) |
| 실제 수신 형식의 녹음 ID로 목록에서 WAV를 선택해 전사하고 WAV·목록 DB 보존 | [Windows 목록 전사 CI](https://github.com/bigone-kcrew/eardrop-recorder/actions) |
| 합성 TLS 업로드, 수신기 재시작 후 전송 재개, SQLite에 중복 없이 등록 | [Windows 수신 CI](https://github.com/bigone-kcrew/eardrop-recorder/actions) |
| 기기별 페어링 CLI와 Windows 상위 폴더의 접근 권한 상속 확인 | [Windows 페어링 CI](https://github.com/bigone-kcrew/eardrop-recorder/actions) |
| 전용 저장소 생성 시 NTFS 권한 보호, 권한이 넓어진 저장소의 재열기 거부 | [Windows 권한 CI](https://github.com/bigone-kcrew/eardrop-recorder/actions) |
| ESP32-S3 녹음 실험 기능을 활성화한 타깃 컴파일 | [ESP32-S3 CI](https://github.com/bigone-kcrew/eardrop-recorder/actions) |
| 재부팅 후 전송 큐와 전자종이 상태 표시가 들어간 빌드의 타깃 컴파일 | [재전송 큐 CI](https://github.com/bigone-kcrew/eardrop-recorder/actions) · [전자종이 CI](https://github.com/bigone-kcrew/eardrop-recorder/actions) |
| 녹음·전송의 SD 접근을 조정하는 변경의 타깃 컴파일 | [ESP32-S3 SD 조정 CI](https://github.com/bigone-kcrew/eardrop-recorder/actions) |

## 기기와 PC를 함께 확인할 항목

기기 시험용 빌드와 복구 방법을 먼저 확정한다. 첫 시험은 여분 SD 카드, 시험용 페어링 정보, 짧은 녹음으로 진행한다. 현재 배포 파일에 Rust 실험 바이너리를 덮어쓰거나 SD 갱신 파일로 사용하지 않는다.

1. **녹음과 저장.** 버튼으로 시작·마커·정지를 수행한다. SD의 WAV를 재생하고 메타데이터의 구분, 지속 시간, 마커를 대조한다. 녹음 중 SD 용량 부족이나 전원 중단 후 보존된 파일도 확인한다.
2. **전송과 재시도.** 시험 PC를 같은 네트워크에 연결하고 [페어링 안내](../pc/rust-core/COMPATIBILITY.md#페어링-파일을-rust-펌웨어-설정에-옮기기)에 따라 용도별 인증서 지문과 토큰을 설정한다. 올바른 지문에서만 업로드하고, 완료 확인 뒤에만 전송 완료 표시가 생기는지 확인한다. 지문을 한 자리 바꾼 시험에서는 서버에 HTTP 요청이 도착하지 않아야 한다. 연결 끊김 및 기기 재시작 뒤 재전송에 성공하고, PC 목록에는 한 건만 등록돼야 한다.
3. **전사와 결과.** Windows에서 파일 선택 대화상자로 시험 WAV·M4A를 선택해 전사한다. 실제 기기에서 받은 WAV도 수신 목록에서 선택해 전사한다. 결과 저장은 사용자가 선택한 새 파일에만 성공해야 한다. 기존 파일을 지정하면 기존 내용과 원본 녹음이 유지돼야 한다.
4. **대기와 설정.** 녹음 목록·재생, 전자종이 상태 표시, 설정 AP, 절전 복귀, 펌웨어 갱신은 실행 경로가 연결된 빌드에서 각각 확인한다.

녹음과 전송이 겹치는 시험도 한다. 긴 전송 도중 녹음을 시작하면 전송이 양보하고, 녹음이 끝난 뒤 이어서 보내야 한다. 화면 갱신 중에도 버튼을 놓치지 않고 녹음에 끊김이 없는지 확인한다.
