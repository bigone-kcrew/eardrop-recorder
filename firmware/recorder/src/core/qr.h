#pragma once
// 작은 QR 부호기: 바이트 모드, 버전 1~6, 오류정정 M(안 들어가면 L). Wi-Fi 접속용 짧은 문자열 전용.
#include <cstdint>
#include <string>
#include <vector>

struct QrCode {
  int size = 0;                  // 한 변의 모듈 수 (버전 v → 17+4v)
  std::vector<uint8_t> modules;  // size*size, 1=검정
  bool get(int x, int y) const { return x >= 0 && y >= 0 && x < size && y < size && modules[(size_t)y * size + x]; }
};

bool qr_encode(const std::string& text, QrCode& out);  // 범위(버전 6, L)를 넘으면 false
std::string wifi_qr_payload(const std::string& ssid, const std::string& password);  // WIFI:T:WPA;S:..;P:..;;

// 내부 부품(시험용으로 공개)
uint8_t qr_gf_mul(uint8_t a, uint8_t b);
std::vector<uint8_t> qr_rs_remainder(const std::vector<uint8_t>& data, int ecLen);
int qr_format_bits(int eccBits /*M=0, L=1*/, int mask);
