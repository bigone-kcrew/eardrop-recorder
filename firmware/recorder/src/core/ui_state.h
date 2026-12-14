// 스펙 5.7.1의 버튼 규칙 표. 상태와 제스처 → 동작.
#pragma once
#include <cstdint>

#include "gesture.h"

enum class Mode { Personal, Meeting };
enum class UiState { Idle, Recording, List };
enum class ActType { None, StartRecording, StopRecording, AddMarker, OpenList, CloseList, PowerOff, SendNow, PageKey, SelectItem };

struct Action {
  ActType type = ActType::None;
  Mode mode = Mode::Personal;
  int n = 0;
};

class UiMachine {
 public:
  void setDualServerButtons(bool enabled) { dualServerButtons_ = enabled; }
  Action onGesture(uint32_t nowMs, Btn b, Gesture g);
  void onRecordingStarted(uint32_t nowMs);  // 앱이 녹음 시작을 확인했을 때
  void onRecordingStopped();
  void forceIdle();  // 목록 밖의 화면(전송 결과·오류)이 그려졌을 때. 녹음 중에는 바꾸지 않는다
  UiState state() const { return state_; }

 private:
  bool dualServerButtons_ = true;
  UiState state_ = UiState::Idle;
  uint32_t startedAt_ = 0;
};

// 목록 화면에서 BOOT를 n번 짧게 누르고 1500ms 기다리면 n을 돌려준다.
class PressCounter {
 public:
  explicit PressCounter(uint32_t windowMs = 1500) : window_(windowMs) {}
  void onShort(uint32_t nowMs);
  int poll(uint32_t nowMs);
  void reset();

 private:
  uint32_t window_;
  int count_ = 0;
  uint32_t last_ = 0;
};
