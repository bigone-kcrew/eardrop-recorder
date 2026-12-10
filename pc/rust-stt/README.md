# Rust Whisper CPU 실험

이 크레이트는 이어들어 PC에 연결되지 않은 **실험**입니다. `whisper-rs`/`whisper.cpp`와 `rust-core`의 오디오 디코더로 GGML 모델을 CPU에서 실행합니다. 한국어 품질·긴 녹음·진행률·취소·VAD·화자 분리는 아직 검증하거나 구현하지 않았습니다.

기존 PC의 faster-whisper/CTranslate2 모델과 GGML 파일 형식은 다르며 모델을 다시 받아야 합니다. 기존 녹음·설정·모델은 읽거나 옮기지 않습니다. 모델을 프로그램에 포함하거나 자동으로 다운로드하지 않습니다.

## 빌드와 검증

Rust, CMake, C/C++ 빌드 도구가 필요합니다. 이 환경에서는 libclang 없이 사전 생성 바인딩으로 시험했습니다.

```sh
WHISPER_DONT_GENERATE_BINDINGS=1 cargo test --locked --manifest-path pc/rust-stt/Cargo.toml
```

공개 시험용 다국어 `ggml-tiny.bin`과 whisper.cpp의 공개 `jfk.wav`를 각각 별도로 받고 해시를 검증한 다음, 두 임시 파일 경로를 지정해야 실모델 시험이 실행됩니다. 개인 녹음을 사용하지 않습니다.

- 모델: `https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-tiny.bin`, SHA-256 `be07e048e1e599ad46341c8d2a135645097a538221678b7acdd1b1919c6e1b21`
- 공개 시험 음성: `https://raw.githubusercontent.com/ggml-org/whisper.cpp/master/samples/jfk.wav`, SHA-256 `59dfb9a4acb36fe2a2affc14bacbee2920ff435cb13cc314a08c13f66ba7860e`

```sh
EARDROP_TEST_WHISPER_MODEL=/tmp/ggml-tiny.bin EARDROP_TEST_WHISPER_WAV=/tmp/jfk.wav \
WHISPER_DONT_GENERATE_BINDINGS=1 cargo test --locked --manifest-path pc/rust-stt/Cargo.toml --test public_smoke -- --ignored
```

원하는 파일을 직접 전사하는 실험 명령은 `cargo run --manifest-path pc/rust-stt/Cargo.toml -- <GGML 모델 경로> <음성 파일 경로> [언어 코드]`입니다. 결과는 명령창에 표시되므로 다른 사람과 화면 또는 로그를 공유할 때 주의하세요. 기본 언어는 한국어입니다.

Windows x64는 위 Linux 사전 생성 바인딩을 쓰지 않고 `libclang`으로 Windows 바인딩을 생성해야 합니다. 별도 CI에서 Windows CPU 빌드와 실행을 확인합니다. 사용자 PC에서의 실행과 출력 품질은 그 시험만으로 보장되지 않습니다. `whisper-rs`는 Unlicense, 함께 빌드되는 `whisper.cpp`는 MIT이며 모델 제공처는 MIT로 표시합니다. 배포 전 모든 빌드 구성 요소의 고지와 모델 조건을 다시 확인해야 합니다.
