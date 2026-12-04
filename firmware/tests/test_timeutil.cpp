#include <string>
#include "check.h"
#include "timeutil.h"

static void test_known_epochs() {
  CHECK_EQ(tm_to_epoch(Tm{1970, 1, 1, 0, 0, 0}), (int64_t)0);
  CHECK_EQ(tm_to_epoch(Tm{2000, 1, 1, 0, 0, 0}), (int64_t)946684800);
  CHECK_EQ(tm_to_epoch(Tm{2026, 12, 4, 6, 59, 0}), (int64_t)1796367540);
  CHECK_EQ(tm_to_epoch(Tm{2028, 2, 29, 23, 59, 59}), (int64_t)1835481599);
  CHECK_EQ(tm_to_epoch(Tm{2038, 1, 19, 3, 14, 8}), (int64_t)2147483648LL);
}
static void test_round_trip() {
  const int64_t samples[] = {0, 946684800, 1796367540, 1835481599, 2147483648LL};
  for (int64_t e : samples) CHECK_EQ(tm_to_epoch(epoch_to_tm(e)), e);
  Tm t = epoch_to_tm(1796367540);
  CHECK(t.year == 2026 && t.mon == 12 && t.day == 4 && t.hour == 6 && t.min == 59 && t.sec == 0);
}
static void test_format_duration() {  // 목록 줄 폭에 맞는 짧은 길이 표기
  CHECK_EQ(format_duration(0), std::string("00:00"));
  CHECK_EQ(format_duration(59), std::string("00:59"));
  CHECK_EQ(format_duration(3599), std::string("59:59"));
  CHECK_EQ(format_duration(3600), std::string("1h00m"));
  CHECK_EQ(format_duration(6734), std::string("1h52m"));
  CHECK_EQ(format_duration(35999), std::string("9h59m"));
  CHECK_EQ(format_duration(36000), std::string("10h+"));
  CHECK_EQ(format_duration(400000), std::string("10h+"));
}
static void test_plausible_year() {
  CHECK(tm_plausible(Tm{2026, 12, 4, 6, 59, 0}));
  CHECK(!tm_plausible(Tm{2000, 1, 1, 0, 0, 5}));   // RTC가 초기화된 값
  CHECK(!tm_plausible(Tm{2026, 13, 4, 6, 59, 0}));
  CHECK(!tm_plausible(Tm{2026, 12, 32, 6, 59, 0}));
  CHECK(!tm_plausible(Tm{2026, 12, 4, 24, 0, 0}));
}

int main() {
  test_known_epochs();
  test_round_trip();
  test_format_duration();
  test_plausible_year();
  return g_failures ? 1 : 0;
}
