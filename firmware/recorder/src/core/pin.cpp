#include "pin.h"
#include "config.h"
#include "texts.h"

PinFailure pin_check(const std::string& expected, const std::string& computedHex) {
  if (expected.empty()) return PinFailure::None;
  const std::string normalized = pin_normalize(expected);
  if (normalized.empty()) return PinFailure::Invalid;
  if (computedHex.size() != 64) return PinFailure::MissingCertificate;
  // Always inspect all 64 digits: no prefix-dependent early return.
  unsigned diff = 0;
  for (size_t i = 0; i < 64; ++i) diff |= (unsigned char)normalized[i] ^ (unsigned char)computedHex[i];
  return diff ? PinFailure::Mismatch : PinFailure::None;
}

const char* pin_failure_text(PinFailure failure) {
  switch (failure) {
    case PinFailure::Invalid: return texts::PinInvalid;
    case PinFailure::MissingCertificate: return texts::PinMissing;
    case PinFailure::Mismatch: return texts::PinMismatch;
    default: return "";
  }
}
