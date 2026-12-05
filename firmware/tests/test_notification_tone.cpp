#include <cassert>
#include <cstdlib>
#include "../recorder/src/hal/notification_tone.h"

static void check_tone(int frequency, int min_crossings, int max_crossings) {
  assert(notification_tone_sample(0, frequency) == 0);
  assert(notification_tone_sample(kNotificationToneSamples - 1, frequency) == 0);
  int crossings = 0;
  int peak = 0;
  int previous = notification_tone_sample(0, frequency);
  for (int i = 1; i < kNotificationToneSamples; ++i) {
    const int sample = notification_tone_sample(i, frequency);
    if (sample > 0 && previous <= 0) ++crossings;
    if (std::abs(sample) > peak) peak = std::abs(sample);
    previous = sample;
  }
  assert(peak > 5000 && peak <= 6500);
  assert(crossings >= min_crossings && crossings <= max_crossings);
}

int main() {
  check_tone(320, 57, 59);
  check_tone(360, 64, 66);
  check_tone(440, 78, 80);
  check_tone(520, 93, 95);
}
