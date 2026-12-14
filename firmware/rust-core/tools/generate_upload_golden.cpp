// Synthetic fixture only; compile with screens.cpp, framebuffer.cpp and gc-sections.
#include <cstdio>
#include <cstring>
#include "screens.h"
#include "texts.h"
int main(int argc, char **argv) {
  Frame4 frame;
  UploadView in{62, "49MB / 79MB", "41KB/s", "약 12분 남음", "2 / 3", "회의 · 41:08", "09:35"};
  if (argc == 2 && std::strcmp(argv[1], "preparing") == 0) { in.pct = -1; in.timeText = ""; }
  draw_uploading(frame, texts::UploadingTitle, in);
  if (frame.missingGlyphs() != 0) return 2;
  return std::fwrite(frame.data(), 1, 10000, stdout) == 10000 ? 0 : 1;
}
