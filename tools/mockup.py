"""4색 e-paper(200x200) 화면 시안 생성기. 실행: python3 -I tools/mockup.py
- 화면은 순수 4색(검정/흰색/노랑/빨강)으로만 그린다 (안티앨리어싱 끔 = 실제 패널과 같은 조건).
- 미리보기는 종이 질감 색으로 바꿔 3배 확대한다.
"""
import os
from PIL import Image, ImageDraw, ImageFont

OUT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "design")
os.makedirs(OUT, exist_ok=True)

K, W, Y, R = (0, 0, 0), (255, 255, 255), (255, 255, 0), (255, 0, 0)
PAPER = {K: (28, 28, 30), W: (233, 231, 222), Y: (231, 196, 38), R: (186, 44, 36)}

BOLD = "/usr/share/fonts/opentype/noto/NotoSansCJK-Bold.ttc"
REG = "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc"


def font(size, bold=True):
    return ImageFont.truetype(BOLD if bold else REG, size, index=1)


F10, F12, F14, F16, F20, F24, F48 = (font(s) for s in (10, 12, 14, 16, 20, 24, 48))


def new():
    img = Image.new("RGB", (200, 200), W)
    d = ImageDraw.Draw(img)
    d.fontmode = "1"
    return img, d


def t(d, xy, s, f=F14, fill=K, anchor="la"):
    d.text(xy, s, font=f, fill=fill, anchor=anchor)


def battery(d, x, y, pct, fill=K):
    d.rectangle([x, y, x + 20, y + 10], outline=fill, width=1)
    d.rectangle([x + 21, y + 3, x + 23, y + 7], fill=fill)
    w = round(16 * pct / 100)
    if w:
        d.rectangle([x + 2, y + 2, x + 1 + w, y + 8], fill=fill)


def chip(d, x, y, s, bg=K, fg=W, f=F12, pad=4):
    w = d.textlength(s, font=f)
    d.rectangle([x, y, x + w + pad * 2, y + 16], fill=bg)
    t(d, (x + pad, y + 8), s, f, fg, "lm")
    return x + w + pad * 2


def statusbar(d, left, pct, bg=W, fg=K):
    if bg != W:
        d.rectangle([0, 0, 199, 19], fill=bg)
    t(d, (6, 10), left, F12, fg, "lm")
    t(d, (170, 10), f"{pct}%", F10, fg, "rm")
    battery(d, 174, 5, pct, fg)


def check(d, cx, cy, s, fill=K, width=6):
    d.line([(cx - s, cy), (cx - s // 3, cy + s * 2 // 3), (cx + s, cy - s * 2 // 3)], fill=fill, width=width)


# ---------- 화면들 ----------
def idle():
    img, d = new()
    statusbar(d, "12/04 (금)", 78)
    t(d, (100, 62), "09:10", F48, K, "mm")
    d.line([(10, 92), (190, 92)], fill=K, width=1)
    for i, (key, label) in enumerate((("BOOT", "개인 메모"), ("PWR", "회의 녹음"))):
        y = 102 + i * 32
        d.rectangle([10, y, 190, y + 26], outline=K, width=1)
        d.ellipse([18, y + 7, 30, y + 19], fill=R)
        t(d, (40, y + 14), label, F16, K, "lm")
        chip(d, 188 - 8 - d.textlength(key, font=F12) - 8, y + 5, key)
    d.rectangle([0, 172, 199, 199], fill=Y)
    t(d, (10, 186), "전송 대기 2건", F14, K, "lm")
    t(d, (190, 186), "마지막 08:52", F12, K, "rm")
    return img


def rec(kind):
    personal = kind == "personal"
    img, d = new()
    d.rectangle([0, 0, 199, 62], fill=R)
    d.ellipse([12, 20, 34, 42], fill=W)
    t(d, (44, 31), "녹음 중", F24, W, "lm")
    t(d, (188, 31), "개인" if personal else "회의", F20, W, "rm")
    t(d, (10, 80), "시작", F12, K, "lm")
    t(d, (10, 106), "09:10", F48, K, "lm")
    t(d, (190, 94), "마커", F12, K, "rm")
    t(d, (190, 118), "2", F24, K, "rm")
    d.line([(10, 138), (190, 138)], fill=K)
    stop, mark = ("BOOT", "PWR") if personal else ("PWR", "BOOT")
    stop_txt = "눌러서 정지" if personal else "길게 눌러서 정지"
    x = chip(d, 10, 148, stop, f=F14)
    t(d, (x + 8, 156), stop_txt, F14, K, "lm")
    x = chip(d, 10, 172, mark, bg=W, fg=K, f=F14)
    d.rectangle([10, 172, x, 188], outline=K)
    t(d, (x + 8, 180), "눌러서 중요 표시", F14, K, "lm")
    return img


def uploading():
    img, d = new()
    d.rectangle([0, 0, 199, 62], fill=Y)
    t(d, (12, 31), "전송 중", F24, K, "lm")
    t(d, (188, 31), "폰 핫스팟", F14, K, "rm")
    t(d, (10, 84), "회의 · 41:08", F20, K, "lm")
    t(d, (10, 108), "79MB · 12/04 09:10", F12, K, "lm")
    d.rectangle([10, 128, 190, 144], outline=K, width=2)
    d.rectangle([13, 131, 13 + round(174 * 0.62), 141], fill=K)
    t(d, (190, 158), "62%", F20, K, "rm")
    t(d, (10, 158), "끊겨도 이어서 올려요", F12, K, "lm")
    d.rectangle([0, 176, 199, 199], fill=K)
    t(d, (100, 188), "끝나면 자동으로 꺼져요", F12, W, "mm")
    return img


def uploaded():
    img, d = new()
    statusbar(d, "12/04 (금)", 77)
    d.ellipse([60, 32, 140, 112], outline=K, width=4)
    check(d, 100, 72, 22, K, 7)
    t(d, (100, 132), "전송 완료", F24, K, "mm")
    t(d, (100, 160), "개인 메모 2건", F14, K, "mm")
    t(d, (100, 180), "09:24 서버 확인", F12, K, "mm")
    return img


def pending():
    img, d = new()
    statusbar(d, "12/04 (금)", 77)
    d.polygon([(100, 28), (150, 106), (50, 106)], fill=Y, outline=K)
    t(d, (100, 84), "!", F48, K, "mm")
    t(d, (100, 130), "전송 대기 2건", F20, K, "mm")
    t(d, (100, 154), "Wi-Fi를 찾지 못했어요", F14, K, "mm")
    d.rectangle([0, 172, 199, 199], fill=K)
    t(d, (100, 186), "핫스팟을 켜고 BOOT 길게", F14, W, "mm")
    return img


def listing():
    img, d = new()
    d.rectangle([0, 0, 199, 22], fill=K)
    t(d, (8, 12), "녹음 목록", F14, W, "lm")
    t(d, (192, 12), "4/37", F12, W, "rm")
    rows = [
        ("●", "09:10", "41:08", "전송중", Y, K),
        ("●", "08:52", "03:21", "대기", Y, K),
        ("■", "어제 17:30", "52:14", "완료", W, K),
        ("●", "어제 12:03", "00:48", "완료", W, K),
    ]
    for i, (ic, tm, du, st, bg, fg) in enumerate(rows):
        y = 28 + i * 34
        sel = i == 1
        if sel:
            d.rectangle([4, y, 195, y + 30], fill=K)
        c = W if sel else K
        d.rectangle([4, y, 195, y + 30], outline=K)
        if ic == "●":
            d.ellipse([12, y + 9, 24, y + 21], fill=c if sel else R)
        else:
            d.rectangle([12, y + 9, 24, y + 21], fill=c)
        t(d, (32, y + 10), tm, F14, c, "lm")
        t(d, (32, y + 24), du, F10, c, "lm")
        x = 196 - 56
        d.rectangle([x, y + 6, x + 48, y + 24], fill=bg if not sel else bg, outline=None)
        t(d, (x + 24, y + 15), st, F12, K if bg != W or not sel else K, "mm")
    d.line([(0, 176), (199, 176)], fill=K)
    t(d, (100, 188), "BOOT 다음 · 길게 지금 전송", F12, K, "mm")
    return img


def no_sd():
    img, d = new()
    d.rectangle([0, 0, 199, 70], fill=R)
    t(d, (100, 35), "SD카드 없음", F24, W, "mm")
    d.rectangle([76, 92, 124, 148], outline=K, width=3)
    d.polygon([(76, 92), (92, 92), (76, 108)], fill=W)
    d.line([(76, 108), (92, 92)], fill=K, width=3)
    t(d, (100, 120), "SD", F20, K, "mm")
    t(d, (100, 168), "녹음할 수 없어요", F16, K, "mm")
    t(d, (100, 188), "SD카드를 넣어 주세요", F12, K, "mm")
    return img


def low_battery():
    img, d = new()
    d.rectangle([0, 0, 199, 70], fill=R)
    t(d, (100, 35), "배터리 부족", F24, W, "mm")
    d.rectangle([60, 92, 136, 138], outline=K, width=4)
    d.rectangle([138, 106, 146, 124], fill=K)
    d.rectangle([66, 98, 80, 132], fill=R)
    t(d, (100, 160), "5%", F20, K, "mm")
    t(d, (100, 184), "충전하면 자동으로 전송해요", F12, K, "mm")
    return img


SCREENS = [
    ("01_idle", "① 대기", idle),
    ("02_rec_personal", "② 개인 녹음 중", lambda: rec("personal")),
    ("03_rec_meeting", "③ 회의 녹음 중", lambda: rec("meeting")),
    ("04_uploading", "④ 전송 중", uploading),
    ("05_uploaded", "⑤ 전송 완료", uploaded),
    ("06_pending", "⑥ 전송 대기(Wi-Fi 없음)", pending),
    ("07_list", "⑦ 녹음 목록", listing),
    ("08_no_sd", "⑧ SD카드 없음", no_sd),
    ("09_low_battery", "⑨ 배터리 부족", low_battery),
]


def check_palette(img):
    cols = {c for _, c in img.getcolors(40000)}
    bad = cols - {K, W, Y, R}
    assert not bad, f"4색 밖의 색: {bad}"


def preview(img, scale=3):
    px = img.load()
    out = Image.new("RGB", (200, 200))
    po = out.load()
    for y in range(200):
        for x in range(200):
            po[x, y] = PAPER[px[x, y]]
    return out.resize((200 * scale, 200 * scale), Image.NEAREST)


def main():
    scale = 3
    tiles = []
    for name, cap, fn in SCREENS:
        img = fn()
        check_palette(img)
        img.save(os.path.join(OUT, name + "_raw200.png"))
        tiles.append((cap, preview(img, scale)))
    pad, cap_h, bez = 28, 40, 12
    tw = 200 * scale + bez * 2
    cols = 3
    rows = (len(tiles) + cols - 1) // cols
    sheet = Image.new("RGB", (cols * (tw + pad) + pad, rows * (tw + cap_h + pad) + pad), (244, 244, 242))
    d = ImageDraw.Draw(sheet)
    for i, (cap, im) in enumerate(tiles):
        cx, cy = pad + (i % cols) * (tw + pad), pad + (i // cols) * (tw + cap_h + pad)
        d.rounded_rectangle([cx, cy, cx + tw, cy + tw], radius=22, fill=(52, 52, 56))
        sheet.paste(im, (cx + bez, cy + bez))
        d.text((cx + tw // 2, cy + tw + 20), cap, font=font(22), fill=(40, 40, 40), anchor="mm")
    sheet.save(os.path.join(OUT, "screens_sheet.png"))
    print("saved", os.path.abspath(OUT))


if __name__ == "__main__":
    main()
