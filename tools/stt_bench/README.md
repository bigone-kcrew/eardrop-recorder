# STT·화자분리 측정 (서버에서 실행)

`bench.py`는 임의의 오디오(WAV 등)를 16kHz 모노로 바꿔 faster-whisper(와 선택적으로 pyannote)를 돌리고 시간·배속·GPU 메모리를 CSV로 남긴다.
이 스크립트는 아무것도 설치하지 않는다. 실행할 컴퓨터에 `faster-whisper`(필요하면 `pyannote.audio`)와 `ffmpeg`가 있어야 한다.

## 시험 순서(권장)
1. GPU 서버: `nvidia-smi`로 **기준선**(같은 GPU를 쓰는 다른 서비스가 있는지)을 먼저 본다. → `python3 bench.py <wav폴더> --device cuda --compute-type int8_float16 --out gpu.csv`
2. CPU 서버: `python3 bench.py <wav폴더> --device cpu --compute-type int8 --threads <코어 수> --out cpu.csv` (다른 서비스와 경합하지 않는 시간에, 한 번에 한 구성씩)
3. 화자분리는 `--diar pyannote/speaker-diarization-3.1`(Hugging Face 토큰은 `HF_TOKEN` 환경변수) 또는 서버에서 쓰는 다른 파이프라인으로 같은 파일에 대해 한 번 더.
4. 시험 파일은 실제 기기로 녹음한 것으로 준비한다(조용한 1인, 2인 대화, 먼 거리·소음, 짧은/긴 녹음). 외부 파일은 참고용일 뿐 기기 마이크 조건과 다르다.

## 결과 읽기
- `speed_x` = 오디오 길이 ÷ 처리 시간(배속). `gpu_peak_mb`는 **GPU 전체 사용량**(다른 프로세스 포함)이므로 `gpu_base_mb`와의 차이가 이 작업이 쓴 양이다.
- 전사문은 `<out>_text/`에 저장된다(개인정보가 들어갈 수 있으니 공유하지 말 것).
- NVIDIA Nemotron-3 화자분리는 이 스크립트에 넣지 않았다(API를 확인하지 못했다). 별도 스크립트로 같은 파일을 돌려 비교한다.
