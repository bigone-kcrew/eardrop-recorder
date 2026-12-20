#include "ui_state.h"

static const uint32_t kStopIgnoreMs = 3000;

Action UiMachine::onGesture(uint32_t nowMs, Btn b, Gesture g) {
  Action a;
  if (g == Gesture::None) return a;
  switch (state_) {
    case UiState::Idle:
      if (b == Btn::Boot && g == Gesture::Short) { a.type = ActType::StartRecording; a.mode = Mode::Personal; }
      else if (b == Btn::Pwr && g == Gesture::Short) {
        if (dualServerButtons_) { a.type = ActType::StartRecording; a.mode = Mode::Meeting; }
        else { a.type = ActType::OpenList; state_ = UiState::List; }
      }
      else if (b == Btn::Boot && g == Gesture::Long && dualServerButtons_) { a.type = ActType::OpenList; state_ = UiState::List; }
      else if (b == Btn::Pwr && g == Gesture::Long) { a.type = ActType::PowerOff; }
      break;
    case UiState::Recording:
      // 개인·회의 동일: BOOT 짧게 = 정지(시작 후 3초 무시), PWR 짧게 = 마커, 길게 누름은 모두 무시(전원 끄기 막음)
      if (b == Btn::Boot && g == Gesture::Short) {
        if (nowMs - startedAt_ >= kStopIgnoreMs) a.type = ActType::StopRecording;
      } else if (b == Btn::Pwr && g == Gesture::Short) {
        a.type = ActType::AddMarker;
      }
      break;
    case UiState::List:
      if ((b == Btn::Boot) == dualServerButtons_) {
        if (g == Gesture::Short) a.type = ActType::SelectItem;
        else if (g == Gesture::Long) { a.type = ActType::CloseList; state_ = UiState::Idle; }
      } else {
        if (g == Gesture::Short) a.type = ActType::PageKey;
        else if (g == Gesture::Long) a.type = ActType::SendNow;
      }
      break;
  }
  return a;
}

void UiMachine::onRecordingStarted(uint32_t nowMs) {
  state_ = UiState::Recording;
  startedAt_ = nowMs;
}
void UiMachine::onRecordingStopped() { state_ = UiState::Idle; }
void UiMachine::forceIdle() {
  if (state_ == UiState::List) state_ = UiState::Idle;
}

void PressCounter::onShort(uint32_t nowMs) {
  count_++;
  last_ = nowMs;
}
int PressCounter::poll(uint32_t nowMs) {
  if (count_ > 0 && nowMs - last_ >= window_) {
    const int n = count_;
    count_ = 0;
    return n;
  }
  return 0;
}
void PressCounter::reset() { count_ = 0; }
