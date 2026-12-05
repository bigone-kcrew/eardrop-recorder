#include "check.h"
#include "ui_state.h"

static Action act(UiMachine& u, uint32_t t, Btn b, Gesture g) { return u.onGesture(t, b, g); }

static void test_idle_actions() {
  UiMachine u;
  Action a = act(u, 0, Btn::Boot, Gesture::Short);
  CHECK(a.type == ActType::StartRecording);
  CHECK(a.mode == Mode::Personal);
  a = act(u, 0, Btn::Pwr, Gesture::Short);
  CHECK(a.type == ActType::StartRecording);
  CHECK(a.mode == Mode::Meeting);
  CHECK(act(u, 0, Btn::Pwr, Gesture::Long).type == ActType::PowerOff);
  CHECK(act(u, 0, Btn::Boot, Gesture::None).type == ActType::None);
  CHECK(u.state() == UiState::Idle);  // 시작·꺼짐 동작은 앱이 확인하기 전까지 상태를 바꾸지 않는다
}
static void test_idle_boot_long_opens_list() {
  UiMachine u;
  CHECK(act(u, 0, Btn::Boot, Gesture::Long).type == ActType::OpenList);
  CHECK(u.state() == UiState::List);
}
static void test_recording_same_for_both_modes() {
  for (int m = 0; m < 2; m++) {
    UiMachine u;
    u.onRecordingStarted(1000);
    CHECK(u.state() == UiState::Recording);
    CHECK(act(u, 5000, Btn::Boot, Gesture::Short).type == ActType::StopRecording);
    CHECK(act(u, 5000, Btn::Pwr, Gesture::Short).type == ActType::AddMarker);
    CHECK(act(u, 5000, Btn::Pwr, Gesture::Long).type == ActType::None);   // 전원 끄기 막음
    CHECK(act(u, 5000, Btn::Boot, Gesture::Long).type == ActType::None);
  }
}
static void test_stop_ignored_first_3_seconds() {
  UiMachine u;
  u.onRecordingStarted(1000);
  CHECK(act(u, 3900, Btn::Boot, Gesture::Short).type == ActType::None);          // 2900ms
  CHECK(act(u, 4100, Btn::Boot, Gesture::Short).type == ActType::StopRecording); // 3100ms
}
static void test_marker_allowed_in_first_3_seconds() {
  UiMachine u;
  u.onRecordingStarted(0);
  CHECK(act(u, 500, Btn::Pwr, Gesture::Short).type == ActType::AddMarker);
}
static void test_recording_stopped_returns_idle() {
  UiMachine u;
  u.onRecordingStarted(0);
  u.onRecordingStopped();
  CHECK(u.state() == UiState::Idle);
  CHECK(act(u, 10000, Btn::Boot, Gesture::Short).type == ActType::StartRecording);
}
static void test_list_actions() {
  UiMachine u;
  act(u, 0, Btn::Boot, Gesture::Long);  // 목록 열기
  Action a = act(u, 0, Btn::Boot, Gesture::Short);
  CHECK(a.type == ActType::SelectItem);
  CHECK_EQ(a.n, 0);
  CHECK(act(u, 0, Btn::Pwr, Gesture::Short).type == ActType::PageKey);
  CHECK(act(u, 0, Btn::Pwr, Gesture::Long).type == ActType::SendNow);
  CHECK(act(u, 0, Btn::Boot, Gesture::Long).type == ActType::CloseList);
  CHECK(u.state() == UiState::Idle);
}

static void test_single_server_buttons() {
  UiMachine u;
  u.setDualServerButtons(false);
  CHECK(act(u, 0, Btn::Boot, Gesture::Long).type == ActType::None);
  CHECK(act(u, 0, Btn::Boot, Gesture::Short).type == ActType::StartRecording);
  CHECK(act(u, 0, Btn::Pwr, Gesture::Short).type == ActType::OpenList);
  CHECK(u.state() == UiState::List);
  CHECK(act(u, 0, Btn::Pwr, Gesture::Short).type == ActType::SelectItem);
  CHECK(act(u, 0, Btn::Boot, Gesture::Short).type == ActType::PageKey);
  CHECK(act(u, 0, Btn::Boot, Gesture::Long).type == ActType::SendNow);
  CHECK(act(u, 0, Btn::Pwr, Gesture::Long).type == ActType::CloseList);
  CHECK(act(u, 0, Btn::Pwr, Gesture::Long).type == ActType::PowerOff);
}

static void test_force_idle_from_list() {  // I10: 목록에서 다른 화면이 그려졌다면 상태도 대기로
  UiMachine u;
  act(u, 0, Btn::Boot, Gesture::Long);  // 목록 열기
  CHECK(u.state() == UiState::List);
  u.forceIdle();
  CHECK(u.state() == UiState::Idle);
  CHECK(act(u, 0, Btn::Boot, Gesture::Short).type == ActType::StartRecording);  // 더 이상 목록 선택이 아님
}
static void test_force_idle_does_not_end_recording() {
  UiMachine u;
  u.onRecordingStarted(0);
  u.forceIdle();
  CHECK(u.state() == UiState::Recording);
}
static void test_press_counter() {
  PressCounter c;
  c.onShort(0);
  c.onShort(300);
  c.onShort(600);
  CHECK_EQ(c.poll(2099), 0);
  CHECK_EQ(c.poll(2100), 3);
  CHECK_EQ(c.poll(2200), 0);
}
static void test_press_counter_new_press_extends_window() {
  PressCounter c;
  c.onShort(0);
  CHECK_EQ(c.poll(1000), 0);
  c.onShort(1000);
  CHECK_EQ(c.poll(2400), 0);
  CHECK_EQ(c.poll(2500), 2);
}
static void test_press_counter_custom_window() {  // 쪽 넘김은 0.5초 창
  PressCounter c(500);
  c.onShort(0);
  c.onShort(300);
  CHECK_EQ(c.poll(799), 0);
  CHECK_EQ(c.poll(800), 2);
}
static void test_press_counter_reset() {
  PressCounter c;
  c.onShort(0);
  c.reset();
  CHECK_EQ(c.poll(5000), 0);
}

int main() {
  test_idle_actions();
  test_idle_boot_long_opens_list();
  test_recording_same_for_both_modes();
  test_stop_ignored_first_3_seconds();
  test_marker_allowed_in_first_3_seconds();
  test_recording_stopped_returns_idle();
  test_list_actions();
  test_single_server_buttons();
  test_force_idle_from_list();
  test_force_idle_does_not_end_recording();
  test_press_counter();
  test_press_counter_new_press_extends_window();
  test_press_counter_custom_window();
  test_press_counter_reset();
  return g_failures ? 1 : 0;
}
