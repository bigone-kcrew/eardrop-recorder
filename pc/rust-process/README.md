# Rust 처리 파이프라인 실험

앱에 연결되지 않은 실험 코드다. 디코딩과 whisper.cpp 추론, 선택적 화자분리, 발언 정렬, 선택적 OpenAI 호환 요약, Markdown/CSV 생성을 메모리에서 연결한다. 기본값으로 화자분리와 LLM은 꺼져 있고 이 Rust 코드는 결과 파일을 쓰거나 원본을 수정하지 않는다. 선택한 외부 화자분리 실행 파일에는 같은 보장을 강제하지 못한다. 결과 저장·실패 복구·모델 관리·설치·UI는 구현하지 않았다.

같은 Processor 인스턴스에서 동시 작업 하나만 허용한다. 취소는 단계 경계에서 확인하며 화자분리 자식 프로세스에는 전달된다. Whisper 추론과 LLM HTTP 요청이 이미 시작된 경우에는 완료나 요청 시간 초과까지 즉시 취소되지 않는다. 인스턴스를 여러 개 만들면 이 제한을 공유하지 않는다.

화자분리는 명시적으로 제공한 신뢰할 수 있는 NeMo-Speech 실행 파일과 모델을 사용하며 현재 WAV만 받는다. 외부 프로세스는 녹음 파일에 접근한다. 실행 파일과 DLL의 무결성을 검사하거나 네트워크·하위 프로세스를 격리하지 않는다. 신뢰할 수 없는 실행 파일을 사용하지 말 것. 자동 다운로드도 하지 않는다. 배포 전 각 구성요소와 모델의 라이선스 및 바이너리 출처 확인이 필요하다. 자세한 제약은 `../rust-diar/README.md` 참고.

실제 사용자 데이터로 연결하거나 제품용으로 배포하지 않는다. 시험에는 합성 입력과 공개 음성만 사용한다.

## 검증 방법

`cargo test --locked --manifest-path pc/rust-process/Cargo.toml`은 합성 데이터와 루프백 가짜 LLM만 사용한다. 이 시험에는 로컬 TCP 바인딩 권한이 필요하다. 실제 추론 시험은 기본적으로 건너뛰며 `EARDROP_TEST_PUBLIC_WAV`, `EARDROP_TEST_WHISPER_MODEL`, `EARDROP_TEST_DIAR_MODEL`, `EARDROP_TEST_DIAR_ENGINE`에 검증한 공개 시험 파일 경로를 지정하고 `cargo test --locked --manifest-path pc/rust-process/Cargo.toml --test public_inference -- --ignored`로 실행한다. 모델과 음성을 저장소나 배포물에 포함하지 않는다.

Linux에서 공개 JFK 음성과 Whisper tiny 및 NeMo CPU 모델의 연결을 시험했다. 이 파이프라인의 Windows 통합 시험, 한국어 품질, 긴 녹음의 메모리 사용량, 취소 지연, 사용자 환경의 전 과정은 아직 검증하지 않았다. 기존 개별 Whisper 및 NeMo 실험의 Windows 결과가 이 통합 파이프라인의 검증을 대신하지 않는다.
