// WAV 재생(기기 스피커). 별도 작업에서 재생하고 끝나면 스스로 코덱을 닫는다.
#pragma once
#include <string>

namespace playback_hal {
bool play(const std::string& wavPath, int volume = 70);  // 시작하면 true. 다른 재생·녹음 중이면 false
void stop();
bool playing();
}  // namespace playback_hal
