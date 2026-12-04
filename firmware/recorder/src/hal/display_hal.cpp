#include "display_hal.h"

#include <Arduino.h>
#include <freertos/FreeRTOS.h>
#include <freertos/task.h>
#include <string.h>

#include "../vendor/DEV_Config.h"
#include "../vendor/EPD_1in54g.h"
#include "hw.h"

void GPIO_Config(void);  // vendor/DEV_Config.cpp. DEV_Module_Init()은 매번 Serial.begin()을 불러서 쓰지 않는다

namespace display_hal {
static uint8_t g_pending[Frame4::kBytes], g_work[Frame4::kBytes];
static volatile bool g_hasPending = false, g_busy = false, g_fast = false;
static portMUX_TYPE g_mux = portMUX_INITIALIZER_UNLOCKED;

static void refresh(bool fast) {
  digitalWrite(hw::kEpdPwr, LOW);  // 화면 전원 켬
  delay(50);
  GPIO_Config();
  if (fast) EPD_1IN54G_Init_Fast();
  else EPD_1IN54G_Init();
  EPD_1IN54G_Display(g_work);
  EPD_1IN54G_Sleep();
  delay(2000);  // 드라이버 예제: 전원을 끄기 전 최소 2초
  digitalWrite(hw::kEpdPwr, HIGH);
}

static void displayTask(void*) {
  for (;;) {
    bool go = false, fast = false;
    portENTER_CRITICAL(&g_mux);
    if (g_hasPending) {
      memcpy(g_work, g_pending, sizeof(g_work));
      g_hasPending = false;
      g_busy = true;
      fast = g_fast;
      go = true;
    }
    portEXIT_CRITICAL(&g_mux);
    if (!go) {
      vTaskDelay(pdMS_TO_TICKS(50));
      continue;
    }
    refresh(fast);
    g_busy = false;
  }
}

void begin() {
  pinMode(hw::kEpdPwr, OUTPUT);
  digitalWrite(hw::kEpdPwr, HIGH);
  xTaskCreatePinnedToCore(displayTask, "display", 4096, nullptr, 1, nullptr, 0);
}

void show(const Frame4& f, bool fast) {
  portENTER_CRITICAL(&g_mux);
  memcpy(g_pending, f.data(), sizeof(g_pending));
  g_fast = fast;
  g_hasPending = true;
  portEXIT_CRITICAL(&g_mux);
}

bool busy() { return g_busy || g_hasPending; }
}  // namespace display_hal
