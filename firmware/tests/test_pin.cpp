#include "check.h"
#include "config.h"
#include "pin.h"
#include "framebuffer.h"
#include "screens.h"
#include "texts.h"

int main() {
  const std::string hex(64, 'a');
  CHECK_EQ(pin_check("", ""), PinFailure::None);
  CHECK_EQ(pin_check("wrong", hex), PinFailure::Invalid);
  CHECK_EQ(pin_check(" : ", hex), PinFailure::Invalid);
  CHECK_EQ(pin_check(hex, ""), PinFailure::MissingCertificate);
  CHECK_EQ(pin_check(hex, std::string(63, 'a') + "b"), PinFailure::Mismatch);
  CHECK_EQ(pin_check(hex, "b" + std::string(63, 'a')), PinFailure::Mismatch);
  CHECK_EQ(pin_check(std::string(64, 'A'), hex), PinFailure::None);
  CHECK_EQ(std::string(pin_failure_text(PinFailure::Mismatch)), "인증서 지문 불일치");
  CHECK_EQ(std::string(pin_failure_text(PinFailure::Invalid)), "인증서 지문 설정 오류");
  Config c;
  c.personal = {"https://pc:8443", "token", "broken"};
  std::string err;
  config_validate(c, false, err);
  CHECK_EQ(c.personal.pin, "broken"); // Invalid pin must never become empty/CA fallback.
  CHECK_EQ(pin_check(c.personal.pin, hex), PinFailure::Invalid);
  for (PinFailure failure : {PinFailure::Invalid, PinFailure::MissingCertificate, PinFailure::Mismatch}) {
    Frame4 screen;
    draw_error(screen, pin_failure_text(failure), texts::PinCheckLine, ErrorIcon::Warning);
    CHECK_EQ(screen.missingGlyphs(), 0u);
    CHECK(screen.textWidth(pin_failure_text(failure), 20) <= 196);
  }
  return g_failures ? 1 : 0;
}
