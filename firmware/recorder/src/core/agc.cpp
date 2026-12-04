// 자동 음량 조절. 설계와 상수의 의미는 agc.h 참고.
#include "agc.h"

#include <algorithm>
#include <cmath>

namespace {
constexpr float kSampleRate = 16000.0f;
constexpr float kGateRms = 58.0f;        // -55 dBFS
constexpr float kTargetRms = 3277.0f;    // -20 dBFS
constexpr float kMaxGain = 10.0f;        // +20 dB
constexpr float kRiseDbPerSec = 5.0f;    // +0.5 dB / 100 ms
constexpr float kPeakCeiling = 29205.0f; // -1 dBFS
}  // namespace

void Agc::apply(int16_t* s, size_t n) {
  if (n == 0) return;

  double sumSq = 0;
  int32_t peak = 0;
  for (size_t i = 0; i < n; i++) {
    const int32_t v = s[i];
    sumSq += (double)v * v;
    peak = std::max(peak, v < 0 ? -v : v);
  }
  const float rms = (float)std::sqrt(sumSq / (double)n);

  const float prev = gain_;
  float next = prev;
  if (rms >= kGateRms) {
    const float desired = std::min(std::max(kTargetRms / rms, 1.0f), kMaxGain);
    if (desired <= prev) {
      next = desired;  // 빠른 attack
    } else {
      const float riseDb = kRiseDbPerSec * (float)n / kSampleRate;
      next = std::min(desired, prev * std::pow(10.0f, riseDb / 20.0f));  // 느린 release
    }
  }

  // 피크 리미터: 블록 안 최대 게인(램프 양 끝 중 큰 값)이 상한을 넘지 않게 한다.
  float start = prev;
  if (peak > 0) {
    const float limit = std::max(kPeakCeiling / (float)peak, 1.0f);
    next = std::min(next, limit);
    start = std::min(start, limit);
  }

  const float step = (next - start) / (float)n;
  for (size_t i = 0; i < n; i++) {
    const float g = start + step * (float)(i + 1);  // 마지막 샘플이 정확히 next
    const float v = (float)s[i] * g;
    const int32_t r = (int32_t)(v >= 0 ? v + 0.5f : v - 0.5f);
    s[i] = (int16_t)std::min<int32_t>(std::max<int32_t>(r, -32768), 32767);
  }

  gain_ = next;
  gainSum_ += next;
  count_++;
}

float Agc::meanGain() const { return count_ ? (float)(gainSum_ / count_) : 1.0f; }

void Agc::reset() {
  gain_ = 1.0f;
  gainSum_ = 0;
  count_ = 0;
}
