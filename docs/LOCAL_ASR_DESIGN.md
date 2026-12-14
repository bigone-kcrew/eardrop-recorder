# 한국어 로컬 전사 모델과 실행 장치 설계

Windows GUI와 Windows·Linux CLI에 같은 모델 목록과 조합 검증을 적용한다. 대상은 음성 메모, 강연, 회의 전사다. 현재 공개 시험판은 Whisper tiny, Cohere Transcribe 2 Nano·2, 선택형 Nemotron-3-Diarization을 CPU에서 실행한다.

## Whisper 모델

공식 다국어 모델의 whisper.cpp 변환 파일을 사용하고 한국어 힌트 `ko`를 기본으로 전달한다. 아래 용량은 다운로드 크기다. 실행에 필요한 RAM이나 VRAM은 모델과 엔진에 따라 별도로 확인한다.

| 모델 | CLI 이름 | 배포 파일 | 용도 |
| --- | --- | --- | --- |
| tiny | `whisper-tiny` | 기존 파일, 약 78 MB | 빠른 미리보기와 기존 설치 |
| small | `whisper-small` | `ggml-small-q5_1.bin`, 약 190 MB | CPU에서 쓰기 쉬운 한국어 전사 |
| medium | `whisper-medium` | `ggml-medium-q5_0.bin`, 약 539 MB | small과 turbo 사이의 비교 후보 |
| large-v3-turbo | `whisper-large-v3-turbo` | `ggml-large-v3-turbo-q5_0.bin`, 약 574 MB | GPU로 긴 녹음을 전사할 때 우선 시험할 모델 |
| large-v3 | `whisper-large-v3` | `ggml-large-v3-q5_0.bin`, 약 1.08 GB | 회의·강연 정확도 비교 기준 |

Cohere Transcribe 2 Nano·2도 같은 목록에서 고른다. Whisper tiny의 기존 CLI 이름인 `whisper`는 별칭으로 유지한다. 설정 파일에 저장된 이전 값 중 설치 또는 실행할 수 없는 값은 화면에 설명하고 다시 고르게 한다. 공식 다국어 모델부터 검증하고, 한국어 특화 파인튜닝 모델은 라이선스·변환 형식·공개 한국어 비교를 확인한 뒤 후보로 검토한다.

모델 항목 하나에 표시 이름, CLI ID, 엔진, 파일명, 출처 리비전, 크기, SHA-256을 둔다. 기존 내려받기와 검증을 재사용한다. 모델 파일은 배포 ZIP과 별도이며, 검증한 경로에서 읽어 대형 파일을 중복 적재하는 비용을 줄인다.

## 조합 선택

| 설정 | 선택지 |
| --- | --- |
| 전사 모델 | Whisper 5종 또는 Cohere 2종 |
| 전사 장치 | CPU, CUDA 장치, Vulkan 장치 |
| 화자 구분 | 끔, Nemotron-3-Diarization, 검증을 통과한 후보 |
| 화자 구분 장치 | 선택한 화자 구분 모델과 런타임에서 검증된 CPU·CUDA·Vulkan 장치. 화자 구분 사용 시 활성화 |

Windows GUI는 **받은 녹음**에서 이번 작업에 적용할 조합을 보여준다. **설정**에서는 같은 조합의 기본값을 편집한다. 실제로 연결된 모델과 장치만 선택할 수 있게 하며 감지됐지만 전용 엔진이 필요한 장치는 설치 방법을 표시한다. 음성 메모·강연은 화자 구분을 기본으로 끄고, 회의는 마지막에 저장한 설정을 사용한다. CPU를 초기 장치로 둔다.

Linux CLI와 Windows CLI도 같은 검증을 거친다. 다음은 제안하는 인터페이스다.

```bash
eardrop-transcribe meeting.m4a --models ./models --engines ./engines \
  --model whisper-large-v3-turbo --stt-device cuda:0 \
  --mode meeting --diarization nemotron --diar-device cpu --output meeting.md
```

`--diarize`는 기존처럼 회의에서 Nemotron을 켜는 별칭으로 유지한다. CLI 장치 지정은 `cpu`, `cuda:N`, `vulkan:N`을 사용한다. GPU 장치 번호는 백엔드마다 다를 수 있으므로 GUI에는 실제 장치 이름을 함께 표시한다. 선택한 백엔드나 장치가 없어 실행할 수 없으면 오류와 원인을 표시한다. 사용자가 CPU로 재시도할 수 있으며 CLI 종료 상태는 실패로 유지한다.

## 화자 구분 후보

Nemotron-3-Diarization(최대 8명)을 기준으로 비교한다. 후보별 모델·엔진 조합을 하나의 선택지로 표시하고, 선택한 후보에 필요한 모델만 설치한다.

| 우선순위 | 후보와 CLI ID | 실행·도입 기준 |
| --- | --- | --- |
| 1 | sherpa-onnx + pyannote Segmentation 3.0 + 3D-Speaker ERes2Net (`sherpa-3dspeaker`) | Windows·Linux CPU부터 검증한다. 구간 검출과 임베딩 모델을 함께 받아 클러스터링한다. 8명 초과 회의의 비교 후보로 삼되 인원 추정과 성능은 별도로 확인한다. 구성 모델별 라이선스와 출처를 확인한다. |
| 2 | pyannote Community-1 (`pyannote-community-1`) | Linux의 Python·PyTorch 별도 런타임에서 CPU·CUDA를 검증한다. 최초 공식 다운로드에는 Hugging Face 이용 조건 동의와 토큰이 필요하며 설치 후 오프라인 처리가 가능하다. 모델은 CC BY 4.0이다. 겹쳐 말하는 구간을 보존한 결과와 전사에 화자 하나를 붙이기 위한 결과를 모두 비교할 수 있다. |
| 3 | NVIDIA Streaming Sortformer 4spk v2.1 (`sortformer-4spk`) | 최대 4명인 회의의 비교 후보로 기존 NeMo-Speech.cpp 경로를 재사용할 수 있다. 7명으로 추정된 기존 녹음에는 부적합하다. 소규모 회의에서 정확도, 시간 또는 메모리 이점이 확인되면 선택지에 추가한다. |

첫 통합 대상은 **sherpa-onnx CPU**다. Community-1은 우선 Linux에서 검증하고, Windows 지원이나 sherpa-onnx의 CUDA·Vulkan 항목은 해당 조합을 검증한 뒤 표시한다. 후보별로 발화 구간을 공통 형식으로 변환해 Whisper·Cohere와 같은 방식으로 결합한다. 기존 Nemotron 결과에 적용되는 8화자 검증을 다른 후보의 화자 번호에 적용하지 않는다.

검증에는 한국어 다인 회의, 겹쳐 말하기, 발화가 끊겼다가 다시 등장하는 화자, 8명 초과 녹음을 포함한다. 정답 화자 구간이 있는 음원에서 화자 구분 오류율(DER), 화자 수 오차, 전사와 합친 뒤 잘못 붙은 화자 번호, 처리 시간과 메모리를 비교한다.

[공식 sherpa-onnx 화자 구분 예제](https://k2-fsa.github.io/sherpa/onnx/c-api/html/speaker_diarization.html) · [pyannote Community-1 모델 카드](https://huggingface.co/pyannote/speaker-diarization-community-1) · [NVIDIA Sortformer 4spk v2.1 모델 카드](https://huggingface.co/nvidia/diar_streaming_sortformer_4spk-v2.1)

## 엔진과 배포

Whisper CPU 전사는 기존 whisper.cpp 경로를 확장한다. Whisper GPU는 CUDA·Vulkan용 CrispASR 실행 엔진으로 연결해 CPU 킷에도 드라이버 의존성이 생기지 않게 한다. Cohere는 CrispASR, Nemotron과 Sortformer는 NeMo-Speech.cpp의 장치 선택을 사용한다. sherpa-onnx와 Community-1은 각 런타임에서 확인된 장치를 사용한다. 각 실행 전에 엔진이 해당 백엔드와 장치를 지원하는지 확인한다. 엔진이 GPU를 선택했다는 증거를 제공하지 못하면 해당 조합을 검증 완료로 표시할 수 없다.

전사를 끝낸 뒤 엔진을 해제하고 화자 구분을 실행한다. 같은 GPU를 고른 경우에도 두 모델을 동시에 올릴 필요가 없다. 두 결과는 기존 타임스탬프 병합과 TXT·Markdown·CSV·JSON 저장 경로로 보낸다. Cohere의 단어 시각과 Whisper가 제공하는 구간·토큰 시각은 정밀도가 다를 수 있으므로, 화자 전환 검증에 동일한 회의 음원을 사용한다. 구간 시각만 있는 경우 화자 경계가 거칠 수 있음을 알려 준다.

## GPU 작업 단계

각 단계는 해당 조합의 테스트 결과와 남은 항목을 기록하고 종료한다. 다음 작업은 표의 완료 지점부터 이어간다. Whisper 모델 확대와 화자 구분 후보 비교는 CPU에서도 진행할 수 있다.

| 단계 | 범위 | 완료 확인 |
| --- | --- | --- |
| 0. CPU 기준선 | 현재 한국어 전사와 Nemotron 결합, 설치된 런타임의 장치 옵션 확인 | 고정 공개 음원으로 CPU 전사·화자 구분과 원본 보존 확인 |
| 1. 전사 CUDA | CLI에서 RTX 3050용 Cohere CUDA를 먼저 연결하고 화자 구분은 CPU 사용 | GPU 없는 CI에서 호환 빌드와 장치 없음 오류 확인. RTX 3050에서 GPU 사용·시간·VRAM 실측 |
| 2. 전사 Vulkan과 Whisper | 5825U에서 Cohere Vulkan 검증. Whisper CUDA·Vulkan은 백엔드별로 한 조합씩 추가 | 각 엔진이 선택한 GPU를 확인하고 동일 음원으로 CPU와 비교 |
| 3. 화자 구분 GPU | Nemotron CUDA, Vulkan을 순서대로 추가. 전사와 분리한 장치 선택 검증 | GPU+CPU와 같은 GPU를 순차 사용하는 조합에서 화자 결과와 피크 메모리 비교 |
| 4. GUI와 배포 | 검증된 CLI 조합을 Windows GUI에 연결하고 CPU 킷과 GPU 엔진 설치 안내 정리 | Windows 패키지 다운로드·장치 선택·출력 저장 확인. 장비별 검증 상태를 릴리즈에 명시 |

### 재개 지점

- 0단계 장치 확인. 현재 Whisper는 `use_gpu(false)`, Cohere는 `-ng`, Nemotron은 `--device cpu`를 사용한다. 설치된 CrispASR 0.8.59의 도움말에서 `--gpu-backend`와 `--device`를 확인했다. 이 바이너리에 컴파일된 백엔드는 CPU다. 설치된 NeMo-Speech.cpp 0.3.1의 `doctor`도 CPU만 표시했다.
- 0단계 CPU 전사 확인. 공개 한국어 WAV(SHA-256 `412acdb1bfa74ccb71ca7bbe339c39b3953f9b1e931e181359380658929f8941`)에서 Nano·2 각각을 Nemotron과 조합해 한국어와 화자 1개가 담긴 JSON을 생성했다. 원본 해시가 같았다. 이 작업 환경의 1회 전체 처리 시간은 Nano 3.01초, 2 20.59초다. 모델 검증·초기화·화자 구분·저장을 포함한 수치이며 GPU 비교나 회의 정확도 측정값으로 사용하지 않는다.
- 작업 환경에서 GPU 장치 노드가 확인되지 않았다. GPU 없는 검증은 CI에서 진행할 수 있고, 실측은 RTX 3050과 5825U에서 각각 수행한다.
- 1단계 첫 작업은 Cohere CLI에 CUDA 장치 지정과 사용 불가 오류를 연결하는 것이다. Nemotron CPU 조합으로 먼저 통과시킨다.

### 구현 체크포인트

- Whisper small·medium·large-v3-turbo·large-v3를 CPU 모델 목록과 설치에 연결했다. 네 모델의 SHA-256이 일치했고 공개 한국어 WAV와 같은 음원의 44.1 kHz AAC-LC M4A에서 각각 전사와 원본 보존을 확인했다. Whisper GPU와 Cohere는 CrispASR, Nemotron은 NeMo-Speech.cpp에 장치 선택을 전달한다.
- Whisper·Cohere 전사와 Nemotron 화자 구분의 각 CUDA·Vulkan 지정에 대해, GPU가 없는 환경에서 오류로 종료하고 결과 파일을 만들지 않는 것을 확인했다.
- sherpa-onnx CPU 옵션은 두 가중치 다운로드와 SHA-256 검증, 공개 한국어 음원의 화자 표기까지 확인했다. 약 30분의 한국어 회의에서 기본 클러스터링이 구간 250개와 화자 라벨 65개를 반환했다. 같은 파일의 기존 Nemotron 결과는 7개 라벨이었다. 정답 화자 구간이 없어 정확도를 비교할 수 없고, sherpa-onnx는 실험 옵션으로 유지한다. Community-1과 Sortformer 4spk는 비교 후보로 남아 있다.
- 현재 GUI는 장치 식별자(`cpu`, `cuda:0`, `vulkan:0` 등)를 입력받는다. 실제 장치명 목록 표시는 별도 작업이다.
- 합성 엔진으로 Whisper CUDA 전사와 Nemotron Vulkan 화자 구분의 인자 전달, 장치 번호 보정, 결과 병합을 확인했다. Windows 최종 후보는 [Actions 49273781705](https://github.com/bigone-kcrew/eardrop-recorder/actions/runs/49273781705)에서 검증한다. 실제 GPU 가속과 장비별 속도·메모리 측정은 RTX 3050 및 5825U에서 묶어서 수행한다.

## 검증 기준

- **CPU**. 새 Whisper 모델 네 개를 실제 설치한 뒤 각각 공개 한국어 WAV와 M4A로 전사한다. 모델 바꾸기, 회의 화자 구분, GUI와 CLI의 일치, 출력과 원본 보존을 확인한다.
- **한국어 평가**. 공개 읽기 음성과 소음·겹침·한영 혼용을 포함한 회의 음성에서 문자 오류율(CER), 고유명사·숫자, 화자 전환을 비교한다. 개인 회의 파일은 작업 공간 안에서만 추가 검증에 사용한다. 정답 전사가 없는 파일은 CER 집계에서 제외한다.
- **GPU 없는 CI**. CUDA·Vulkan 빌드와 패키지의 의존성, CPU 경로, GPU 미탑재 환경의 오류 동작을 확인한다.
- **실장비**. RTX 3050 6GB에서 CUDA, Ryzen 7 5825U 내장 Radeon에서 Vulkan을 확인한다. 각 환경에서 실제 GPU 사용, 처리 시간, 피크 VRAM 또는 공유 메모리, CPU 재시도를 기록한다. 전사 GPU + 화자 구분 CPU를 먼저 확인하고 두 단계 모두 GPU인 조합도 실측한다.

## 실장비 일괄 확인표

장비마다 드라이버 버전과 엔진 패키지 버전을 기록하고, 같은 한국어 음원과 같은 모델로 CPU와 GPU를 비교한다. RTX 3050은 `cuda:0`, 5825U는 `vulkan:0`으로 시작하되 엔진 진단에 나온 장치 번호를 사용한다.

| 비교 | 전사 장치 | Nemotron 장치 |
| --- | --- | --- |
| 기준 | CPU | CPU |
| 전사 가속 | CUDA 또는 Vulkan | CPU |
| 화자 구분 가속 | CPU | CUDA 또는 Vulkan |
| 두 단계 가속 | CUDA 또는 Vulkan | 같은 GPU |

먼저 Cohere Nano, 다음에 Whisper large-v3-turbo로 확인한다. 짧은 음원의 안정성을 확인한 뒤 같은 긴 회의 파일에서 처리 시간, GPU 사용 여부, 최대 VRAM 또는 공유 메모리, 한국어 출력과 화자 번호를 확인한다. GPU 경로에서 오류가 발생하면 같은 모델을 CPU로 지정해 입력과 엔진 문제를 구분한다.

[OpenAI Whisper 모델](https://github.com/openai/whisper) · [whisper.cpp 모델 파일과 크기](https://huggingface.co/ggerganov/whisper.cpp/tree/main) · [Whisper GPU 빌드](https://github.com/ggml-org/whisper.cpp#nvidia-gpu-support) · [CrispASR 설치](https://github.com/CrispStrobe/CrispASR/blob/main/docs/install.md) · [NeMo 장치 선택](https://github.com/NVIDIA/NeMo-Speech.cpp/blob/main/docs/cli.md#select-a-backend)
