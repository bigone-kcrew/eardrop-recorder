#include "recorder_hal.h"

#include <Arduino.h>
#include <SD_MMC.h>
#include <freertos/FreeRTOS.h>
#include <esp_heap_caps.h>
#include <freertos/ringbuf.h>
#include <freertos/task.h>
#include <string.h>

#include "../core/agc.h"
#include "../core/policy.h"
#include "../core/wav.h"
#include "audio_hw.h"
#include "storage_hal.h"

namespace recorder_hal {
static const size_t kRingSize = 1024 * 1024;
static const size_t kReadChunk = 1024;
static const size_t kWriteChunk = 16 * 1024;

static RingbufHandle_t g_ring = nullptr;
static File g_file;
static Agc g_agc;
static bool g_agcOn = true;
static uint32_t g_rate = 16000;
static uint64_t g_freeAtStart = 0;
static uint32_t g_startedMs = 0, g_lastDuration = 0;
static std::vector<uint32_t> g_markers;
static volatile bool g_running = false, g_readerDone = true, g_writerDone = true, g_sdError = false, g_sdFull = false;
static volatile uint32_t g_bytes = 0, g_dropped = 0;

static void readerTask(void*) {
  static int16_t buf[kReadChunk / 2];
  while (g_running) {
    const size_t got = audio_hw::i2s().readBytes((char*)buf, kReadChunk);
    if (got == 0) continue;
    if (g_agcOn) g_agc.apply(buf, got / 2);
    if (xRingbufferSend(g_ring, buf, got, 0) != pdTRUE) g_dropped += got;  // 링이 가득 참: 버리고 센다
  }
  g_readerDone = true;
  vTaskDelete(nullptr);
}

static void updateHeader() {
  uint8_t hdr[44];
  g_file.flush();
  const size_t pos = g_file.position();
  wav_header(hdr, g_rate, g_bytes);
  g_file.seek(0);
  g_file.write(hdr, 44);
  g_file.flush();
  g_file.seek(pos);
}

static void writerTask(void*) {
  static uint8_t out[kWriteChunk];
  size_t filled = 0;
  uint32_t lastHdr = millis();
  for (;;) {
    size_t len = 0;
    const bool readerDone = g_readerDone;  // 받기 전에 읽는다: 받는 사이에 읽기 작업이 마지막 블록을 보내면 끝난 줄 알고 버리는 것을 막는다
    uint8_t* item = (uint8_t*)xRingbufferReceiveUpTo(g_ring, &len, pdMS_TO_TICKS(100), kWriteChunk - filled);
    if (item) {
      memcpy(out + filled, item, len);
      filled += len;
      vRingbufferReturnItem(g_ring, item);
    }
    const bool drained = readerDone && !item;
    if (filled == kWriteChunk || (drained && filled > 0)) {
      if (!g_sdError) {
        if (g_file.write(out, filled) != filled) {
          g_sdError = true;
          g_running = false;
        } else {
          g_bytes += filled;
        }
      }
      filled = 0;
    }
    if (!g_sdError && millis() - lastHdr >= 10000) {
      updateHeader();
      lastHdr = millis();
    }
    if (!g_sdError && sd_must_stop_recording(g_freeAtStart > g_bytes ? g_freeAtStart - g_bytes : 0)) {
      g_sdFull = true;
      g_running = false;
    }
    if (drained && filled == 0) break;
  }
  g_writerDone = true;
  vTaskDelete(nullptr);
}

bool start(const std::string& wavPath, uint32_t sampleRate, int micGainDb, bool agcOn, uint64_t freeBytes) {
  if (g_running) return false;
  if (!storage_hal::mkdirs_for(wavPath)) return false;
  g_rate = sampleRate;
  g_agcOn = agcOn;
  g_agc.reset();
  g_markers.clear();
  g_bytes = 0;
  g_dropped = 0;
  g_sdError = false;
  g_sdFull = false;
  g_freeAtStart = freeBytes;
  if (!audio_hw::open(sampleRate, micGainDb, false)) {
    audio_hw::close();
    return false;
  }
  g_file = SD_MMC.open(wavPath.c_str(), FILE_WRITE);
  if (!g_file) {
    audio_hw::close();
    return false;
  }
  uint8_t hdr[44];
  wav_header(hdr, sampleRate, 0);
  g_file.write(hdr, 44);
  g_ring = xRingbufferCreateWithCaps(kRingSize, RINGBUF_TYPE_BYTEBUF, MALLOC_CAP_SPIRAM);
  if (!g_ring) {
    g_file.close();
    audio_hw::close();
    return false;
  }
  g_running = true;
  g_readerDone = false;
  g_writerDone = false;
  g_startedMs = millis();
  if (xTaskCreatePinnedToCore(writerTask, "rec_wr", 6144, nullptr, 3, nullptr, 0) != pdPASS) {
    g_running = false;
    g_readerDone = g_writerDone = true;
    g_file.close();
    audio_hw::close();
    vRingbufferDeleteWithCaps(g_ring);
    g_ring = nullptr;
    return false;
  }
  if (xTaskCreatePinnedToCore(readerTask, "rec_rd", 4096, nullptr, 5, nullptr, 1) != pdPASS) {
    g_running = false;
    g_readerDone = true;  // 쓰기 작업은 링이 비면 스스로 끝난다
    while (!g_writerDone) delay(5);
    g_file.close();
    audio_hw::close();
    vRingbufferDeleteWithCaps(g_ring);
    g_ring = nullptr;
    return false;
  }
  return true;
}

void addMarker() {
  if (g_running) g_markers.push_back(elapsedS());
}

uint32_t markerCount() { return (uint32_t)g_markers.size(); }

bool isRecording() { return g_running; }
bool stoppedByError() { return !g_running && g_ring != nullptr && (g_sdError || g_sdFull); }

uint32_t elapsedS() { return g_running ? (millis() - g_startedMs) / 1000 : g_lastDuration; }

RecResult stop() {
  RecResult r;
  if (!g_ring) return r;
  g_running = false;
  const uint32_t waitStart = millis();
  while ((!g_readerDone || !g_writerDone) && millis() - waitStart < 10000) delay(5);  // 작업이 끝나지 않으면 무한 대기하지 않는다
  g_lastDuration = g_rate ? g_bytes / (g_rate * 2) : 0;  // 실제 쓴 바이트 기준(버린 구간이 있어도 길이를 부풀리지 않는다)
  uint8_t hdr[44];
  wav_header(hdr, g_rate, g_bytes);
  g_file.seek(0);
  g_file.write(hdr, 44);
  g_file.flush();
  g_file.close();
  audio_hw::close();
  vRingbufferDeleteWithCaps(g_ring);
  g_ring = nullptr;
  r.ok = !g_sdError;
  r.bytes = g_bytes;
  r.droppedBytes = g_dropped;
  r.durationS = g_lastDuration;
  r.agcMeanGain = g_agc.meanGain();
  r.markersS = g_markers;
  r.sdError = g_sdError;
  r.sdFull = g_sdFull;
  return r;
}
}  // namespace recorder_hal
