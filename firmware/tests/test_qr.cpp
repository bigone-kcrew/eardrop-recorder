#include <string>
#include <vector>
#include "check.h"
#include "qr.h"

static void test_gf_and_reed_solomon_known_answers() {
  CHECK_EQ((int)qr_gf_mul(2, 0x80), 0x1D);  // GF(256) 약수 다항식 0x11D
  // 유명한 예제(Thonky): "HELLO WORLD" 1-M 데이터 코드워드 → 오류정정 코드워드 10개
  const std::vector<uint8_t> data = {32, 91, 11, 120, 209, 114, 220, 77, 67, 64, 236, 17, 236, 17, 236, 17};
  const std::vector<uint8_t> want = {196, 35, 39, 119, 235, 215, 231, 226, 93, 23};
  CHECK(qr_rs_remainder(data, 10) == want);
}
static void test_format_bits_known_values() {
  CHECK_EQ(qr_format_bits(/*M*/ 0, 0), 0x5412);  // 형식 정보: 오류정정 M, 마스크 0
  CHECK_EQ(qr_format_bits(/*L*/ 1, 0), 0x77C4);
}
static void test_small_payload_picks_version_and_draws_patterns() {
  QrCode q;
  CHECK(qr_encode("WIFI:T:WPA;S:Recorder-ABCD;P:k7x2np4qaz;;", q));
  CHECK_EQ(q.size, 29);  // 버전 3(10자 영숫자 41바이트·8자리 숫자 39바이트 모두 3-M)
  QrCode q2;
  CHECK(qr_encode("WIFI:T:WPA;S:Recorder-ABCD;P:12345678;;", q2));
  CHECK_EQ(q2.size, 29);
  // 세 모서리의 찾기 무늬: 가운데 3x3 검정, 바로 바깥 한 줄 흰색, 가장자리 검정
  const int corners[3][2] = {{0, 0}, {q.size - 7, 0}, {0, q.size - 7}};
  for (auto& c : corners) {
    CHECK(q.get(c[0] + 3, c[1] + 3));
    CHECK(!q.get(c[0] + 1, c[1] + 1));
    CHECK(q.get(c[0], c[1]));
    CHECK(q.get(c[0] + 6, c[1] + 6));
  }
  for (int i = 8; i < q.size - 8; i++) CHECK_EQ(q.get(i, 6), i % 2 == 0);  // 가로 타이밍 줄
  for (int i = 8; i < q.size - 8; i++) CHECK_EQ(q.get(6, i), i % 2 == 0);
  CHECK(q.get(8, q.size - 8));  // 항상 검은 모듈
  int dark = 0;
  for (int y = 0; y < q.size; y++)
    for (int x = 0; x < q.size; x++) dark += q.get(x, y) ? 1 : 0;
  CHECK(dark * 100 / (q.size * q.size) > 35 && dark * 100 / (q.size * q.size) < 65);  // 검정 비율이 한쪽으로 쏠리지 않는다
}
static void test_format_info_is_written_twice_consistently() {
  QrCode q;
  CHECK(qr_encode("hello", q));
  int a = 0, b = 0;  // 두 곳에 적힌 15비트가 같아야 한다
  const int xs1[15] = {8, 8, 8, 8, 8, 8, 8, 8, 7, 5, 4, 3, 2, 1, 0}, ys1[15] = {0, 1, 2, 3, 4, 5, 7, 8, 8, 8, 8, 8, 8, 8, 8};
  for (int i = 0; i < 15; i++) a |= (q.get(xs1[i], ys1[i]) ? 1 : 0) << i;
  for (int i = 0; i < 8; i++) b |= (q.get(q.size - 1 - i, 8) ? 1 : 0) << i;
  for (int i = 8; i < 15; i++) b |= (q.get(8, q.size - 15 + i) ? 1 : 0) << i;
  CHECK_EQ(a, b);
  // 15비트는 BCH(15,5) 부호어: 마스크를 벗기면 (ecc<<3|mask)에서 계산한 값과 같다
  bool found = false;
  for (int ecc = 0; ecc < 4; ecc++)
    for (int mask = 0; mask < 8; mask++)
      if (qr_format_bits(ecc, mask) == a) found = true;
  CHECK(found);
}
static void test_bigger_payload_and_limits() {
  QrCode q;
  CHECK(qr_encode(std::string(60, 'a'), q));  // 더 큰 버전을 고른다
  CHECK(q.size > 29);
  CHECK(!qr_encode(std::string(200, 'a'), q));  // 지원 범위(버전 6)를 넘으면 false
  CHECK(!qr_encode("", q) || q.size == 21);
}
static void test_wifi_payload_escapes_specials() {
  CHECK_EQ(wifi_qr_payload("Recorder-ABCD", "k7x2np4qaz"), std::string("WIFI:T:WPA;S:Recorder-ABCD;P:k7x2np4qaz;;"));
  CHECK_EQ(wifi_qr_payload("a;b", "p:w\\"), std::string("WIFI:T:WPA;S:a\\;b;P:p\\:w\\\\;;"));
}
int main() {
  test_gf_and_reed_solomon_known_answers();
  test_format_bits_known_values();
  test_small_payload_picks_version_and_draws_patterns();
  test_format_info_is_written_twice_consistently();
  test_bigger_payload_and_limits();
  test_wifi_payload_escapes_specials();
  return g_failures ? 1 : 0;
}
