// PCF85063 RTC (I2C 0x51). 시각은 한국 표준시로 저장한다.
#pragma once
#include "../core/meta.h"

namespace rtc_hal {
bool read(Tm& t, bool& valid);  // valid: OS 플래그가 없고 값이 그럴듯함
bool set(const Tm& t);          // OS 플래그를 지우며 설정
void invalidate();              // 시험용: OS 플래그를 세운다
}  // namespace rtc_hal
