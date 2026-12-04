#include "check.h"
#include "framebuffer.h"

static int count_color(const Frame4& f, Color c) {
  int n = 0;
  for (int y = 0; y < 200; y++)
    for (int x = 0; x < 200; x++)
      if (f.get(x, y) == c) n++;
  return n;
}

static void test_clear_white_all_bytes_0x55() {
  Frame4 f;
  f.clear(White);
  int bad = 0;
  for (int i = 0; i < 10000; i++) bad += f.data()[i] != 0x55;
  CHECK_EQ(bad, 0);
}
static void test_pack_unpack_2bpp() {
  Frame4 f;
  f.clear(Black);
  f.setPixel(0, 0, White);
  CHECK_EQ(f.data()[0], 0x40);  // 01 00 00 00 (왼쪽 픽셀이 상위 비트)
  f.setPixel(3, 0, Red);
  CHECK_EQ(f.data()[0], 0x43);
  f.setPixel(0, 1, Yellow);
  CHECK_EQ(f.data()[50], 0x80);  // 행당 50바이트
  f.setPixel(0, 7, Black);
  f.setPixel(1, 7, White);
  f.setPixel(2, 7, Yellow);
  f.setPixel(3, 7, Red);
  CHECK_EQ(f.data()[7 * 50], 0x1B);
  CHECK(f.get(2, 7) == Yellow);
  CHECK(f.get(3, 0) == Red);
}
static void test_setpixel_out_of_range_ignored() {
  Frame4 f;
  f.clear(White);
  f.setPixel(-1, 0, Red);
  f.setPixel(200, 0, Red);
  f.setPixel(0, 200, Red);
  f.setPixel(0, -5, Red);
  CHECK_EQ(count_color(f, Red), 0);
  CHECK(f.get(-1, 0) == White);  // 범위 밖 읽기는 흰색
}
static void test_fillrect_clips_to_screen() {
  Frame4 f;
  f.clear(White);
  f.fillRect(-10, -10, 30, 30, Red);
  CHECK(f.get(0, 0) == Red);
  CHECK(f.get(19, 19) == Red);
  CHECK(f.get(20, 20) == White);
  f.fillRect(190, 190, 50, 50, Yellow);
  CHECK(f.get(199, 199) == Yellow);
  f.fillRect(50, 50, 0, 10, Black);
  f.fillRect(50, 50, 10, -3, Black);
  CHECK(f.get(50, 50) == White);
}
static void test_line_circle_rect() {
  Frame4 f;
  f.clear(White);
  f.drawLine(10, 10, 50, 10, Black);
  CHECK(f.get(30, 10) == Black);
  CHECK(f.get(30, 12) == White);
  f.fillCircle(100, 100, 10, Red);
  CHECK(f.get(100, 100) == Red);
  CHECK(f.get(100, 111) == White);
  f.drawRect(20, 20, 30, 20, Black);
  CHECK(f.get(20, 20) == Black);
  CHECK(f.get(35, 30) == White);
  CHECK(f.get(49, 39) == Black);
}
static void test_text_width_monotonic() {
  Frame4 f;
  CHECK(f.textWidth("가", 16) > 0);
  CHECK(f.textWidth("가나", 16) > f.textWidth("가", 16));
  CHECK(f.textWidth("가", 24) > f.textWidth("가", 12));
  CHECK_EQ(f.missingGlyphs(), 0u);
}
static void test_draw_text_marks_pixels() {
  Frame4 f;
  f.clear(White);
  f.drawText(10, 50, "A", 20, Black);
  CHECK(count_color(f, Black) > 10);
  CHECK_EQ(f.missingGlyphs(), 0u);
  f.drawText(10, 100, "\xE2\x98\x83", 20, Black);  // U+2603, 글꼴에 없음
  CHECK_EQ(f.missingGlyphs(), 1u);
}
static void test_text_align_center_and_right() {
  Frame4 f;
  f.clear(White);
  f.drawText(100, 100, "가나다", 24, Black, Align::Center);
  int minx = 200, maxx = -1;
  for (int y = 0; y < 200; y++)
    for (int x = 0; x < 200; x++)
      if (f.get(x, y) == Black) { if (x < minx) minx = x; if (x > maxx) maxx = x; }
  CHECK(minx < 100 && maxx > 100);
  Frame4 g;
  g.clear(White);
  g.drawText(190, 100, "가나다", 24, Black, Align::Right);
  int mx = -1;
  for (int y = 0; y < 200; y++)
    for (int x = 0; x < 200; x++)
      if (g.get(x, y) == Black && x > mx) mx = x;
  CHECK(mx <= 190);
  CHECK(mx > 170);
}

int main() {
  test_clear_white_all_bytes_0x55();
  test_pack_unpack_2bpp();
  test_setpixel_out_of_range_ignored();
  test_fillrect_clips_to_screen();
  test_line_circle_rect();
  test_text_width_monotonic();
  test_draw_text_marks_pixels();
  test_text_align_center_and_right();
  return g_failures ? 1 : 0;
}
