#include <cstdint>
#include <cstring>
#include "check.h"
#include "wav.h"

static uint32_t rd32(const uint8_t* p) { return p[0] | (p[1] << 8) | (p[2] << 16) | ((uint32_t)p[3] << 24); }
static uint16_t rd16(const uint8_t* p) { return p[0] | (p[1] << 8); }

static void test_header_fields() {
  uint8_t h[44];
  wav_header(h, 16000, 3200);
  CHECK(std::memcmp(h, "RIFF", 4) == 0);
  CHECK_EQ(rd32(h + 4), 36u + 3200u);
  CHECK(std::memcmp(h + 8, "WAVEfmt ", 8) == 0);
  CHECK_EQ(rd32(h + 16), 16u);
  CHECK_EQ(rd16(h + 20), 1);       // PCM
  CHECK_EQ(rd16(h + 22), 1);       // 모노
  CHECK_EQ(rd32(h + 24), 16000u);
  CHECK_EQ(rd32(h + 28), 32000u);  // 바이트/초
  CHECK_EQ(rd16(h + 32), 2);       // 블록 크기
  CHECK_EQ(rd16(h + 34), 16);      // 비트
  CHECK(std::memcmp(h + 36, "data", 4) == 0);
  CHECK_EQ(rd32(h + 40), 3200u);
}

static void test_recover_when_length_zero() {
  uint8_t h[44];
  wav_header(h, 16000, 0);
  WavInfo i = wav_recover(h, 44 + 64000);
  CHECK(i.ok);
  CHECK_EQ(i.sampleRate, 16000u);
  CHECK_EQ(i.dataBytes, 64000u);
}

static void test_recover_header_claims_more_than_file() {
  uint8_t h[44];
  wav_header(h, 48000, 1000000);
  WavInfo i = wav_recover(h, 44 + 64000);
  CHECK(i.ok);
  CHECK_EQ(i.dataBytes, 64000u);  // 파일 크기가 우선
}

static void test_recover_drops_partial_sample() {
  uint8_t h[44];
  wav_header(h, 16000, 0);
  WavInfo i = wav_recover(h, 44 + 64001);
  CHECK_EQ(i.dataBytes, 64000u);
}

static void test_recover_keeps_correct_header() {
  uint8_t h[44];
  wav_header(h, 16000, 3200);
  CHECK_EQ(wav_recover(h, 44 + 3200).dataBytes, 3200u);
}

static void test_recover_rejects_bad_magic_and_short_file() {
  uint8_t h[44] = {0};
  CHECK(!wav_recover(h, 100).ok);
  wav_header(h, 16000, 0);
  CHECK(!wav_recover(h, 20).ok);  // 헤더보다 짧은 파일
}

int main() {
  test_header_fields();
  test_recover_when_length_zero();
  test_recover_header_claims_more_than_file();
  test_recover_drops_partial_sample();
  test_recover_keeps_correct_header();
  test_recover_rejects_bad_magic_and_short_file();
  return g_failures ? 1 : 0;
}
