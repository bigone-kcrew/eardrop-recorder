#include "check.h"
#include "gesture.h"

static Gesture press_release(GestureDetector& d, uint32_t t0, uint32_t heldMs) {
  d.update(t0, true);
  return d.update(t0 + heldMs, false);
}

static void test_short_press() {
  GestureDetector d;
  CHECK(press_release(d, 0, 100) == Gesture::Short);
}
static void test_long_press() {
  GestureDetector d;
  CHECK(press_release(d, 0, 1600) == Gesture::Long);
}
static void test_dead_zone_1000_to_1500_is_none() {
  GestureDetector d;
  CHECK(press_release(d, 0, 1200) == Gesture::None);
}
static void test_boundaries() {
  GestureDetector d;
  CHECK(press_release(d, 0, 999) == Gesture::Short);
  CHECK(press_release(d, 5000, 1000) == Gesture::None);
  CHECK(press_release(d, 10000, 1499) == Gesture::None);
  CHECK(press_release(d, 15000, 1500) == Gesture::Long);
  CHECK(press_release(d, 20000, 30) == Gesture::Short);
}
static void test_bounce_under_30ms_ignored() {
  GestureDetector d;
  CHECK(press_release(d, 0, 20) == Gesture::None);
  CHECK(press_release(d, 100, 29) == Gesture::None);
}
static void test_no_event_while_held() {
  GestureDetector d;
  CHECK(d.update(0, true) == Gesture::None);
  CHECK(d.update(500, true) == Gesture::None);
}

static void test_pair_single_button_event() {
  ButtonPair p;
  p.update(0, true, false);
  ButtonEvent e = p.update(120, false, false);
  CHECK(e.has);
  CHECK(e.btn == Btn::Boot);
  CHECK(e.gesture == Gesture::Short);
}
static void test_pair_pwr_long() {
  ButtonPair p;
  p.update(0, false, true);
  p.update(800, false, true);
  ButtonEvent e = p.update(1700, false, false);
  CHECK(e.has);
  CHECK(e.btn == Btn::Pwr);
  CHECK(e.gesture == Gesture::Long);
}
static void test_both_buttons_pressed_ignored() {
  ButtonPair p;
  p.update(0, true, false);
  p.update(50, true, true);              // PWR가 겹쳐 눌림
  ButtonEvent a = p.update(200, false, true);   // BOOT 먼저 뗌
  ButtonEvent b = p.update(250, false, false);  // PWR 뗌
  CHECK(!a.has);
  CHECK(!b.has);
  // 뗀 뒤에는 정상으로 돌아온다
  p.update(1000, false, true);
  ButtonEvent c = p.update(1100, false, false);
  CHECK(c.has);
  CHECK(c.btn == Btn::Pwr);
}
static void test_sequential_presses_both_reported() {
  ButtonPair p;
  p.update(0, true, false);
  ButtonEvent a = p.update(100, false, false);
  p.update(500, false, true);
  ButtonEvent b = p.update(600, false, false);
  CHECK(a.has && a.btn == Btn::Boot);
  CHECK(b.has && b.btn == Btn::Pwr);
}

static void test_combo_fires_after_3s_once() {
  ComboHold c;
  CHECK(!c.update(0, true, true));
  CHECK(!c.update(2999, true, true));
  CHECK(c.update(3000, true, true));
  CHECK(!c.update(3500, true, true));  // 한 번만
  CHECK(!c.update(9000, true, true));
}
static void test_combo_needs_both_buttons() {
  ComboHold c;
  CHECK(!c.update(0, true, false));
  CHECK(!c.update(5000, true, false));
  ComboHold d;
  CHECK(!d.update(0, false, true));
  CHECK(!d.update(5000, false, true));
}
static void test_combo_resets_when_released_and_can_fire_again() {
  ComboHold c;
  c.update(0, true, true);
  CHECK(!c.update(2000, true, false));  // 중간에 한 버튼을 뗌 → 처음부터
  CHECK(!c.update(2100, true, true));
  CHECK(!c.update(5099, true, true));
  CHECK(c.update(5100, true, true));
  c.update(6000, false, false);
  c.update(7000, true, true);
  CHECK(c.update(10000, true, true));   // 뗐다가 다시 누르면 다시 동작
}

int main() {
  test_short_press();
  test_long_press();
  test_dead_zone_1000_to_1500_is_none();
  test_boundaries();
  test_bounce_under_30ms_ignored();
  test_no_event_while_held();
  test_pair_single_button_event();
  test_pair_pwr_long();
  test_both_buttons_pressed_ignored();
  test_sequential_presses_both_reported();
  test_combo_fires_after_3s_once();
  test_combo_needs_both_buttons();
  test_combo_resets_when_released_and_can_fire_again();
  return g_failures ? 1 : 0;
}
