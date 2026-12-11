// Synthetic fixture only. Compile with screens.cpp, framebuffer.cpp and gc-sections.
#include <cstdio>
#include <cstring>
#include "screens.h"
#include "texts.h"
int main(int argc, char **argv) {
  Frame4 frame;
  RecordingView in{Mode::Personal, "0:25", "시작 09:10 · 09:35 기준", 2, nullptr, nullptr};
  if (argc == 2 && std::strcmp(argv[1], "warning") == 0) {
    in.mode = Mode::Meeting; in.warnTitle = texts::BatteryWarnTitle; in.warnLine = texts::BatteryWarnLow;
  } else if (argc == 2 && std::strcmp(argv[1], "single") == 0) {
    in.dualServerButtons = false; in.infoText = "";
  }
  draw_recording(frame, in);
  if (frame.missingGlyphs() != 0) return 2;
  return std::fwrite(frame.data(), 1, 10000, stdout) == 10000 ? 0 : 1;
}
