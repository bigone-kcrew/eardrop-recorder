#include "rtc_hal.h"

#include <Arduino.h>
#include <Wire.h>

#include "../core/timeutil.h"
#include "hw.h"

namespace rtc_hal {
static const uint8_t kAddr = 0x51;
static bool g_wire = false;
static void ensureWire() {
  if (!g_wire) {
    Wire.begin(hw::kSda, hw::kScl);
    g_wire = true;
  }
}
static uint8_t dec(uint8_t v) { return (v >> 4) * 10 + (v & 0x0F); }
static uint8_t enc(uint8_t v) { return ((v / 10) << 4) | (v % 10); }

bool read(Tm& t, bool& valid) {
  ensureWire();
  Wire.beginTransmission(kAddr);
  Wire.write(0x04);
  if (Wire.endTransmission(false) != 0) return false;
  if (Wire.requestFrom((int)kAddr, 7) != 7) return false;
  const uint8_t s = Wire.read(), mi = Wire.read(), h = Wire.read(), d = Wire.read(), wd = Wire.read(), mo = Wire.read(), y = Wire.read();
  (void)wd;
  t = Tm{2000 + dec(y), dec(mo & 0x1F), dec(d & 0x3F), dec(h & 0x3F), dec(mi & 0x7F), dec(s & 0x7F)};
  valid = !(s & 0x80) && tm_plausible(t);
  return true;
}

bool set(const Tm& t) {
  ensureWire();
  Wire.beginTransmission(kAddr);
  Wire.write(0x04);
  Wire.write(enc(t.sec) & 0x7F);
  Wire.write(enc(t.min));
  Wire.write(enc(t.hour));
  Wire.write(enc(t.day));
  Wire.write(0);
  Wire.write(enc(t.mon));
  Wire.write(enc(t.year % 100));
  return Wire.endTransmission() == 0;
}

void invalidate() {
  ensureWire();
  Wire.beginTransmission(kAddr);
  Wire.write(0x04);
  Wire.write(0x80);
  Wire.endTransmission();
}
}  // namespace rtc_hal
