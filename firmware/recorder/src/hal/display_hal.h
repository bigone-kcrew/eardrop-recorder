// 4색 e-paper 갱신(약 20초)을 별도 작업으로 한다. show()는 즉시 돌아오고, 갱신 중이면 최신 프레임만 대기한다.
#pragma once
#include "../core/framebuffer.h"

namespace display_hal {
void begin();
void show(const Frame4& f, bool fast = false);
bool busy();  // 갱신 중이거나 대기 프레임이 있음
}  // namespace display_hal
