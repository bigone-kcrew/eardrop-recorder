# 로컬 전사와 결과 저장

Windows 앱의 **받은 녹음**에서 한국어 전사 모델과 문서 종류를 고릅니다. **결과 → 선택 모델 설치**로 Whisper 또는 Cohere 모델을 설치합니다. 회의에서 화자를 나누려면 **회의**에서 Nemotron 또는 sherpa-onnx를 고르고 **결과 → 화자 모델 설치**를 누릅니다. 파일 전사와 수신 목록의 선택 녹음 전사에서 같은 옵션을 씁니다.

**결과**에서 TXT, Markdown, CSV, JSON을 선택해 새 파일에 저장합니다. Markdown은 음성 메모, 강연 또는 회의에 맞춘 문서입니다. CSV에는 발언 시각과 텍스트가 들어가며 회의에서는 화자 필드도 들어갑니다. JSON에는 문서 유형, 발언 구간, 텍스트와 화자 번호가 들어갑니다. 현재 결과는 전사 기반입니다. AI 요약과 결정사항 자동 추출은 준비 중입니다.

## 엔진 준비

Whisper CPU 전사는 앱에 들어 있는 엔진으로 실행합니다. GPU 전사는 CrispASR을 사용합니다. Cohere와 Nemotron은 다음 공식 배포본을 풀어 실행 파일과 함께 제공된 라이브러리를 보존합니다.

- [CrispASR v0.8.59](https://github.com/CrispStrobe/CrispASR/releases/tag/v0.8.59) CPU 패키지의 `crispasr` 또는 `crispasr.exe`는 두 Cohere 모델에 사용합니다.
- [NeMo-Speech.cpp v0.3.1](https://github.com/NVIDIA/NeMo-Speech.cpp/releases/tag/v0.3.1) CPU 패키지의 `nemo-speech` 또는 `nemo-speech.exe`는 Nemotron 화자 구분에 사용합니다.
- Windows에서는 CrispASR의 실행 파일과 함께 제공된 DLL을 앱 파일 옆 `engines/crispasr/`에, NeMo-Speech.cpp의 `bin` 폴더 내용은 `engines/nemo-speech/`에 둡니다. 두 엔진의 DLL을 섞지 마세요. Linux에서도 `--engines`로 지정한 폴더 아래 각 엔진을 따로 두거나 실행 파일을 직접 배치할 수 있습니다.
- 모델 설치는 인터넷을 사용하며 다운로드한 파일을 SHA-256으로 검증합니다. 전사와 화자 구분은 로컬 오디오를 사용합니다.

| 모델 | 설치 이름 | 다운로드 |
| --- | --- | --- |
| Whisper tiny | `whisper-tiny` 또는 `whisper` | 약 78 MB |
| Whisper small Q5 | `whisper-small` | 약 190 MB |
| Whisper medium Q5 | `whisper-medium` | 약 539 MB |
| Whisper large-v3-turbo Q5 | `whisper-large-v3-turbo` | 약 574 MB |
| Whisper large-v3 Q5 | `whisper-large-v3` | 약 1.08 GB |
| Cohere Transcribe 2 Nano Q4 | `cohere-nano` | 약 284 MB |
| Cohere Transcribe 2 Q4 | `cohere-2` | 약 1.25 GB |
| Nemotron-3-Diarization Q8 | `nemotron` | 약 107 MB |
| sherpa-onnx Segmentation 3.0 + 3D-Speaker | `sherpa-3dspeaker` | 약 46 MB |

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

## 실행 장치 조합

받은 녹음 탭에 전사 장치와 화자 구분 장치를 따로 입력합니다. CLI의 대응 옵션은 `--stt-device`와 `--diar-device`입니다. 기본값은 `cpu`이며 장치 지정 형식은 `cuda:0`, `vulkan:0`입니다. GPU가 없거나 선택한 백엔드가 준비되지 않았으면 오류를 표시합니다.

- 선택한 백엔드용 CrispASR을 `engines/crispasr-cuda/` 또는 `engines/crispasr-vulkan/`에 둡니다. Nemotron은 NeMo 패키지의 `bin` 내용을 `engines/nemo-speech-cuda/` 또는 `engines/nemo-speech-vulkan/`에 둡니다. 각 실행 파일 옆에 동봉 라이브러리를 유지합니다.
- sherpa-onnx는 실험용 CPU 옵션입니다. 긴 회의에서 화자 수를 지나치게 많이 추정할 수 있으므로 실제 인원과 비교하고, 기본 회의 처리에는 Nemotron을 사용하세요. [sherpa-onnx v2.0.4 CPU 배포](https://github.com/k2-fsa/sherpa-onnx/releases/tag/v2.0.4)의 `sherpa-onnx-offline-speaker-diarization` 실행 파일과 필요한 라이브러리를 `engines/sherpa-onnx-offline-speaker-diarization/`에 둡니다. 설치할 때 두 가중치를 내려받아 검증합니다. [세그먼트 모델 원본 배포](https://github.com/k2-fsa/sherpa-onnx/releases/tag/speaker-segmentation-models) · [3D-Speaker 변환 배포](https://github.com/k2-fsa/sherpa-onnx/releases/tag/speaker-recongition-models)
- GPU 기능은 시험 경로입니다. RTX 3050 CUDA 및 5825U Vulkan의 가속·메모리는 실장비에서 확인해야 합니다.

```bash
"$cli" recording.m4a --models "$models" --engines "$engines" \
  --model whisper-large-v3-turbo --stt-device cuda:0 --mode meeting \
  --diarization nemotron --diar-device cpu --output meeting.md
```

`--diarization sherpa-3dspeaker`를 선택하면 sherpa-onnx로 같은 전사 결과에 화자 번호를 붙입니다. 예전의 `--diarize`는 Nemotron을 켭니다.
