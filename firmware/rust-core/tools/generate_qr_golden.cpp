// Synthetic payload fixtures only; build with qr.cpp.
#include <cstdio>
#include <cstring>
#include <string>
#include "qr.h"
int main(int argc, char **argv) {
  std::string payload = "hello";
  if (argc == 2 && std::strcmp(argv[1], "medium") == 0) payload = std::string(60, 'a');
  else if (argc == 2 && std::strcmp(argv[1], "long") == 0) payload = std::string(120, 'a');
  QrCode code;
  if (!qr_encode(payload, code)) return 2;
  if (std::putchar(code.size) == EOF) return 1;
  return std::fwrite(code.modules.data(), 1, code.modules.size(), stdout) == code.modules.size() ? 0 : 1;
}
