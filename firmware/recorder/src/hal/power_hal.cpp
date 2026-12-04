#include "power_hal.h"

#include <Arduino.h>
#include <driver/gpio.h>
#include <driver/rtc_io.h>
#include <esp_sleep.h>
#include <esp_system.h>

#include "feedback.h"
#include "hw.h"

namespace power_hal {
static uint32_t g_override = 0;
static WakeCause g_cause = WakeCause::PowerOn;

void early_init() {
  pinMode(hw::kVbatHold, OUTPUT);
  digitalWrite(hw::kVbatHold, HIGH);  // hold를 풀기 전에 값을 먼저 HIGH로(풀리는 순간 전원 유지가 끊기는 틈 방지)
  gpio_hold_dis((gpio_num_t)hw::kVbatHold);
  gpio_hold_dis((gpio_num_t)hw::kAudioPwr);
  gpio_hold_dis((gpio_num_t)hw::kEpdPwr);
  gpio_deep_sleep_hold_dis();
  pinMode(hw::kVbatHold, OUTPUT);
  digitalWrite(hw::kVbatHold, HIGH);  // 배터리로 켜진 상태 유지
  pinMode(hw::kBtnBoot, INPUT_PULLUP);
  pinMode(hw::kBtnPwr, INPUT_PULLUP);
  pinMode(hw::kAudioPwr, OUTPUT);
  digitalWrite(hw::kAudioPwr, HIGH);
  pinMode(hw::kEpdPwr, OUTPUT);
  digitalWrite(hw::kEpdPwr, HIGH);
  feedback::led_off();
  switch (esp_sleep_get_wakeup_cause()) {
    case ESP_SLEEP_WAKEUP_EXT1: {
      const uint64_t m = esp_sleep_get_ext1_wakeup_status();
      g_cause = (m & (1ULL << hw::kBtnBoot)) ? WakeCause::Boot : WakeCause::Pwr;
      break;
    }
    case ESP_SLEEP_WAKEUP_TIMER: g_cause = WakeCause::Timer; break;
    default: g_cause = WakeCause::PowerOn; break;
  }
}

WakeCause wake_cause() { return g_cause; }

uint32_t battery_mv() {
  if (g_override) return g_override;
  uint32_t s = 0;
  for (int i = 0; i < 16; i++) {
    s += analogReadMilliVolts(hw::kVbatAdc);
    delay(2);
  }
  return (s / 16) * 2;
}
void set_battery_override(uint32_t mv) { g_override = mv; }

bool usb_present() { return (bool)Serial; }

void set_cpu_mhz(int mhz) { setCpuFrequencyMhz(mhz); }

void deep_sleep(uint32_t wakeAfterS) {
  while (digitalRead(hw::kBtnBoot) == LOW || digitalRead(hw::kBtnPwr) == LOW) delay(10);  // 누르고 있으면 뗄 때까지
  digitalWrite(hw::kAudioPwr, HIGH);
  digitalWrite(hw::kEpdPwr, HIGH);
  feedback::led_off();
  digitalWrite(hw::kVbatHold, HIGH);
  gpio_hold_en((gpio_num_t)hw::kVbatHold);
  gpio_hold_en((gpio_num_t)hw::kAudioPwr);
  gpio_hold_en((gpio_num_t)hw::kEpdPwr);
  gpio_deep_sleep_hold_en();
  for (gpio_num_t pin : {(gpio_num_t)hw::kBtnBoot, (gpio_num_t)hw::kBtnPwr}) {
    rtc_gpio_pullup_en(pin);
    rtc_gpio_pulldown_dis(pin);
  }
  esp_sleep_enable_ext1_wakeup((1ULL << hw::kBtnBoot) | (1ULL << hw::kBtnPwr), ESP_EXT1_WAKEUP_ANY_LOW);
  if (wakeAfterS > 0) esp_sleep_enable_timer_wakeup((uint64_t)wakeAfterS * 1000000ULL);
  Serial.flush();
  esp_deep_sleep_start();
}

void full_off() {
  feedback::led_off();
  digitalWrite(hw::kVbatHold, LOW);  // 배터리만이면 여기서 꺼진다
  delay(2000);
  deep_sleep(24 * 3600);             // USB가 있어 아직 켜져 있으면 딥슬립으로 대체
}
}  // namespace power_hal

namespace power_hal {
void restart() {
  digitalWrite(hw::kVbatHold, HIGH);
  gpio_hold_en((gpio_num_t)hw::kVbatHold);  // 재시작 중에도 HIGH 유지(early_init이 부팅 후 풀어 준다). 기기에서 확인 필요
  delay(100);
  esp_restart();
}
}  // namespace power_hal
