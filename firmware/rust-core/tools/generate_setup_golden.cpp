// Synthetic credentials only. Compile with screens.cpp, framebuffer.cpp, qr.cpp and gc-sections.
#include <cstdio>
#include <cstring>
#include "screens.h"
#include "qr.h"
int main(int argc, char **argv) {
  constexpr const char* ssid="EARDROP-TEST";
  constexpr const char* password="example12";
  if (argc == 2 && std::strcmp(argv[1], "matrix") == 0) {
    QrCode code;
    if (!qr_encode(wifi_qr_payload(ssid, password), code)) return 3;
    if (std::putchar(code.size) == EOF) return 1;
    return std::fwrite(code.modules.data(),1,code.modules.size(),stdout)==code.modules.size() ? 0 : 1;
  }
  Frame4 frame; draw_setup(frame, ssid, password, "192.168.4.1");
  if (frame.missingGlyphs() != 0) return 2;
  return std::fwrite(frame.data(), 1, 10000, stdout) == 10000 ? 0 : 1;
}
