#include "feedback.h"

#include <Arduino.h>
#include <driver/gpio.h>
#include <freertos/FreeRTOS.h>
#include <freertos/timers.h>
#include <math.h>

#include "audio_hw.h"
#include "hw.h"
#include "notification_tone.h"

namespace feedback {
static TimerHandle_t g_timer = nullptr;
static bool g_phase = false;

void led_green() {
  pinMode(hw::kLed, OUTPUT);
  digitalWrite(hw::kLed, LOW);
}
void led_off() {
  pinMode(hw::kLed, INPUT);
  gpio_set_pull_mode((gpio_num_t)hw::kLed, GPIO_FLOATING);
}

static void onTimer(TimerHandle_t) {
  g_phase = !g_phase;
  if (g_phase) led_green();
  else led_off();
}

void led_flash_green() {
  const bool running = g_timer && xTimerIsTimerActive(g_timer) != pdFALSE;
  if (running) xTimerStop(g_timer, 0);  // 번쩍이는 동안 점멸 타이머가 색을 바꾸지 못하게
  for (int i = 0; i < 3; i++) {  // 빠른 3번(총 약 0.5초): 1초 점멸과 구분된다
    led_green();
    delay(80);
    led_off();
    delay(80);
  }
  if (running) {
    if (g_phase) led_green();
    xTimerStart(g_timer, 0);
  }
}

void led_blink(bool on) {
  if (!g_timer) g_timer = xTimerCreate("led", pdMS_TO_TICKS(500), pdTRUE, nullptr, onTimer);
  if (on) {
    g_phase = true;  // 켠 채로 시작해 첫 반주기 동안 켜져 있다
    led_green();
    xTimerChangePeriod(g_timer, pdMS_TO_TICKS(500), 0);  // 경고 뒤에 새 녹음을 시작해도 보통 속도로
    xTimerStart(g_timer, 0);
  } else {
    xTimerStop(g_timer, 0);
    led_off();
  }
}

void led_blink_period(unsigned ms) {
  if (g_timer) xTimerChangePeriod(g_timer, pdMS_TO_TICKS(ms), 0);
}

static void play_tones(int count, int first, int second = 0, int alert = 0) {
  if (!audio_hw::open(16000, 0, true)) {
    audio_hw::close();
    return;
  }
  es8311_voice_mute(audio_hw::codec(), false);
  es8311_voice_volume_set(audio_hw::codec(), 30, nullptr);
  static int16_t samples[kNotificationToneSamples];
  for (int k = 0; k < count; ++k) {
    const int frequency = second ? (k == 0 ? first : (k == 1 ? second : alert)) : first;
    for (int i = 0; i < kNotificationToneSamples; ++i) samples[i] = notification_tone_sample(i, frequency);
    audio_hw::i2s().write((uint8_t*)samples, sizeof(samples));
    delay(200);  // DMA에 남은 소리가 끝난 뒤 다음 소리 또는 코덱 전환.
  }
  audio_hw::close();
}

void beep(int count) { play_tones(count, 320); }
void recording_start_sound() { play_tones(2, 360, 520); }
void recording_stop_sound(bool dropped) { play_tones(dropped ? 3 : 2, 520, 360, 320); }
void open_list_sound() { play_tones(1, 440); }
}  // namespace feedback
