// 16비트 모노 PCM WAV 헤더 작성과, 전원이 끊긴 파일의 길이 복구.
#pragma once
#include <cstdint>

void wav_header(uint8_t out[44], uint32_t sampleRate, uint32_t dataBytes);

struct WavInfo {
  bool ok;
  uint32_t sampleRate;
  uint32_t dataBytes;  // 복구된 데이터 길이(짝수 바이트)
};

// 헤더가 0이거나 파일보다 큰 길이를 주장하면 파일 크기(44바이트 헤더 제외)를 쓴다.
WavInfo wav_recover(const uint8_t hdr[44], uint64_t fileBytes);
