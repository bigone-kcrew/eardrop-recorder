// 앱 상태기계: 버튼 → 동작(녹음·정지·마커·목록·재생·전송·전원), 화면 갱신, 전원 정책.
#pragma once
#include <stdint.h>

namespace app {
void begin();
void tick();

// 진단 명령용(hal/diag.cpp)
void diag_cfg();
void diag_rec(int sec, int hz);
void diag_stop();
void diag_screen(const char* name);
void diag_lastactivity(int daysAgo);
void diag_timerwake();
void diag_resend();
}  // namespace app
