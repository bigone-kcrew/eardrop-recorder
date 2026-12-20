// Synthetic fixture only; compile with screens.cpp, framebuffer.cpp and gc-sections.
#include <cstdio>
#include <cstring>
#include "screens.h"
#include "texts.h"
int main(int argc, char **argv) {
  if (argc != 2) return 3;
  Frame4 frame;
  if (!std::strcmp(argv[1], "uploaded")) draw_uploaded(frame, 3);
  else if (!std::strcmp(argv[1], "pending")) draw_pending(frame, 4, false);
  else if (!std::strcmp(argv[1], "error-sd")) draw_error(frame, texts::SdMissing, texts::SdFullBlock, ErrorIcon::Sd);
  else if (!std::strcmp(argv[1], "error-battery")) draw_error(frame, texts::BatteryLow, texts::BatteryLowLine, ErrorIcon::Battery);
  else if (!std::strcmp(argv[1], "error-warning")) draw_error(frame, texts::PinMismatch, texts::PinCheckLine, ErrorIcon::Warning);
  else return 4;
  if (frame.missingGlyphs() != 0) return 2;
  return std::fwrite(frame.data(), 1, 10000, stdout) == 10000 ? 0 : 1;
}
