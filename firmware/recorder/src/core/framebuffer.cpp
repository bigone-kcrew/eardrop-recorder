#include "framebuffer.h"

#include <algorithm>
#include <cstdlib>
#include <cstring>

#include "font_ko.h"

Frame4::Frame4() { clear(White); }

void Frame4::clear(Color c) {
  const uint8_t v = (uint8_t)((c << 6) | (c << 4) | (c << 2) | c);
  std::memset(buf_, v, kBytes);
  missing_ = 0;
}

void Frame4::setPixel(int x, int y, Color c) {
  if (x < 0 || y < 0 || x >= W || y >= H) return;
  uint8_t& b = buf_[y * 50 + x / 4];
  const int shift = 6 - (x % 4) * 2;
  b = (uint8_t)((b & ~(3 << shift)) | (c << shift));
}

Color Frame4::get(int x, int y) const {
  if (x < 0 || y < 0 || x >= W || y >= H) return White;
  return (Color)((buf_[y * 50 + x / 4] >> (6 - (x % 4) * 2)) & 3);
}

void Frame4::fillRect(int x, int y, int w, int h, Color c) {
  if (w <= 0 || h <= 0) return;
  for (int yy = std::max(y, 0); yy < std::min(y + h, (int)H); yy++)
    for (int xx = std::max(x, 0); xx < std::min(x + w, (int)W); xx++) setPixel(xx, yy, c);
}

void Frame4::drawRect(int x, int y, int w, int h, Color c, int thick) {
  fillRect(x, y, w, thick, c);
  fillRect(x, y + h - thick, w, thick, c);
  fillRect(x, y, thick, h, c);
  fillRect(x + w - thick, y, thick, h, c);
}

void Frame4::drawLine(int x0, int y0, int x1, int y1, Color c, int thick) {
  int dx = std::abs(x1 - x0), dy = -std::abs(y1 - y0);
  int sx = x0 < x1 ? 1 : -1, sy = y0 < y1 ? 1 : -1;
  int err = dx + dy;
  for (;;) {
    fillRect(x0 - thick / 2, y0 - thick / 2, thick, thick, c);
    if (x0 == x1 && y0 == y1) break;
    int e2 = 2 * err;
    if (e2 >= dy) { err += dy; x0 += sx; }
    if (e2 <= dx) { err += dx; y0 += sy; }
  }
}

void Frame4::fillCircle(int cx, int cy, int r, Color c) { drawCircle(cx, cy, r, c, r + 1); }

void Frame4::drawCircle(int cx, int cy, int r, Color c, int thick) {
  const int outer = r * r, inner = (r - thick) * (r - thick);
  for (int y = -r; y <= r; y++)
    for (int x = -r; x <= r; x++) {
      const int d2 = x * x + y * y;
      if (d2 <= outer && (thick > r || d2 > inner)) setPixel(cx + x, cy + y, c);
    }
}

void Frame4::fillTriangle(int x0, int y0, int x1, int y1, int x2, int y2, Color c) {
  const int minx = std::min({x0, x1, x2}), maxx = std::max({x0, x1, x2});
  const int miny = std::min({y0, y1, y2}), maxy = std::max({y0, y1, y2});
  auto edge = [](int ax, int ay, int bx, int by, int px, int py) { return (bx - ax) * (py - ay) - (by - ay) * (px - ax); };
  for (int y = miny; y <= maxy; y++)
    for (int x = minx; x <= maxx; x++) {
      const int a = edge(x0, y0, x1, y1, x, y), b = edge(x1, y1, x2, y2, x, y), d = edge(x2, y2, x0, y0, x, y);
      if ((a >= 0 && b >= 0 && d >= 0) || (a <= 0 && b <= 0 && d <= 0)) setPixel(x, y, c);
    }
}

// ---- 글자 ----
static const FontSize* find_font(int px) {
  const FontSize* best = &kFonts[0];
  for (int i = 0; i < kFontCount; i++) {
    if (kFonts[i].px == px) return &kFonts[i];
    if (kFonts[i].px <= px) best = &kFonts[i];
  }
  return best;
}

static const Glyph* find_glyph(const FontSize* f, uint32_t code) {
  int lo = 0, hi = f->count - 1;
  while (lo <= hi) {
    const int mid = (lo + hi) / 2;
    const uint32_t c = f->glyphs[mid].code;
    if (c == code) return &f->glyphs[mid];
    if (c < code) lo = mid + 1; else hi = mid - 1;
  }
  return nullptr;
}

static uint32_t next_code(const char*& p) {
  const uint8_t c = (uint8_t)*p++;
  if (c < 0x80) return c;
  int extra = c >= 0xF0 ? 3 : c >= 0xE0 ? 2 : 1;
  uint32_t v = c & (0x3F >> extra);
  while (extra-- > 0 && *p) v = (v << 6) | ((uint8_t)*p++ & 0x3F);
  return v;
}

int Frame4::textWidth(const char* s, int px) const {
  const FontSize* f = find_font(px);
  int w = 0;
  while (*s) {
    const Glyph* g = find_glyph(f, next_code(s));
    w += g ? g->adv : px / 2;
  }
  return w;
}

void Frame4::drawText(int x, int yMid, const char* s, int px, Color fg, Align a) {
  const FontSize* f = find_font(px);
  const int total = textWidth(s, px);
  if (a == Align::Center) x -= total / 2;
  else if (a == Align::Right) x -= total;
  const int top = yMid - f->lineH / 2;
  while (*s) {
    const Glyph* g = find_glyph(f, next_code(s));
    if (!g) { missing_++; x += px / 2; continue; }
    const int rowBytes = (g->w + 7) / 8;
    for (int yy = 0; yy < g->h; yy++)
      for (int xx = 0; xx < g->w; xx++)
        if (f->bits[g->off + yy * rowBytes + xx / 8] & (0x80 >> (xx % 8))) setPixel(x + g->xoff + xx, top + g->yoff + yy, fg);
    x += g->adv;
  }
}
