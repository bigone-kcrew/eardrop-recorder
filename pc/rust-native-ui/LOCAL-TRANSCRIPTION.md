# 로컬 전사와 결과 저장

Windows 앱의 **받은 녹음**에서 한국어 전사 모델과 문서 종류를 고릅니다. **결과 → 선택 모델 설치**로 Whisper tiny 또는 Cohere 모델을 설치합니다. 회의에서 화자를 나누려면 **Nemotron 설치** 후 **회의 화자 구분**을 켭니다. 파일 전사와 수신 목록의 선택 녹음 전사에서 같은 옵션을 씁니다.

**결과**에서 TXT, Markdown, CSV, JSON을 선택해 새 파일에 저장합니다. Markdown은 음성 메모, 강연 또는 회의에 맞춘 문서입니다. CSV에는 발언 시각과 텍스트가 들어가며 회의에서는 화자 필드도 들어갑니다. JSON에는 문서 유형, 발언 구간, 텍스트와 화자 번호가 들어갑니다. 현재 결과는 전사 기반입니다. AI 요약과 결정사항 자동 추출은 준비 중입니다.

## 엔진 준비

Whisper tiny는 앱에 들어 있는 엔진으로 실행합니다. Cohere와 Nemotron은 다음 공식 배포본을 풀어 실행 파일과 함께 제공된 라이브러리를 보존합니다.

- [CrispASR v0.8.59](https://github.com/CrispStrobe/CrispASR/releases/tag/v0.8.59) CPU 패키지의 `crispasr` 또는 `crispasr.exe`는 두 Cohere 모델에 사용합니다.
- [NeMo-Speech.cpp v0.3.1](https://github.com/NVIDIA/NeMo-Speech.cpp/releases/tag/v0.3.1) CPU 패키지의 `nemo-speech` 또는 `nemo-speech.exe`는 Nemotron 화자 구분에 사용합니다.
- Windows에서는 CrispASR의 실행 파일과 함께 제공된 DLL을 앱 파일 옆 `engines/crispasr/`에, NeMo-Speech.cpp의 `bin` 폴더 내용은 `engines/nemo-speech/`에 둡니다. 두 엔진의 DLL을 섞지 마세요. Linux에서도 `--engines`로 지정한 폴더 아래 각 엔진을 따로 두거나 실행 파일을 직접 배치할 수 있습니다.
- 모델 설치는 인터넷을 사용하며 다운로드한 파일을 SHA-256으로 검증합니다. 전사와 화자 구분은 로컬 오디오를 사용합니다.

| 모델 | 설치 이름 | 다운로드 |
| --- | --- | --- |
| Whisper tiny | `whisper` | 약 78 MB |
| Cohere Transcribe 2 Nano Q4 | `cohere-nano` | 약 284 MB |
| Cohere Transcribe 2 Q4 | `cohere-2` | 약 1.25 GB |
| Nemotron-3-Diarization Q8 | `nemotron` | 약 107 MB |

## Linux 서버에서 실행

Rust와 C/C++ 빌드 도구, CMake, libclang이 설치된 환경에서 저장소 루트 기준으로 실행합니다. 빌드 후 CLI는 그래픽 환경 없이 실행됩니다.

```bash
cargo build --locked --release --manifest-path pc/rust-native-ui/Cargo.toml --bin eardrop-transcribe
cli=pc/rust-native-ui/target/release/eardrop-transcribe
models="$HOME/.local/share/eardrop-native/models"
engines="$HOME/.local/share/eardrop-native/engines"

"$cli" install cohere-nano --models "$models"
"$cli" install nemotron --models "$models"
"$cli" recording.m4a --models "$models" --engines "$engines" \
  --model cohere-nano --mode meeting --diarize --output meeting.md
```

`--mode memo`, `--mode lecture`로 문서 유형을 고릅니다. 파일 확장자로 `.txt`, `.md`, `.csv`, `.json`을 선택합니다. `eardrop-receive`는 녹음기를 받아 파일을 저장하는 별도 프로그램입니다. 저장된 WAV를 이 명령에 넣어 처리할 수 있습니다.
