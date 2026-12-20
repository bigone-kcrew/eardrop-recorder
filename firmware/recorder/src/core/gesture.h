// 버튼 누름 길이로 제스처를 판정한다(뗄 때 판정). 짧게 30~999ms, 길게 1500ms 이상, 그 사이와 30ms 미만은 None.
#pragma once
#include <cstdint>

enum class Btn { Boot, Pwr };
enum class Gesture { None, Short, Long };

class GestureDetector {
 public:
  Gesture update(uint32_t nowMs, bool pressed);
  bool justReleased() const { return released_; }  // 직전 update가 "뗌"이었는가

 private:
  bool down_ = false;
  bool released_ = false;
  uint32_t downAt_ = 0;
};

// 두 버튼을 함께 3초 이상 누르고 있으면 한 번 true (설정 모드 진입). 어느 한쪽을 떼면 처음부터.
class ComboHold {
 public:
  bool update(uint32_t nowMs, bool bootDown, bool pwrDown);

 private:
  bool active_ = false, fired_ = false;
  uint32_t since_ = 0;
};

struct ButtonEvent {
  bool has = false;
  Btn btn = Btn::Boot;
  Gesture gesture = Gesture::None;
};

// 두 버튼을 함께 본다. 누름 구간이 겹친 두 버튼의 제스처는 모두 무시한다(동시 누름).
class ButtonPair {
 public:
  ButtonEvent update(uint32_t nowMs, bool bootDown, bool pwrDown);

 private:
  GestureDetector boot_, pwr_;
  bool bootTaint_ = false, pwrTaint_ = false;
};
