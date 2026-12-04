#include "feedback.h"

#include <Arduino.h>
#include <driver/gpio.h>
#include <freertos/FreeRTOS.h>
#include <freertos/timers.h>
#include <math.h>

#include "audio_hw.h"
#include "hw.h"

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

void beep(int count) {
  if (!audio_hw::open(16000, 0, true)) {
    audio_hw::close();
    return;
  }
  es8311_voice_mute(audio_hw::codec(), false);
  es8311_voice_volume_set(audio_hw::codec(), 60, nullptr);
  static int16_t sine[4800];  // 300ms @16kHz
  for (int i = 0; i < 4800; i++) sine[i] = (int16_t)(12000 * sin(2 * M_PI * 1000.0 * i / 16000.0));
  for (int k = 0; k < count; k++) {
    audio_hw::i2s().write((uint8_t*)sine, sizeof(sine));
    delay(150);
  }
  delay(120);  // DMA에 남은 소리가 끝까지 나오도록
  audio_hw::close();
}
}  // namespace feedback
