// 아주 작은 호스트 테스트 도구: CHECK / CHECK_EQ / CHECK_NEAR. 실패하면 g_failures가 늘고 main이 1을 돌려준다.
#pragma once
#include <cmath>
#include <cstdio>
#include <string>
#include <type_traits>

static int g_failures = 0;

template <typename T>
inline std::string show(const T& v) {
  if constexpr (std::is_enum_v<T>) return std::to_string(static_cast<long long>(v));
  else if constexpr (std::is_arithmetic_v<T>) return std::to_string(v);
  else if constexpr (std::is_convertible_v<T, std::string>) return std::string("\"") + std::string(v) + "\"";
  else return "?";
}

#define CHECK(c) do { if (!(c)) { std::fprintf(stderr, "%s:%d: CHECK failed: %s\n", __FILE__, __LINE__, #c); g_failures++; } } while (0)
#define CHECK_EQ(a, b) do { auto _a = (a); auto _b = (b); if (!(_a == _b)) { \
  std::fprintf(stderr, "%s:%d: CHECK_EQ failed: %s (%s) != %s (%s)\n", __FILE__, __LINE__, #a, show(_a).c_str(), #b, show(_b).c_str()); g_failures++; } } while (0)
#define CHECK_NEAR(a, b, eps) do { double _a = (a), _b = (b); if (std::fabs(_a - _b) > (eps)) { \
  std::fprintf(stderr, "%s:%d: CHECK_NEAR failed: %s (%g) vs %s (%g) eps %g\n", __FILE__, __LINE__, #a, _a, #b, _b, (double)(eps)); g_failures++; } } while (0)
