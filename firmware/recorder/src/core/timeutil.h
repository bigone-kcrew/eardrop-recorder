// 시각 변환 (타임존 없이 Tm을 UTC처럼 센다). RTC 값 ↔ 초 단위 에포크.
#pragma once
#include <cstdint>
#include <string>

#include "meta.h"

int64_t tm_to_epoch(const Tm& t);
Tm epoch_to_tm(int64_t epoch);
std::string format_duration(uint32_t seconds);  // "MM:SS", 1시간 이상 "1h52m", 10시간 이상 "10h+"(목록 줄 폭)
bool tm_plausible(const Tm& t);  // 2025년 이상이고 월·일·시·분·초가 범위 안
