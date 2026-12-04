"""PC 사양 점검과 모델 추천."""
import os
import shutil
import sys
from dataclasses import dataclass
from pathlib import Path

MIN_CORES = 4
MIN_RAM_GB = 8
MIN_DISK_GB = 6
RAM_TOLERANCE_GB = 0.75  # 보고되는 총 RAM은 표기 용량보다 조금 작다


@dataclass
class HwInfo:
    cores: int
    ram_gb: float
    avx2: "bool | None"
    free_disk_gb: float


def _read_ram_gb() -> float:
    if sys.platform == "win32":
        import ctypes

        class MEMORYSTATUSEX(ctypes.Structure):
            _fields_ = [
                ("dwLength", ctypes.c_ulong), ("dwMemoryLoad", ctypes.c_ulong),
                ("ullTotalPhys", ctypes.c_ulonglong), ("ullAvailPhys", ctypes.c_ulonglong),
                ("ullTotalPageFile", ctypes.c_ulonglong), ("ullAvailPageFile", ctypes.c_ulonglong),
                ("ullTotalVirtual", ctypes.c_ulonglong), ("ullAvailVirtual", ctypes.c_ulonglong),
                ("ullAvailExtendedVirtual", ctypes.c_ulonglong),
            ]

        st = MEMORYSTATUSEX()
        st.dwLength = ctypes.sizeof(MEMORYSTATUSEX)
        if not ctypes.windll.kernel32.GlobalMemoryStatusEx(ctypes.byref(st)):
            raise OSError("GlobalMemoryStatusEx 실패")
        return st.ullTotalPhys / 1024 ** 3
    with open("/proc/meminfo", encoding="ascii") as f:
        for line in f:
            if line.startswith("MemTotal:"):
                return int(line.split()[1]) / 1024 ** 2
    raise OSError("MemTotal 없음")


def _read_avx2() -> "bool | None":
    if sys.platform == "win32":
        import ctypes
        return bool(ctypes.windll.kernel32.IsProcessorFeaturePresent(40))
    with open("/proc/cpuinfo", encoding="ascii", errors="ignore") as f:
        for line in f:
            if line.startswith("flags"):
                return "avx2" in line.split(":", 1)[1].split()
    return None


def _free_disk_gb(path: Path) -> float:
    p = Path(path).absolute()
    while not p.exists() and p != p.parent:
        p = p.parent
    return shutil.disk_usage(p).free / 1024 ** 3


def probe(path: Path) -> HwInfo:
    try:
        ram = float(_read_ram_gb())
    except Exception:
        ram = 0.0
    try:
        avx2 = _read_avx2()
    except Exception:
        avx2 = None
    try:
        disk = _free_disk_gb(path)
    except Exception:
        disk = 0.0
    return HwInfo(cores=os.cpu_count() or 1, ram_gb=ram, avx2=avx2, free_disk_gb=disk)


def problems(info: HwInfo) -> "list[str]":
    out = []
    if info.cores < MIN_CORES:
        out.append(f"CPU 코어가 {info.cores}개입니다. 최소 {MIN_CORES}개가 필요합니다.")
    if info.ram_gb + RAM_TOLERANCE_GB < MIN_RAM_GB:
        out.append(f"RAM이 {info.ram_gb:.1f}GB입니다. 최소 {MIN_RAM_GB}GB가 필요합니다.")
    if info.free_disk_gb < MIN_DISK_GB:
        out.append(f"디스크 여유 공간이 {info.free_disk_gb:.1f}GB입니다. 최소 {MIN_DISK_GB}GB가 필요합니다.")
    if info.avx2 is False:
        out.append("CPU가 AVX2 명령을 지원하지 않습니다. AVX2를 지원하는 CPU가 필요합니다.")
    return out


def recommend(info: HwInfo) -> str:
    ram = info.ram_gb + RAM_TOLERANCE_GB
    if ram < 8 or info.cores < 4:
        return "small"
    if info.cores >= 8 and ram >= 16:
        return "large-v3"
    return "medium"
