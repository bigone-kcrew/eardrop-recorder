// Synthetic fixture only; compile with screens.cpp, framebuffer.cpp and gc-sections.
#include <cstdio>
#include <cstring>
#include "screens.h"
int main(int argc, char **argv) {
  Frame4 frame;
  ListRow rows[6] = {{'p', "09:10", "41:08", 2, true}, {'p', "08:52", "03:21", 1},
                     {'m', "어제 17:30", "1h52m", 0}, {'p', "어제 12:03", "00:48", 3},
                     {'m', "12/02 09:00", "10:00", 0}, {'p', "12/01 08:00", "01:05", 0}};
  if (argc == 2 && std::strcmp(argv[1], "empty") == 0)
    draw_list(frame, nullptr, 0, 0, "", 0, 1, false);
  else draw_list(frame, rows, 6, 37, "09:35", 2, 7, true);
  if (frame.missingGlyphs() != 0) return 2;
  return std::fwrite(frame.data(), 1, 10000, stdout) == 10000 ? 0 : 1;
}
