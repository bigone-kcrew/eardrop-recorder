// Arduino ESP32 3.2.0: every HTTPClient connection/reconnection verifies before write().
#pragma once
#include <WiFiClientSecure.h>
#include "../core/pin.h"

class TlsClient : public WiFiClientSecure {
 public:
  TlsClient(const std::string& pin, const uint8_t* bundle, size_t size) : pin_(pin) {
    if (pin_.empty()) setCACertBundle(bundle, size);
    else setInsecure(); // Chain/hostname are replaced by the leaf DER SHA-256 check below.
  }

  int connect(const char* host, uint16_t port) override {
    if (!prepare()) return 0;
    return verifyPeer(WiFiClientSecure::connect(host, port));
  }
  int connect(IPAddress ip, uint16_t port) override {
    if (!prepare()) return 0;
    return verifyPeer(WiFiClientSecure::connect(ip, port));
  }
  int connect(const char* host, uint16_t port, int32_t timeout) override {
    // Core 3.2.0's timeout overload sets _timeout, then dispatches the two-arg virtual above.
    return WiFiClientSecure::connect(host, port, timeout);
  }
  int connect(IPAddress ip, uint16_t port, int32_t timeout) override {
    return WiFiClientSecure::connect(ip, port, timeout);
  }
  size_t write(const uint8_t* bytes, size_t size) override {
    return verified_ ? WiFiClientSecure::write(bytes, size) : 0;
  }
  size_t write(uint8_t byte) override { return write(&byte, 1); }
  void stop() override { verified_ = false; WiFiClientSecure::stop(); }
  PinFailure pinFailure() const { return failure_; }

 private:
  const std::string pin_;
  bool verified_ = false;
  PinFailure failure_ = PinFailure::None;

  bool prepare() {
    verified_ = false;
    failure_ = pin_check(pin_, "");
    if (failure_ != PinFailure::Invalid) { failure_ = PinFailure::None; return true; }
    stop();
    return false;
  }
  int verifyPeer(int connected) {
    if (!connected) return 0;
    if (!pin_.empty()) {
      uint8_t hash[32];
      std::string hex;
      if (getFingerprintSHA256(hash)) {
        const char* digits = "0123456789abcdef";
        for (uint8_t b : hash) { hex += digits[b >> 4]; hex += digits[b & 15]; }
      }
      failure_ = pin_check(pin_, hex);
      if (failure_ != PinFailure::None) { stop(); return 0; }
    }
    verified_ = true;
    return 1;
  }
};
