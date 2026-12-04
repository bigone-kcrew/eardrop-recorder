// ES8311 코덱 + I2S 공용 열기/닫기 (녹음, 재생, 비프가 번갈아 쓴다. 동시 사용 금지).
#pragma once
#include <ESP_I2S.h>
#include <stdint.h>

#include "../vendor/es8311.h"

namespace audio_hw {
bool open(uint32_t rate, int micGainDb, bool speaker);  // 마이크 게인은 0..42dB(6dB 단위)
void close();
bool isOpen();
I2SClass& i2s();
es8311_handle_t codec();
}  // namespace audio_hw
