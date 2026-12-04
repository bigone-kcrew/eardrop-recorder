// 4색 e-paper(200x200) 프레임버퍼. 픽셀당 2비트, 행당 50바이트, 왼쪽 픽셀이 상위 비트. 드라이버가 그대로 보낼 수 있는 형식.
#pragma once
#include <cstdint>

enum Color : uint8_t { Black = 0, White = 1, Yellow = 2, Red = 3 };
enum class Align { Left, Center, Right };

class Frame4 {
 public:
  static const int W = 200, H = 200, kBytes = 10000;
  Frame4();
  void clear(Color c);
  void setPixel(int x, int y, Color c);  // 범위 밖은 무시
  Color get(int x, int y) const;         // 범위 밖은 White
  void fillRect(int x, int y, int w, int h, Color c);
  void drawRect(int x, int y, int w, int h, Color c, int thick = 1);
  void drawLine(int x0, int y0, int x1, int y1, Color c, int thick = 1);
  void fillCircle(int cx, int cy, int r, Color c);
  void drawCircle(int cx, int cy, int r, Color c, int thick = 1);
  void fillTriangle(int x0, int y0, int x1, int y1, int x2, int y2, Color c);
  // yMid = 글줄의 세로 가운데. px는 12|14|16|20|24|48.
  void drawText(int x, int yMid, const char* utf8, int px, Color fg, Align a = Align::Left);
  int textWidth(const char* utf8, int px) const;
  uint32_t missingGlyphs() const { return missing_; }  // 글꼴에 없는 글자를 그린 횟수
  const uint8_t* data() const { return buf_; }

 private:
  uint8_t buf_[kBytes];
  uint32_t missing_ = 0;
};
