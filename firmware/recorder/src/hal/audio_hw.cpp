#include "audio_hw.h"

#include <Arduino.h>
#include <Wire.h>

#include "hw.h"

namespace audio_hw {
static I2SClass g_i2s;
static es8311_handle_t g_es = nullptr;
static bool g_open = false;
static bool g_wire = false;

bool open(uint32_t rate, int micGainDb, bool speaker) {
  if (g_open) close();
  pinMode(hw::kAudioPwr, OUTPUT);
  digitalWrite(hw::kAudioPwr, LOW);  // 오디오 전원 켬
  pinMode(hw::kSpkAmp, OUTPUT);
  digitalWrite(hw::kSpkAmp, speaker ? HIGH : LOW);
  delay(20);
  if (!g_wire) {
    Wire.begin(hw::kSda, hw::kScl);
    g_wire = true;
  }
  g_es = es8311_create(I2C_NUM_0, ES8311_ADDRRES_0);
  if (!g_es) return false;
  es8311_clock_config_t clk = {false, false, true, (int)(rate * 256), (int)rate};
  if (es8311_init(g_es, &clk, ES8311_RESOLUTION_16, ES8311_RESOLUTION_16) != ESP_OK) return false;
  es8311_microphone_config(g_es, false);
  int idx = micGainDb / 6;
  if (idx < 0) idx = 0;
  if (idx > 7) idx = 7;
  es8311_microphone_gain_set(g_es, (es8311_mic_gain_t)idx);
  g_i2s.setPins(hw::kI2sBclk, hw::kI2sWs, hw::kI2sDout, hw::kI2sDin, hw::kI2sMclk);
  if (!g_i2s.begin(I2S_MODE_STD, rate, I2S_DATA_BIT_WIDTH_16BIT, I2S_SLOT_MODE_MONO, I2S_STD_SLOT_LEFT)) return false;
  g_open = true;
  return true;
}

void close() {
  g_i2s.end();
  if (g_es) {
    es8311_delete(g_es);
    g_es = nullptr;
  }
  digitalWrite(hw::kSpkAmp, LOW);
  digitalWrite(hw::kAudioPwr, HIGH);  // 오디오 전원 끔
  g_open = false;
}

bool isOpen() { return g_open; }
I2SClass& i2s() { return g_i2s; }
es8311_handle_t codec() { return g_es; }
}  // namespace audio_hw
