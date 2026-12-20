// 외부 의존 없는 SHA-256 (업로드 무결성 확인용).
#pragma once
#include <cstddef>
#include <cstdint>
#include <string>

class Sha256 {
 public:
  Sha256();
  void update(const uint8_t* data, size_t len);
  std::string hexFinal();  // 한 번만 호출

 private:
  void block(const uint8_t* p);
  uint32_t h_[8];
  uint8_t buf_[64];
  size_t bufLen_;
  uint64_t totalLen_;
};
