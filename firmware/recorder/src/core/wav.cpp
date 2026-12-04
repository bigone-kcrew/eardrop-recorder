#include "wav.h"

#include <cstring>

static void p32(uint8_t* h, int at, uint32_t v) {
  h[at] = v;
  h[at + 1] = v >> 8;
  h[at + 2] = v >> 16;
  h[at + 3] = v >> 24;
}
static void p16(uint8_t* h, int at, uint16_t v) {
  h[at] = v;
  h[at + 1] = v >> 8;
}
static uint32_t g32(const uint8_t* h, int at) {
  return h[at] | (h[at + 1] << 8) | (h[at + 2] << 16) | ((uint32_t)h[at + 3] << 24);
}

void wav_header(uint8_t out[44], uint32_t sampleRate, uint32_t dataBytes) {
  std::memcpy(out, "RIFF", 4);
  p32(out, 4, 36 + dataBytes);
  std::memcpy(out + 8, "WAVEfmt ", 8);
  p32(out, 16, 16);
  p16(out, 20, 1);  // PCM
  p16(out, 22, 1);  // 모노
  p32(out, 24, sampleRate);
  p32(out, 28, sampleRate * 2);
  p16(out, 32, 2);
  p16(out, 34, 16);
  std::memcpy(out + 36, "data", 4);
  p32(out, 40, dataBytes);
}

WavInfo wav_recover(const uint8_t hdr[44], uint64_t fileBytes) {
  WavInfo info{false, 0, 0};
  if (fileBytes < 44) return info;
  if (std::memcmp(hdr, "RIFF", 4) != 0 || std::memcmp(hdr + 8, "WAVEfmt ", 8) != 0 || std::memcmp(hdr + 36, "data", 4) != 0) return info;
  const uint32_t claimed = g32(hdr, 40);
  const uint64_t avail = fileBytes - 44;
  uint64_t n = (claimed == 0 || claimed > avail) ? avail : claimed;
  n &= ~1ull;  // 16비트 샘플 단위
  info.ok = true;
  info.sampleRate = g32(hdr, 24);
  info.dataBytes = (uint32_t)n;
  return info;
}
