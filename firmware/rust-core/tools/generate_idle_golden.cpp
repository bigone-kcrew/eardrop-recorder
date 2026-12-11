// Compile from repository root with -ffunction-sections -fdata-sections
// -Wl,--gc-sections plus framebuffer.cpp and screens.cpp. Synthetic data only.
#include <cstdio>
#include <cstring>
#include "screens.h"
int main(int argc, char **argv) {
  Frame4 frame;
  IdleInfo in{2, 78, "12/04", "(금)", "09:10", "마지막 08:52", "SD 14.7GB · 약 137시간"};
  if (argc == 2 && std::strcmp(argv[1], "single") == 0) {
    in.pendingCount = 0; in.sdWarn = true; in.dualServerButtons = false; in.wifi = WifiState::Failed;
  }
  draw_idle(frame, in);
  if (frame.missingGlyphs() != 0) return 2;
  return std::fwrite(frame.data(), 1, 10000, stdout) == 10000 ? 0 : 1;
}
