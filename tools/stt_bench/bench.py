#!/usr/bin/env python3
"""수신 서버(CPU 또는 GPU)에서 돌리는 STT·화자분리 측정 스크립트. 의존 패키지는 서버에 직접 설치해 둔 것만 쓴다(이 스크립트는 설치하지 않는다).
사용 예:
  python3 bench.py wav폴더 --device cuda --compute-type int8_float16 --out result.csv
  python3 bench.py a.wav b.wav --device cpu --compute-type int8 --threads 16 --diar pyannote/speaker-diarization-3.1
기록: 오디오 길이, 모델 로드·처리 시간, 배속(오디오÷처리), GPU 메모리(기준선·최대, 같은 GPU를 쓰는 다른 프로세스 포함), 프로세스 최대 RAM.
전사문은 <out>.txt 폴더 옆에 저장된다. 한 번에 한 구성씩 돌릴 것(동시 실행하면 서로 경합해 값이 무의미).
"""
import argparse
import csv
import glob
import gc
import os
import resource
import subprocess
import tempfile
import threading
import time


def gpu_used_mb():
    try:
        out = subprocess.run(["nvidia-smi", "--query-gpu=memory.used", "--format=csv,noheader,nounits"], capture_output=True, text=True, timeout=5).stdout
        return int(out.split()[0])
    except Exception:
        return None


class VramPeak:
    def __enter__(self):
        self.base = gpu_used_mb()
        self.peak = self.base
        self._stop = False
        if self.base is not None:
            self.t = threading.Thread(target=self._poll, daemon=True)
            self.t.start()
        return self

    def _poll(self):
        while not self._stop:
            v = gpu_used_mb()
            if v is not None and v > self.peak:
                self.peak = v
            time.sleep(0.5)

    def __exit__(self, *a):
        self._stop = True


def to_16k_mono(src, dst):
    subprocess.run(["ffmpeg", "-y", "-loglevel", "error", "-i", src, "-ar", "16000", "-ac", "1", dst], check=True)


def duration_s(path):
    out = subprocess.run(["ffprobe", "-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0", path], capture_output=True, text=True).stdout
    return float(out.strip())


def free_gpu():
    gc.collect()
    try:
        import torch
        if torch.cuda.is_available():
            torch.cuda.empty_cache()
    except ImportError:
        pass


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("inputs", nargs="+", help="WAV 파일 또는 폴더")
    ap.add_argument("--out", default="bench_result.csv")
    ap.add_argument("--stt-model", default="large-v3")
    ap.add_argument("--device", default="cpu", choices=["cpu", "cuda"])
    ap.add_argument("--compute-type", default="int8")
    ap.add_argument("--threads", type=int, default=0, help="CPU 스레드(0=기본)")
    ap.add_argument("--beam", type=int, default=5)
    ap.add_argument("--language", default="ko")
    ap.add_argument("--diar", default="", help="pyannote 파이프라인 이름(예 pyannote/speaker-diarization-3.1). 비우면 화자분리 생략. HF_TOKEN 환경변수 필요")
    a = ap.parse_args()

    files = []
    for p in a.inputs:
        files += sorted(glob.glob(os.path.join(p, "*"))) if os.path.isdir(p) else [p]
    txt_dir = os.path.splitext(a.out)[0] + "_text"
    os.makedirs(txt_dir, exist_ok=True)

    from faster_whisper import WhisperModel
    with VramPeak() as vm:
        t0 = time.time()
        model = WhisperModel(a.stt_model, device=a.device, compute_type=a.compute_type, cpu_threads=a.threads)
        load_s = time.time() - t0
    print(f"STT 모델 로드 {load_s:.1f}s")

    rows = []
    with tempfile.TemporaryDirectory() as tmp:
        for f in files:
            wav = os.path.join(tmp, "x.wav")
            to_16k_mono(f, wav)
            dur = duration_s(wav)
            with VramPeak() as vm:
                t0 = time.time()
                segs, _ = model.transcribe(wav, language=a.language, beam_size=a.beam, vad_filter=True, condition_on_previous_text=False)
                text = "".join(f"[{s.start:7.1f}] {s.text.strip()}\n" for s in segs)  # 제너레이터라 여기서 실제 처리가 끝난다
                stt_s = time.time() - t0
            open(os.path.join(txt_dir, os.path.basename(f) + ".txt"), "w").write(text)
            rows.append({"file": os.path.basename(f), "audio_s": round(dur, 1), "stage": "stt", "model": a.stt_model, "device": a.device, "compute": a.compute_type,
                         "threads": a.threads, "load_s": round(load_s, 1), "proc_s": round(stt_s, 1), "speed_x": round(dur / stt_s, 2) if stt_s else "",
                         "gpu_base_mb": vm.base, "gpu_peak_mb": vm.peak, "rss_mb": resource.getrusage(resource.RUSAGE_SELF).ru_maxrss // 1024, "extra": ""})
            print(rows[-1])

        if a.diar:
            del model
            free_gpu()  # STT 모델을 내리고 화자분리를 올린다(작은 VRAM에서 직렬 처리하는 구성의 측정)
            import torch
            from pyannote.audio import Pipeline
            with VramPeak() as vm:
                t0 = time.time()
                pipe = Pipeline.from_pretrained(a.diar, use_auth_token=os.environ.get("HF_TOKEN"))
                if a.device == "cuda":
                    pipe.to(torch.device("cuda"))
                dload = time.time() - t0
            for f in files:
                wav = os.path.join(tmp, "x.wav")
                to_16k_mono(f, wav)
                dur = duration_s(wav)
                with VramPeak() as vm:
                    t0 = time.time()
                    d = pipe(wav)
                    ds = time.time() - t0
                spk = len({lab for _, _, lab in d.itertracks(yield_label=True)})
                rows.append({"file": os.path.basename(f), "audio_s": round(dur, 1), "stage": "diar", "model": a.diar, "device": a.device, "compute": "",
                             "threads": a.threads, "load_s": round(dload, 1), "proc_s": round(ds, 1), "speed_x": round(dur / ds, 2) if ds else "",
                             "gpu_base_mb": vm.base, "gpu_peak_mb": vm.peak, "rss_mb": resource.getrusage(resource.RUSAGE_SELF).ru_maxrss // 1024, "extra": f"speakers={spk}"})
                print(rows[-1])

    with open(a.out, "w", newline="") as fp:
        w = csv.DictWriter(fp, fieldnames=list(rows[0].keys()))
        w.writeheader()
        w.writerows(rows)
    print("저장:", a.out, "/ 전사문:", txt_dir)


if __name__ == "__main__":
    main()
