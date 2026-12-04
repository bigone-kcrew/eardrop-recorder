#pragma once
#include <cstdint>
#include <cstddef>
#include <cstring>
#include <string>
struct IPAddress {};
// Model the real core's virtual connect chain and HTTPClient's NetworkClient dispatch.
class WiFiClientSecure {
 public:
  bool insecure = false, bundle = false, live = false, peer = true, handshake = true;
  int handshakes = 0;
  std::string sent;
  uint8_t digest[32] = {};
  virtual ~WiFiClientSecure() = default;
  virtual int connect(const char*, uint16_t) { ++handshakes; live = handshake; return live; }
  virtual int connect(IPAddress, uint16_t) { ++handshakes; live = handshake; return live; }
  virtual int connect(const char* host, uint16_t port, int32_t) { return connect(host, port); }
  virtual int connect(IPAddress ip, uint16_t port, int32_t) { return connect(ip, port); }
  virtual size_t write(const uint8_t* p, size_t n) { if (!live) return 0; sent.append((const char*)p, n); return n; }
  virtual size_t write(uint8_t c) { return write(&c, 1); }
  virtual void stop() { live = false; }
  void setInsecure() { insecure = true; }
  void setCACertBundle(const uint8_t*, size_t) { bundle = true; }
  bool getFingerprintSHA256(uint8_t* out) { if (!peer) return false; memcpy(out, digest, 32); return true; }
};
