#include "playback_hal.h"

#include <Arduino.h>
#include <SD_MMC.h>
#include <freertos/FreeRTOS.h>
#include <freertos/task.h>

#include "../core/wav.h"
#include "audio_hw.h"

namespace playback_hal {
static volatile bool g_playing = false, g_stop = false;
static std::string g_path;
static int g_volume = 70;

static void playBody() {
  File f = SD_MMC.open(g_path.c_str(), FILE_READ);
  uint8_t hdr[44];
  if (f && f.read(hdr, 44) == 44) {
    const WavInfo info = wav_recover(hdr, f.size());
    if (info.ok && audio_hw::open(info.sampleRate, 0, true)) {
      es8311_voice_mute(audio_hw::codec(), false);
      es8311_voice_volume_set(audio_hw::codec(), g_volume, nullptr);
      static uint8_t buf[2048];
      uint32_t left = info.dataBytes;
      while (!g_stop && left > 0) {
        const size_t n = f.read(buf, left < sizeof(buf) ? left : sizeof(buf));
        if (n == 0) break;
        audio_hw::i2s().write(buf, n);
        left -= n;
      }
      delay(200);
      audio_hw::close();
    }
  }
  if (f) f.close();
}

static void playTask(void*) {
  playBody();  // 소멸자가 있는 객체는 vTaskDelete 전에 끝나도록 함수 안에서 정리한다
  g_playing = false;
  vTaskDelete(nullptr);
}

bool play(const std::string& wavPath, int volume) {
  if (g_playing || audio_hw::isOpen()) return false;
  g_path = wavPath;
  g_volume = volume;
  g_stop = false;
  g_playing = true;
  if (xTaskCreatePinnedToCore(playTask, "play", 4096, nullptr, 2, nullptr, 1) != pdPASS) {
    g_playing = false;
    return false;
  }
  return true;
}

void stop() { g_stop = true; }
bool playing() { return g_playing; }
}  // namespace playback_hal
