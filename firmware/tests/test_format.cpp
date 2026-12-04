#include <string>
#include "check.h"
#include "format.h"
#include "policy.h"

static const uint64_t MiB = 1024ull * 1024;
static const uint64_t GiB = 1024 * MiB;

static void test_just_sent_text() {
  CHECK_EQ(format_just_sent(2), std::string("방금 2건 전송"));
  CHECK_EQ(format_just_sent(137), std::string("방금 137건 전송"));
}
static void test_log_line() {
  CHECK_EQ(log_line(true, 2026, 12, 4, 9, 35, 7, 12, "rec start p"), std::string("2026-12-04 09:35 #7 +12s rec start p"));
  CHECK_EQ(log_line(false, 0, 0, 0, 0, 0, 7, 3, "boot"), std::string("--- #7 +3s boot"));
}
static void test_format_mb() {
  CHECK_EQ(format_mb(300000), std::string("0.3MB"));
  CHECK_EQ(format_mb(12 * MiB + 314573), std::string("12.3MB"));
  CHECK_EQ(format_mb(79 * MiB), std::string("79MB"));
  CHECK_EQ(format_mb(GiB + GiB / 2), std::string("1.5GB"));
  CHECK_EQ(format_mb(0), std::string("0.0MB"));
}
static void test_format_rate() {
  CHECK_EQ(format_rate(0), std::string("0KB/s"));
  CHECK_EQ(format_rate(41 * 1024), std::string("41KB/s"));
  CHECK_EQ(format_rate(1024 * 1024 + 209715), std::string("1.2MB/s"));
}
static void test_format_eta() {
  CHECK_EQ(format_eta(-1), std::string("계산 중"));
  CHECK_EQ(format_eta(0), std::string("1분 미만 남음"));
  CHECK_EQ(format_eta(59), std::string("1분 미만 남음"));
  CHECK_EQ(format_eta(60), std::string("약 1분 남음"));
  CHECK_EQ(format_eta(700), std::string("약 12분 남음"));       // 11.67분 → 올림
  CHECK_EQ(format_eta(3600), std::string("약 1시간 0분 남음"));
  CHECK_EQ(format_eta(3900), std::string("약 1시간 5분 남음"));
}
static void test_upload_progress() {
  UploadProgress p = upload_progress(1000, 4000, 10000);
  CHECK_EQ(p.pct, 25);
  CHECK_EQ(p.rateBps, 100u);
  CHECK_EQ(p.etaSec, 30);
  p = upload_progress(0, 4000, 0);
  CHECK_EQ(p.pct, 0);
  CHECK_EQ(p.rateBps, 0u);
  CHECK_EQ(p.etaSec, -1);  // 아직 속도를 모른다
  p = upload_progress(4000, 4000, 5000);
  CHECK_EQ(p.pct, 100);
  CHECK_EQ(p.etaSec, 0);
  p = upload_progress(10, 0, 1000);  // 전체 크기 0
  CHECK_EQ(p.pct, 0);
}
static void test_format_elapsed() {  // 녹음 중 큰 글씨: 경과 시간 h:mm
  CHECK_EQ(format_elapsed(0), std::string("0:00"));
  CHECK_EQ(format_elapsed(59), std::string("0:00"));
  CHECK_EQ(format_elapsed(60), std::string("0:01"));
  CHECK_EQ(format_elapsed(1500), std::string("0:25"));
  CHECK_EQ(format_elapsed(3600), std::string("1:00"));
  CHECK_EQ(format_elapsed(5100), std::string("1:25"));
  CHECK_EQ(format_elapsed(36000), std::string("10:00"));
}
static void test_format_capacity() {
  CHECK_EQ(format_capacity(GiB, 16000), std::string("SD 1.0GB · 약 9시간"));          // 1GiB / 32000B/s = 9.3시간
  CHECK_EQ(format_capacity(500 * MiB, 16000), std::string("SD 500MB · 약 4시간"));
  CHECK_EQ(format_capacity(10 * MiB, 16000), std::string("SD 10MB · 약 5분"));
  CHECK_EQ(format_capacity(200 * GiB, 16000), std::string("SD 200GB · 약 1864시간"));
  CHECK_EQ(format_capacity(GiB, 48000), std::string("SD 1.0GB · 약 3시간"));         // 샘플레이트가 높으면 짧아진다
  CHECK_EQ(format_capacity(0, 16000), std::string("SD 확인 필요"));                  // 읽을 수 없음
}

int main() {
  test_just_sent_text();
  test_log_line();
  test_format_mb();
  test_format_rate();
  test_format_eta();
  test_upload_progress();
  test_format_elapsed();
  test_format_capacity();
  return g_failures ? 1 : 0;
}
