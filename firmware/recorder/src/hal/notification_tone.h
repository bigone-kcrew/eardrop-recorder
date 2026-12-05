#pragma once

#include <cmath>
#include <cstdint>

constexpr int kNotificationToneSamples = 2880;  // 180ms at 16kHz
inline int16_t notification_tone_sample(int i, int frequency) {
  constexpr float pi = 3.14159265358979323846f;
  const float envelope = std::sin(pi * i / (kNotificationToneSamples - 1));
  return static_cast<int16_t>(6500 * envelope * envelope * std::sin(2 * pi * frequency * i / 16000));
}
