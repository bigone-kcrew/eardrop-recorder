#!/usr/bin/env python3
"""eardrop 아이콘 생성(표준 라이브러리만). 사용: python3 tools/make_icon.py
진한 zinc 둥근 사각형 안에 흰 물방울(drop)과 음파 막대 3개. pc/assets/eardrop.ico(16/32/48/256, PNG-in-ICO)와
pc/assets/eardrop-256.png(미리보기)를 쓴다."""
import math
import struct
import zlib
from pathlib import Path

BG = (24, 24, 27)      # zinc-900 (#18181b)
FG = (250, 250, 250)   # zinc-50
SS = 4                 # 한 변당 표본 수(안티앨리어싱)


def _in_rrect(x, y, r=0.22):
    dx, dy = abs(x - .5) - (.5 - r), abs(y - .5) - (.5 - r)
    return math.hypot(max(dx, 0), max(dy, 0)) + min(max(dx, dy), 0) <= r


def _in_drop(x, y):
    cx, cy, r, ay = .5, .60, .27, .14
    if math.hypot(x - cx, y - cy) <= r:
        return True
    th = math.acos(r / (cy - ay))
    tx, ty = r * math.sin(th), cy - r * math.cos(th)
    if not ay <= y <= ty:
        return False
    return abs(x - cx) <= tx * (y - ay) / (ty - ay)


def _in_bars(x, y):
    for bx, h in ((.39, .12), (.5, .28), (.61, .18)):
        if abs(x - bx) <= .025 and abs(y - .62) <= h / 2:
            return True
    return False


def _pixel(x, y):
    if not _in_rrect(x, y):
        return None
    if _in_drop(x, y) and not _in_bars(x, y):
        return FG
    return BG


def render(n):
    rows = []
    for j in range(n):
        row = bytearray()
        for i in range(n):
            acc = [0, 0, 0]
            cov = 0
            for sj in range(SS):
                for si in range(SS):
                    c = _pixel((i + (si + .5) / SS) / n, (j + (sj + .5) / SS) / n)
                    if c:
                        cov += 1
                        for k in range(3):
                            acc[k] += c[k]
            if cov:
                row += bytes(a // cov for a in acc) + bytes([255 * cov // (SS * SS)])
            else:
                row += b"\0\0\0\0"
        rows.append(bytes(row))
    return rows


def png(n):
    raw = b"".join(b"\0" + r for r in render(n))

    def chunk(t, d):
        return struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d))

    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", n, n, 8, 6, 0, 0, 0))
            + chunk(b"IDAT", zlib.compress(raw, 9)) + chunk(b"IEND", b""))


def ico(sizes):
    imgs = [png(n) for n in sizes]
    head = struct.pack("<HHH", 0, 1, len(sizes))
    off = 6 + 16 * len(sizes)
    ent = b""
    for n, d in zip(sizes, imgs):
        ent += struct.pack("<BBBBHHII", n % 256, n % 256, 0, 0, 1, 32, len(d), off)
        off += len(d)
    return head + ent + b"".join(imgs), imgs


if __name__ == "__main__":
    out = Path(__file__).resolve().parent.parent / "pc" / "assets"
    out.mkdir(parents=True, exist_ok=True)
    data, imgs = ico((16, 32, 48, 256))
    (out / "eardrop.ico").write_bytes(data)
    (out / "eardrop-256.png").write_bytes(imgs[-1])
    print("wrote", out)
