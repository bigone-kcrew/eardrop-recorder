#include "gesture.h"

Gesture GestureDetector::update(uint32_t nowMs, bool pressed) {
  released_ = false;
  if (pressed) {
    if (!down_) {
      down_ = true;
      downAt_ = nowMs;
    }
    return Gesture::None;
  }
  if (!down_) return Gesture::None;
  down_ = false;
  released_ = true;
  const uint32_t held = nowMs - downAt_;
  if (held < 30) return Gesture::None;
  if (held < 1000) return Gesture::Short;
  if (held >= 1500) return Gesture::Long;
  return Gesture::None;
}

ButtonEvent ButtonPair::update(uint32_t nowMs, bool bootDown, bool pwrDown) {
  if (bootDown && pwrDown) bootTaint_ = pwrTaint_ = true;
  ButtonEvent ev;
  const Gesture gb = boot_.update(nowMs, bootDown);
  if (boot_.justReleased()) {
    if (!bootTaint_ && gb != Gesture::None) { ev.has = true; ev.btn = Btn::Boot; ev.gesture = gb; }
    bootTaint_ = false;
  }
  const Gesture gp = pwr_.update(nowMs, pwrDown);
  if (pwr_.justReleased()) {
    if (!pwrTaint_ && gp != Gesture::None && !ev.has) { ev.has = true; ev.btn = Btn::Pwr; ev.gesture = gp; }
    pwrTaint_ = false;
  }
  return ev;
}

bool ComboHold::update(uint32_t nowMs, bool bootDown, bool pwrDown) {
  if (!(bootDown && pwrDown)) {
    active_ = false;
    fired_ = false;
    return false;
  }
  if (!active_) {
    active_ = true;
    since_ = nowMs;
  }
  if (!fired_ && nowMs - since_ >= 3000) {
    fired_ = true;
    return true;
  }
  return false;
}
