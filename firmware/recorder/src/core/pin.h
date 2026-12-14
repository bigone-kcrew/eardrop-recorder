// Certificate pin decisions have no Arduino dependency.
#pragma once
#include <string>

enum class PinFailure { None, Invalid, MissingCertificate, Mismatch };
PinFailure pin_check(const std::string& expected, const std::string& computedHex);
const char* pin_failure_text(PinFailure failure);
