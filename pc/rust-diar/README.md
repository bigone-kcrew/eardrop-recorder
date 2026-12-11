# Rust 화자 구분 실행 실험

이 코드는 기존 PC 프로그램에 연결되지 않은 실험입니다. Rust가 직접 모델을 추론하지 않습니다. **신뢰할 수 있는 NVIDIA NeMo-Speech.cpp 외부 C++ 실행 파일**과 별도로 내려받은 Nemotron-3 GGUF를 로컬 프로세스로 실행하고 JSON 구간을 읽습니다. 결과 화자 번호는 기존 처리 규칙에 맞춰 1부터가 아닌 0부터 시작합니다.

호출자는 실행 파일, 모델, WAV 경로를 직접 제공합니다. 셸을 사용하지 않으며 실제 절대 경로와 파일 존재를 확인합니다. 표준 입력을 닫고 표준 오류를 버리며, 표준 출력은 최대 8 MiB만 보관합니다. 환경변수는 제거하고 Windows `SystemRoot` 및 `NO_COLOR`만 전달합니다. 제한 시간과 취소가 가능하며, 해당 조건에서 직접 실행한 프로세스를 종료합니다. 출력 오류에 파일 경로·전사·표준 오류 원문은 넣지 않습니다.

**보안 한계:** 실행 파일과 동적 라이브러리는 호출 시 자동으로 서명·해시 검증하지 않습니다. 임의의 실행 파일이나 변조된 DLL을 사용하면 로컬 오디오·파일·네트워크 접근이 가능하므로 신뢰된 실행 파일만 사용해야 합니다. 환경변수 제거가 네트워크 차단이나 샌드박스를 뜻하지는 않습니다. timeout·취소 시 직접 실행한 프로세스만 종료하며 별도 자식 프로세스 전체 종료는 보장하지 않습니다. 이 문제와 설치/무결성 검증이 해결되기 전에는 실제 사용자 녹음을 연결하지 않습니다.

## 검증한 공개 파일

- NeMo-Speech.cpp 0.3.1 Linux x86-64 CPU: 공식 배포 `nemo-speech-0.3.1-linux-x86_64-cpu.tar.gz`, SHA-256 `3613e32436ed8a760b6faafdb70121c53fe2a39341df33182fd946685d712e68`.
- NeMo-Speech.cpp 0.3.1 Windows x86-64 CPU: 공식 배포 `nemo-speech-0.3.1-windows-x86_64-cpu.zip`, SHA-256 `18b422adc6866fcc0778c6505a5ea0bd5d4e10e4916cde6b8687b63ac25ae3c8`.
- [NVIDIA Nemotron-3-Diarization Q8 GGUF](https://huggingface.co/nvidia/Nemotron-3-Diarization/blob/main/Nemotron-3-Diarization.q8_0.gguf): SHA-256 `08456d9e22cd9a323c0364d98375f3746d6e68507ebb705cd46438c534c7a3a1`.
- 공개 whisper.cpp 테스트 음성 `samples/jfk.wav`: SHA-256 `59dfb9a4acb36fe2a2affc14bacbee2920ff435cb13cc314a08c13f66ba7860e`.

모델·런타임·음성은 저장소나 CI 결과물에 포함하지 않습니다. GGUF는 이전 Python의 safetensors 모델과 형식이 다릅니다. 단일 공개 영어 화자 음성의 실행 검사는 다중 화자 분리 정확도, 한국어 품질, 장시간 화자 번호 유지, 처리 속도나 메모리 요구량을 보장하지 않습니다.

## 라이선스

NeMo-Speech.cpp의 NVIDIA 작성 코드는 Apache-2.0이며, 공식 바이너리는 별도의 제3자 구성요소와 고지를 포함합니다. NVIDIA 모델은 [OpenMDW-1.1](https://openmdw.ai/license/1-1/)로 표시되어 있고, 모델 자료를 배포하면 라이선스 사본과 해당 출처 고지를 유지해야 합니다. Windows 바이너리에 들어 있는 Microsoft 런타임을 포함해 전체 구성물의 재배포 조건과 각 고지는 실제 배포 전에 별도 감사가 필요합니다. 현재 바이너리나 모델을 배포하지 않습니다.
