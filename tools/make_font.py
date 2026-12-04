#!/usr/bin/env python3
"""화면용 한글 비트맵 글꼴 생성: Noto Sans CJK KR Bold → firmware/recorder/src/core/font_ko.h

글자 목록 = ASCII 0x20~0x7E + src/core/texts.h, screens.cpp 의 문자열 리터럴에 나온 글자.
안티앨리어싱 없음(4색 패널과 같은 조건). 사용: python3 -I tools/make_font.py
"""
import os
import re
import sys

from PIL import Image, ImageDraw, ImageFont

BOLD = "/usr/share/fonts/opentype/noto/NotoSansCJK-Bold.ttc"
SIZES = [12, 14, 16, 20, 24, 48]
root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
core = os.path.join(root, "firmware", "recorder", "src", "core")

chars = set(chr(c) for c in range(0x20, 0x7F))
for name in ("texts.h", "screens.cpp"):
    path = os.path.join(core, name)
    if not os.path.exists(path):
        continue
    for lit in re.findall(r'"((?:[^"\\]|\\.)*)"', open(path, encoding="utf-8").read()):
        chars.update(re.sub(r"\\.", "", lit))
chars.discard("\n")
codes = sorted(ord(c) for c in chars)

out = ["// 자동 생성: tools/make_font.py (Noto Sans CJK KR Bold, SIL OFL 1.1). 직접 고치지 말 것.",
       "#pragma once", "#include <stdint.h>", "",
       "struct Glyph { uint32_t code; uint8_t w, h; int8_t xoff; uint8_t yoff; uint8_t adv; uint32_t off; };",
       "struct FontSize { uint8_t px, lineH; uint16_t count; const Glyph* glyphs; const uint8_t* bits; };", ""]
tables = []
for px in SIZES:
    font = ImageFont.truetype(BOLD, px, index=1)
    ascent, descent = font.getmetrics()
    line_h = ascent + descent
    glyphs, bits = [], bytearray()
    for code in codes:
        ch = chr(code)
        adv = int(round(font.getlength(ch)))
        pad = px
        img = Image.new("L", (px * 3, line_h + px), 0)
        d = ImageDraw.Draw(img)
        d.fontmode = "1"
        d.text((pad, ascent), ch, font=font, fill=255, anchor="ls")
        bb = img.getbbox()
        if bb is None:
            glyphs.append((code, 0, 0, 0, 0, adv, len(bits)))
            continue
        crop = img.crop(bb)
        w, h = crop.size
        glyphs.append((code, w, h, bb[0] - pad, bb[1], adv, len(bits)))
        px_data = crop.load()
        for y in range(h):
            for xb in range(0, w, 8):
                v = 0
                for k in range(8):
                    x = xb + k
                    if x < w and px_data[x, y]:
                        v |= 0x80 >> k
                bits.append(v)
    out.append(f"static const Glyph g{px}[] = {{")
    for g in glyphs:
        out.append("  {%d,%d,%d,%d,%d,%d,%d}," % g)
    out.append("};")
    out.append(f"static const uint8_t b{px}[] = {{")
    for i in range(0, len(bits), 24):
        out.append("  " + ",".join(str(b) for b in bits[i:i + 24]) + ",")
    out.append("};")
    tables.append((px, line_h, len(glyphs)))
out.append("static const FontSize kFonts[] = {")
for px, lh, n in tables:
    out.append(f"  {{{px},{lh},{n},g{px},b{px}}},")
out.append("};")
out.append(f"static const int kFontCount = {len(tables)};")
with open(os.path.join(core, "font_ko.h"), "w", encoding="utf-8") as f:
    f.write("\n".join(out) + "\n")
print(f"font_ko.h: {len(codes)} glyphs x {len(SIZES)} sizes, {sum(os.path.getsize(os.path.join(core, 'font_ko.h')) for _ in [0])} bytes", file=sys.stderr)
