#include "timeutil.h"

#include <cstdio>

// Howard Hinnant의 civil-days 알고리즘
static int64_t days_from_civil(int64_t y, unsigned m, unsigned d) {
  y -= m <= 2;
  const int64_t era = (y >= 0 ? y : y - 399) / 400;
  const unsigned yoe = (unsigned)(y - era * 400);
  const unsigned doy = (153 * (m + (m > 2 ? -3 : 9)) + 2) / 5 + d - 1;
  const unsigned doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
  return era * 146097 + (int64_t)doe - 719468;
}

int64_t tm_to_epoch(const Tm& t) {
  return days_from_civil(t.year, t.mon, t.day) * 86400 + t.hour * 3600 + t.min * 60 + t.sec;
}

Tm epoch_to_tm(int64_t e) {
  int64_t days = e / 86400;
  int64_t rem = e % 86400;
  if (rem < 0) { rem += 86400; days--; }
  days += 719468;
  const int64_t era = (days >= 0 ? days : days - 146096) / 146097;
  const unsigned doe = (unsigned)(days - era * 146097);
  const unsigned yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
  int64_t y = (int64_t)yoe + era * 400;
  const unsigned doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
  const unsigned mp = (5 * doy + 2) / 153;
  const unsigned d = doy - (153 * mp + 2) / 5 + 1;
  const unsigned m = mp < 10 ? mp + 3 : mp - 9;
  y += m <= 2;
  Tm t;
  t.year = (int)y;
  t.mon = (int)m;
  t.day = (int)d;
  t.hour = (int)(rem / 3600);
  t.min = (int)(rem % 3600 / 60);
  t.sec = (int)(rem % 60);
  return t;
}

bool tm_plausible(const Tm& t) {
  return t.year >= 2025 && t.year <= 2099 && t.mon >= 1 && t.mon <= 12 && t.day >= 1 && t.day <= 31 && t.hour >= 0 && t.hour <= 23 &&
         t.min >= 0 && t.min <= 59 && t.sec >= 0 && t.sec <= 59;
}

std::string format_duration(uint32_t s) {
  char b[16];
  if (s >= 36000) return "10h+";
  if (s >= 3600) std::snprintf(b, sizeof(b), "%uh%02um", (unsigned)(s / 3600), (unsigned)(s % 3600 / 60));
  else std::snprintf(b, sizeof(b), "%02u:%02u", (unsigned)(s / 60), (unsigned)(s % 60));
  return b;
}
