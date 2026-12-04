#include "net_hal.h"

#include <Arduino.h>
#include <HTTPClient.h>
#include <WiFi.h>
#include <WiFiClientSecure.h>
#include <time.h>

#include "../core/timeutil.h"
#include "../core/upload_plan.h"
#include "rtc_hal.h"
#include "tls_client.h"

extern const uint8_t x509_crt_bundle_start[] asm("_binary_x509_crt_bundle_start");
extern const uint8_t x509_crt_bundle_end[] asm("_binary_x509_crt_bundle_end");

namespace net_hal {
bool connect(const Config& cfg, uint32_t perNetMs, bool (*shouldAbort)()) {
  WiFi.mode(WIFI_STA);
  WiFi.setSleep(false);  // 업로드 중 절전 끔
  // 먼저 한 번 훑어 보이는 이름만 시도한다: 집 밖에서 안 보이는 네트워크마다 시간 제한을 기다리지 않는다.
  // (숨김 SSID는 검색에 안 보여 건너뛴다. 필요하면 나중에 설정으로 풀 수 있다)
  const int found = WiFi.scanNetworks(false, false);
  std::vector<std::string> seen;
  for (int i = 0; i < found; i++) seen.push_back(WiFi.SSID(i).c_str());
  WiFi.scanDelete();
  std::vector<std::string> names;
  for (const auto& w : cfg.wifi) names.push_back(w.ssid);
  std::vector<int> order = visible_networks(names, seen);
  if (found < 0) {  // 검색 자체가 실패하면 보이는지 모르므로 설정된 순서대로 모두 시도한다
    order.clear();
    for (size_t i = 0; i < names.size(); i++) order.push_back((int)i);
  }
  for (int idx : order) {
    const auto& w = cfg.wifi[idx];
    if (shouldAbort && shouldAbort()) break;
    WiFi.begin(w.ssid.c_str(), w.pass.c_str());
    const uint32_t t0 = millis();
    while (WiFi.status() != WL_CONNECTED && millis() - t0 < perNetMs && !(shouldAbort && shouldAbort())) delay(100);
    if (WiFi.status() == WL_CONNECTED) return true;
    WiFi.disconnect();
    delay(300);  // 끊기가 끝나기 전에 다음 begin()을 부르면 'sta is connecting' 오류가 난다
    if (shouldAbort && shouldAbort()) break;
  }
  return false;
}

bool connected() { return WiFi.status() == WL_CONNECTED; }

static void split_url(const std::string& url, bool& https, std::string& host, int& port) {
  https = url.compare(0, 8, "https://") == 0;
  const size_t start = https ? 8 : 7;
  size_t end = url.find_first_of("/:", start);
  host = url.substr(start, end == std::string::npos ? std::string::npos : end - start);
  port = https ? 443 : 80;
  if (end != std::string::npos && url[end] == ':') port = atoi(url.c_str() + end + 1);
}

bool internet_ok(const ServerCfg& server, bool devHttp, PinFailure* failure) {
  if (failure) *failure = PinFailure::None;
  bool https;
  std::string host;
  int port;
  split_url(server.url, https, host, port);
  if (https) {
    TlsClient c(server.pin, x509_crt_bundle_start, (size_t)(x509_crt_bundle_end - x509_crt_bundle_start));
    const bool ok = c.connect(host.c_str(), port, 8000);  // 인증서 검증 포함. 공용 Wi-Fi 로그인 화면이면 실패
    if (failure) *failure = c.pinFailure();
    c.stop();
    return ok;
  }
  if (!server.pin.empty()) {
    if (failure) *failure = PinFailure::Invalid;
    return false;
  }
  if (!devHttp) return false;
  WiFiClient c;
  const bool ok = c.connect(host.c_str(), port, 5000);
  c.stop();
  return ok;
}

static bool set_rtc_from_epoch(int64_t epochKst) { return rtc_hal::set(epoch_to_tm(epochKst)); }

bool sync_time(const ServerCfg& server, bool devHttp, std::string& source, bool (*shouldAbort)()) {
  configTzTime("KST-9", "pool.ntp.org", "time.google.com");
  struct tm ti;
  const uint32_t t0 = millis();
  while (millis() - t0 < 8000 && !(shouldAbort && shouldAbort())) {
    if (getLocalTime(&ti, 200)) {
      rtc_hal::set(Tm{ti.tm_year + 1900, ti.tm_mon + 1, ti.tm_mday, ti.tm_hour, ti.tm_min, ti.tm_sec});
      source = "ntp";
      return true;
    }
  }
  // NTP가 막힌 네트워크: 서버 응답의 Date 헤더로 보정
  bool https;
  std::string host;
  int port;
  split_url(server.url, https, host, port);
  if (!https && (!devHttp || !server.pin.empty())) return false;
  HTTPClient http;
  TlsClient sc(server.pin, x509_crt_bundle_start, (size_t)(x509_crt_bundle_end - x509_crt_bundle_start));
  WiFiClient pc;
  if (https) {
    http.begin(sc, server.url.c_str());
  } else {
    http.begin(pc, server.url.c_str());
  }
  const char* keys[] = {"Date"};
  http.collectHeaders(keys, 1);
  http.setTimeout(8000);
  const int code = http.sendRequest("HEAD");
  String d = http.header("Date");
  http.end();
  if (code <= 0 || d.length() < 25) return false;
  int day, year, h, m, s;
  char mon[4] = {0};
  if (sscanf(d.c_str(), "%*3s, %d %3s %d %d:%d:%d", &day, mon, &year, &h, &m, &s) != 6) return false;
  const char* names = "JanFebMarAprMayJunJulAugSepOctNovDec";
  int month = 0;
  for (int i = 0; i < 12; i++)
    if (strncmp(mon, names + i * 3, 3) == 0) month = i + 1;
  if (!month) return false;
  const int64_t kst = tm_to_epoch(Tm{year, month, day, h, m, s}) + 9 * 3600;  // GMT → 한국 표준시
  if (!set_rtc_from_epoch(kst)) return false;
  source = "http-date";
  return true;
}

void off() {
  WiFi.disconnect(true, false);
  WiFi.mode(WIFI_OFF);
}
}  // namespace net_hal
