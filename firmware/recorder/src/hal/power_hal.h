// 배터리, 딥슬립, 완전 꺼짐, 깨움 원인.
#pragma once
#include <stdint.h>

enum class WakeCause { PowerOn, Boot, Pwr, Timer };

namespace power_hal {
void early_init();                     // setup 맨 앞: 전원 유지 핀, hold 해제, 핀 기본값
WakeCause wake_cause();
uint32_t battery_mv();                 // 평균. overrideMv가 0이 아니면 그 값(시험용)
void set_battery_override(uint32_t mv);
bool usb_present();                    // 근사: USB 시리얼이 열려 있음
void set_cpu_mhz(int mhz);             // 80: 대기, 160: 녹음과 Wi-Fi(업로드·설정 모드)
void deep_sleep(uint32_t wakeAfterS);  // 돌아오지 않는다
void restart();                        // 소프트 재시작. 배터리 전원 유지 핀을 잡은 채로 다시 시작한다(전원이 끊기지 않게)
void full_off();                       // 배터리만이면 꺼진다. USB가 있으면 24시간 딥슬립으로 대체
}  // namespace power_hal
