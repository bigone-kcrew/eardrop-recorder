"""선택 설치 화자분리: nvidia/Nemotron-3-Diarization (OpenMDW-1.1, 최대 8명, 16 kHz 모노).

이 모듈은 표준 라이브러리만으로 import 된다. torch·transformers·numpy 는 실제 모델을 열 때
(_TransformersAdapter) 처음 불러온다. 모델은 화자 '번호'만 준다(누구인지는 모른다).

모델 어댑터(model_factory 가 돌려주는 객체)의 약속:
  frame_s                      한 프레임의 길이(초)
  offline(samples) -> frames   녹음 전체를 한 번에. frames 는 프레임마다 화자별 활성 확률 목록
  stream_plan(n) -> [(a, b, first, last)]  스트리밍 조각의 샘플 범위
  stream_step(samples, first, last, cache) -> (frames, cache)
                               조각 하나. cache(speaker_cache)를 다음 조각에 넘겨야 화자 번호가 이어진다.
samples 는 16비트 정수 샘플 배열(array('h'))이며, 길이와 조각 자르기만 쓴다.
"""
import importlib.util
import sys
import wave
from array import array
from typing import Callable

from . import catalog
from .base import Turn

SR = 16000
STREAM_OVER_S = 900.0  # 이보다 길면 스트리밍(speaker_cache 로 조각 사이 화자 번호 유지)
THRESHOLD = 0.5        # transformers extract_speaker_dict 의 기본값과 같다
MIN_GAP_S = 0.3        # 같은 화자 사이 이만큼 이하의 쉼은 이어 붙인다(추정값)
MIN_TURN_S = 0.2       # 이보다 짧은 구간은 버린다(추정값)

_DEPS_MSG = (
    "화자분리(Nemotron)에 필요한 추가 패키지가 설치되어 있지 않거나 버전이 맞지 않습니다: {what}. "
    "소스 폴더(pc)의 requirements-diar.txt 안내대로 torch(CPU용)와 transformers 개발판을 직접 설치하고 "
    "파이썬으로 실행해 주세요(exe 판에는 넣을 수 없습니다). 아니면 설정에서 '화자분리 안 함'을 고르세요.")
_NOT_DOWNLOADED_MSG = ("화자분리 모델(Nemotron)을 아직 내려받지 않았습니다. "
                       "설정 화면의 '화자분리 모델'에서 [내려받기]를 눌러 주세요.")
_PACKAGES = ("torch", "transformers", "numpy")


def _missing_packages() -> "list[str]":
    """불러오지 않고 설치 여부만 본다(torch 를 여는 데 수 초가 걸리므로)."""
    out = []
    for name in _PACKAGES:
        try:
            if importlib.util.find_spec(name) is None:
                out.append(name)
        except (ImportError, ValueError):
            out.append(name)
    return out


def frames_to_turns(frame_probs, frame_s: float, threshold: float = THRESHOLD,
                    min_gap_s: float = MIN_GAP_S, min_turn_s: float = MIN_TURN_S) -> "list[Turn]":
    """프레임별 화자 활성 확률 → 화자 구간.

    - 프레임마다 문턱(threshold)을 넘는 채널 중 확률이 가장 큰 하나만 고른다. 여러 명이 겹쳐 말하면
      우세한 화자 하나로 본다(merge 가 전사 구간에 화자를 하나만 붙이므로). 동률이면 번호가 작은 채널.
    - 같은 화자 구간 사이의 쉼이 min_gap_s 이하이면 잇고, min_turn_s 보다 짧은 구간은 버린 뒤 다시 잇는다.
    - 화자 번호는 처음 나온 순서대로 0..n-1 로 다시 매긴다(버려진 채널 때문에 번호가 비지 않게).
    """
    eps = 1e-9
    runs = []  # [채널, 시작 프레임, 끝 프레임(미포함)]
    for i, frame in enumerate(frame_probs):
        best = None
        for k, p in enumerate(frame):
            if p > threshold and (best is None or p > frame[best]):
                best = k
        if best is None:
            continue
        if runs and runs[-1][0] == best and runs[-1][2] == i:
            runs[-1][2] = i + 1
        else:
            runs.append([best, i, i + 1])

    def join(rs):
        out = []
        for r in rs:
            if out and out[-1][0] == r[0] and (r[1] - out[-1][2]) * frame_s <= min_gap_s + eps:
                out[-1][2] = r[2]
            else:
                out.append(list(r))
        return out

    runs = join([r for r in join(runs) if (r[2] - r[1]) * frame_s >= min_turn_s - eps])
    order: "dict[int, int]" = {}
    return [Turn(round(s * frame_s, 3), round(e * frame_s, 3), order.setdefault(ch, len(order)))
            for ch, s, e in runs]


def load_wav_16k(path) -> array:
    """16 kHz 모노 16비트 PCM WAV 를 정수 샘플 배열로 읽는다(녹음기는 항상 이 형식으로 쓴다)."""
    try:
        with wave.open(str(path), "rb") as w:
            ch, width, rate = w.getnchannels(), w.getsampwidth(), w.getframerate()
            if (ch, width, rate) != (1, 2, SR):
                raise RuntimeError(
                    "화자분리는 16 kHz 모노 16비트 PCM WAV 만 읽을 수 있습니다"
                    f"(이 파일: {rate} Hz, {ch}채널, {width * 8}비트).")
            data = w.readframes(w.getnframes())
        if not data:  # 녹음 중 꺼진 파일은 헤더의 길이가 0일 수 있다(펌웨어 wav_recover 와 같은 처리)
            with open(path, "rb") as f:
                raw = f.read()
            if raw[36:40] == b"data":
                data = raw[44:44 + (len(raw) - 44) // 2 * 2]
    except (wave.Error, EOFError, OSError) as e:
        raise RuntimeError(f"녹음 파일을 WAV 로 읽을 수 없습니다: {e}") from e
    samples = array("h")
    samples.frombytes(data)
    if sys.byteorder == "big":
        samples.byteswap()
    return samples


class NemotronDiarizer:
    def __init__(self, cache_dir, model_id: str = "nemotron", threads: int = 0,
                 model_factory=None, audio_loader=None, min_turn_s: float = MIN_TURN_S):
        self.cache_dir = cache_dir
        self.model_id = model_id
        self.threads = threads
        self.min_turn_s = min_turn_s
        self._load = audio_loader or load_wav_16k
        self._factory = model_factory
        if model_factory is None:
            # 준비물을 미리 확인한다. 엔진을 만들 때 실패해야 전사(수십 분)를 헛되이 하지 않는다.
            self._snap = catalog.snapshot_dir(self.model_id, self.cache_dir)
            if self._snap is None:
                raise RuntimeError(_NOT_DOWNLOADED_MSG)
            missing = _missing_packages()
            if missing:
                raise RuntimeError(_DEPS_MSG.format(what=", ".join(missing)))
            self._factory = self._default_factory

    def _default_factory(self):
        return _TransformersAdapter(self._snap, self.threads)

    @staticmethod
    def _check(cancel):
        if cancel():
            raise RuntimeError("취소됨")

    def diarize(self, wav_path: str, on_progress: Callable[[float], None],
                cancel: Callable[[], bool]) -> "list[Turn]":
        samples = self._load(wav_path)
        n = len(samples)
        on_progress(0.0)
        if n == 0:
            on_progress(1.0)
            return []
        model = self._factory()
        frames = []
        if n <= STREAM_OVER_S * SR:
            # 한 번에 넣는다. transformers 오프라인 모드는 안에서 조각내며 화자 번호를 잇는다.
            # (녹음을 직접 600초 조각으로 나누면 조각마다 번호가 다시 매겨진다 — 참고 구현의 경험)
            self._check(cancel)
            frames = list(model.offline(samples))
        else:
            cache, done = None, 0.0
            for a, b, first, last in model.stream_plan(n):
                self._check(cancel)
                out, cache = model.stream_step(samples[a:b], first, last, cache)
                frames.extend(out)
                done = max(done, min(1.0, b / n))
                on_progress(done)
        self._check(cancel)
        turns = frames_to_turns(frames, model.frame_s, THRESHOLD, MIN_GAP_S, self.min_turn_s)
        on_progress(1.0)
        return turns


class _TransformersAdapter:
    """실제 transformers 호출. 개발 환경에는 torch·transformers 가 없어 한 번도 실행해 보지 않았다(미확인).
    호출 순서는 모델 카드 README, transformers main 의 processing/modeling_nemotron3_diarization.py,
    참고 구현(CPU 실행 스크립트)을 따랐다."""

    def __init__(self, snap, threads: int):
        try:
            import numpy as np
            import torch
            from transformers import AutoModelForAudioFrameClassification, AutoProcessor
        except ImportError as e:
            raise RuntimeError(_DEPS_MSG.format(what=getattr(e, "name", None) or e)) from None
        if threads > 0:
            torch.set_num_threads(threads)
        try:  # 내려받은 폴더에서 연다(인터넷 접속 없음)
            self._proc = AutoProcessor.from_pretrained(str(snap))
            self._model = AutoModelForAudioFrameClassification.from_pretrained(str(snap)).eval()
        except ImportError as e:  # transformers 가 안에서 부르는 보조 패키지(예: librosa)가 없음
            raise RuntimeError(_DEPS_MSG.format(what=getattr(e, "name", None) or e)) from e
        except OSError as e:
            raise RuntimeError(
                "화자분리 모델 파일을 읽지 못했습니다. 파일이 손상되었거나 덜 받아졌을 수 있습니다. "
                f"모델 폴더의 models--nvidia--Nemotron-3-Diarization 을 지운 뒤 설정에서 다시 내려받아 주세요. ({e})"
            ) from e
        except (ValueError, KeyError, AttributeError) as e:
            # 예전 transformers 는 model_type 'nemotron3_diarization' 을 모른다(미확인: 정확한 예외 종류)
            raise RuntimeError(_DEPS_MSG.format(what=f"transformers 가 이 모델을 모름 ({e})")) from e
        self._np, self._torch = np, torch
        fe = self._proc.feature_extractor
        self.frame_s = fe.hop_length / fe.sampling_rate  # 160/16000 = 10 ms (extract_speaker_dict 와 같은 계산)

    def _wave(self, samples):
        np = self._np
        return np.frombuffer(samples, dtype=np.int16).astype(np.float32) / 32768.0

    def _run(self, inputs, **kw):
        inputs = inputs.to(self._model.device, dtype=self._model.dtype)
        with self._torch.inference_mode():
            out = self._model(**inputs, **kw)
        probs = out.logits.sigmoid()[0]  # (프레임, 8). logits.sigmoid() = 확률(모델 문서)
        mask = inputs.get("attention_mask")
        if mask is not None and mask.shape[-1] == probs.shape[0]:
            probs = probs[: int(mask[0].sum())]
        return probs.float().tolist(), out

    def offline(self, samples):
        frames, _ = self._run(self._proc(self._wave(samples), sampling_rate=SR))
        return frames

    def stream_plan(self, n):
        p = self._proc
        p.set_streaming_mode("low_latency")
        plan = [(0, p.num_samples_first_audio_chunk, True, False)]
        mfi = p.num_mel_frames_per_step
        i = p.audio_chunk_start(mfi)
        while i + p.num_samples_per_audio_chunk <= n:
            plan.append((i, i + p.num_samples_per_audio_chunk, False, False))
            mfi += p.num_mel_frames_per_step
            i = p.audio_chunk_start(mfi)
        plan.append((i, n, False, True))
        return plan

    def stream_step(self, samples, first, last, cache):
        kw = {"is_last_audio_chunk": True} if last else {}
        inputs = self._proc(self._wave(samples), sampling_rate=SR, is_streaming=True,
                            is_first_audio_chunk=first, **kw)
        frames, out = self._run(inputs, speaker_cache=cache)
        return frames, out.speaker_cache
