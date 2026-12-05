#include "setup_hal.h"

#include <Arduino.h>
#include <DNSServer.h>
#include <WebServer.h>
#include <WiFi.h>
#include <SD_MMC.h>
#include <Update.h>
#include <esp_random.h>

#include <string>

#include "../core/config.h"
#include "../core/setup_page.h"
#include "../core/sha256.h"
#include "../core/version.h"
#include "power_hal.h"
#include "storage_hal.h"

namespace setup_hal {
static const uint32_t kTimeoutMs = 5 * 60 * 1000;

// 웹으로 올리는 펌웨어: 받으면서 sha256을 계산하고, 사용자가 적은 값과 같을 때만 확정한다(틀리면 Update.abort)
struct FwUpload {
  bool begun = false, done = false;
  std::string err;
  size_t size = 0;
  Sha256 sha;
};

Result run(Config& cfg, bool devHttp, const std::function<void(const char*, const char*, const char*)>& showScreen,
           const std::function<bool()>& cancelRequested, const RecHooks* hooks) {
  const uint64_t mac = ESP.getEfuseMac();
  const std::string ssid = setup_ssid((uint32_t)((((mac >> 32) & 0xFF) << 8) | ((mac >> 40) & 0xFF)));  // MAC 끝 두 바이트
  // 임시 Wi-Fi를 켜기 전에 주변 Wi-Fi를 한 번 훑는다(켠 뒤에 훑으면 폰 연결이 흔들린다). 숨김 SSID는 빼고, 실패하면 빈 목록
  std::vector<WifiScanEntry> scan;
  WiFi.mode(WIFI_STA);
  const int found = WiFi.scanNetworks(false, false);
  for (int i = 0; i < found; i++) scan.push_back({WiFi.SSID(i).c_str(), (int)WiFi.RSSI(i), WiFi.encryptionType(i) != WIFI_AUTH_OPEN});
  WiFi.scanDelete();
  scan = wifi_scan_top(scan);
  WiFi.mode(WIFI_AP);  // 무선을 켠 뒤에 난수를 뽑는다(RF가 꺼져 있으면 의사난수일 수 있다)
  const std::string pass = setup_password(esp_random(), esp_random());  // 매번 새 비밀번호
  if (!WiFi.softAP(ssid.c_str(), pass.c_str())) {
    WiFi.mode(WIFI_OFF);
    return Result::Cancelled;
  }
  delay(100);
  String ip = WiFi.softAPIP().toString();
  showScreen(ssid.c_str(), pass.c_str(), ip.c_str());

  char tokBuf[20];
  snprintf(tokBuf, sizeof(tokBuf), "%08x%08x", (unsigned)esp_random(), (unsigned)esp_random());
  const std::string token = tokBuf;  // 이번 설정 세션 전용: 다른 사이트의 페이지가 몰래 POST하는 것을 막는다
  WebServer server(80);
  auto tokenOk = [&]() { return std::string(server.arg("t").c_str()) == token; };
  auto forbidden = [&]() { server.send(403, "text/plain; charset=utf-8", "이 설정 화면에서 보낸 요청이 아니에요. 페이지를 새로 열어 주세요"); };
  uint32_t t0 = millis();  // 요청이 올 때마다 다시 센다(입력하는 동안 끊기지 않게)
  bool saved = false;
  std::string message;
  auto arg = [&](const std::string& name) { return std::string(server.arg(name.c_str()).c_str()); };

  server.on("/", HTTP_GET, [&]() {
    t0 = millis();
    const std::string m = message;
    message.clear();  // 안내는 한 번만 보인다
    SetupStatus st;
    if (hooks && hooks->status) st = hooks->status();
    server.send(200, "text/html; charset=utf-8",
                setup_page_html(cfg, m, hooks && hooks->rows ? hooks->rows() : std::vector<RecRow>(), hooks && hooks->status ? &st : nullptr, token, scan).c_str());
  });
  server.on("/status", HTTP_GET, [&]() {
    t0 = millis();
    server.sendHeader("Cache-Control", "no-store");
    server.send(200, "application/json; charset=utf-8",
                setup_status_json(cfg.deviceId, FW_VERSION, power_hal::battery_mv(), token).c_str());
  });
  server.on("/server", HTTP_POST, [&]() {
    t0 = millis();
    auto error = [&](int code, const std::string& reason) {
      const std::string body = "{\"ok\":false,\"error\":\"" + json_escape(reason) + "\"}";
      server.send(code, "application/json; charset=utf-8", body.c_str());
    };
    if (!tokenOk()) { error(403, "설정 세션이 달라요. 다시 연결해 주세요"); return; }
    Config candidate;
    std::string err;
    if (!apply_server_pairing(cfg, arg("mode"), ServerCfg{arg("url"), arg("token"), arg("pin")}, candidate, err)) {
      error(400, err);
      return;
    }
    if (!storage_hal::write_text("/config.json", config_to_json(candidate))) {
      error(500, "SD카드에 저장하지 못했어요");
      return;
    }
    cfg = candidate;  // Only commit in-memory settings after SD reports success.
    saved = true;
    server.send(200, "application/json; charset=utf-8", "{\"ok\":true}");
  });
  server.on("/time", HTTP_POST, [&]() {  // 폰 시각(UTC 초)으로 기기 시계를 맞춘다
    t0 = millis();
    if (!tokenOk()) return forbidden();
    Tm kst;
    const long long utc = atoll(server.arg("plain").c_str());
    if (!phone_time_ok(utc, kst)) {
      server.send(200, "text/plain; charset=utf-8", "폰 시각이 이상해서 기기 시계를 맞추지 않았어요");
      return;
    }
    const bool ok = hooks && hooks->setClock && hooks->setClock(kst);
    char b[96];
    snprintf(b, sizeof(b), ok ? "기기 시계를 폰 시각으로 맞췄어요 (%04d-%02d-%02d %02d:%02d)" : "시계를 맞추지 못했어요", kst.year, kst.mon, kst.day, kst.hour, kst.min);
    server.send(200, "text/plain; charset=utf-8", b);
  });
  server.on("/log", HTTP_GET, [&]() {
    t0 = millis();
    server.send(200, "text/plain; charset=utf-8", hooks && hooks->log ? hooks->log().c_str() : "(기록 없음)");
  });
  server.on("/save", HTTP_POST, [&]() {
    t0 = millis();
    if (!tokenOk()) return forbidden();
    SetupForm f;
    std::vector<std::string> removed;  // 저장된 Wi-Fi 중 '삭제'에 체크한 이름들
    for (int i = 0; i < server.args(); i++)
      if (std::string(server.argName(i).c_str()) == "wd") removed.push_back(std::string(server.arg(i).c_str()));
    f.wifi = wifi_from_form(cfg, removed, arg("ns"), arg("nm"), arg("np"));
    f.personalUrl = arg("pu");
    f.personalToken = arg("pt");
    f.personalPin = arg("pp");
    f.meetingUrl = arg("mu");
    f.meetingToken = arg("mt");
    f.meetingPin = arg("mp");
    f.deviceId = arg("id");
    f.micGainDb = server.arg("gain").toInt();
    f.agc = server.hasArg("agc");
    f.dualServerButtons = !server.hasArg("buttons") ? cfg.dualServerButtons : arg("buttons") == "dual";
    f.keepDays = server.arg("kd").toInt();
    f.keepDaysMeeting = server.arg("kdm").toInt();
    f.sampleRate = (uint32_t)server.arg("rate").toInt();
    Config n = apply_form(cfg, f);
    std::string err;
    config_validate(n, devHttp, err);
    if (!err.empty()) {  // 고쳐 쓰지 않고 저장을 거부한다
      message = "저장하지 않았어요: " + err;
      server.send(200, "text/html; charset=utf-8", setup_page_html(n, message, {}, nullptr, token, scan).c_str());
      return;
    }
    if (!storage_hal::write_text("/config.json", config_to_json(n))) {
      message = "SD카드에 저장하지 못했어요";
      server.send(200, "text/html; charset=utf-8", setup_page_html(n, message, {}, nullptr, token, scan).c_str());
      return;
    }
    cfg = n;
    saved = true;
    server.send(200, "text/html; charset=utf-8", setup_done_html().c_str());
  });
  server.on("/delete", HTTP_POST, [&]() {
    t0 = millis();
    if (!tokenOk()) return forbidden();
    std::vector<std::string> ids;
    for (int i = 0; i < server.args(); i++)
      if (std::string(server.argName(i).c_str()) == "d") ids.push_back(std::string(server.arg(i).c_str()));
    const int n = hooks && hooks->remove ? hooks->remove(ids) : 0;
    message = ids.empty() ? "지울 녹음을 먼저 선택해 주세요" :
              n == 0 ? "녹음을 지우지 못했어요. 목록과 SD카드를 확인해 주세요" :
              n < (int)ids.size() ? std::to_string(n) + "개를 지웠지만 일부는 지우지 못했어요. 목록과 SD카드를 확인해 주세요" :
              std::to_string(n) + "개를 지웠어요";
    server.sendHeader("Location", "/#recordings");
    server.send(303, "text/plain", "");
  });
  server.on("/rec", HTTP_GET, [&]() {  // 녹음 받기(목록에 있는 것만)
    t0 = millis();
    const std::string path = hooks && hooks->resolve ? hooks->resolve(std::string(server.arg("f").c_str())) : "";
    File f = path.empty() ? File() : SD_MMC.open(path.c_str(), FILE_READ);
    if (!f) {
      server.send(404, "text/plain; charset=utf-8", "없는 녹음이에요");
      return;
    }
    const size_t slash = path.find_last_of('/');
    const std::string disp = "attachment; filename=\"" + path.substr(slash == std::string::npos ? 0 : slash + 1) + "\"";
    server.sendHeader("Content-Disposition", disp.c_str());
    server.streamFile(f, "audio/wav");
    f.close();
    t0 = millis();  // 큰 파일을 보내는 동안 흐른 시간은 세지 않는다
  });
  static FwUpload fw;
  fw = FwUpload();  // 이전 설정 세션의 결과가 남지 않게
  bool restartRequested = false;
  server.on("/fw", HTTP_POST, [&]() {
    t0 = millis();
    if (!tokenOk()) {  // 토큰이 틀리면 업로드 콜백에서 이미 막았다(Update도 시작하지 않음)
      fw = FwUpload();
      return forbidden();
    }
    if (fw.done) {
      server.send(200, "text/html; charset=utf-8",
                  "<!doctype html><meta charset=utf-8><meta name=viewport content=\"width=device-width,initial-scale=1\"><body style=\"font:18px sans-serif;margin:16px\"><h1>갱신했어요</h1><p>기기가 다시 시작합니다.</p></body>");
      restartRequested = true;
      return;
    }
    message = "펌웨어를 올리지 못했어요: " + (fw.err.empty() ? std::string("파일을 받지 못했어요") : fw.err);
    storage_hal::log_append("fw web failed: " + fw.err);
    server.sendHeader("Location", "/");
    server.send(303, "text/plain", "");
  }, [&]() {
    HTTPUpload& up = server.upload();
    t0 = millis();
    if (up.status == UPLOAD_FILE_START) {
      fw = FwUpload();
      if (!tokenOk()) fw.err = "잘못된 요청";
      else if (!fw_update_battery_ok(power_hal::battery_mv())) fw.err = "배터리가 부족하거나 전압을 확인할 수 없어요. 3.8V 이상에서 다시 해 주세요";
      else if (!Update.begin(UPDATE_SIZE_UNKNOWN)) fw.err = Update.errorString();
      else fw.begun = true;
    } else if (up.status == UPLOAD_FILE_WRITE) {
      if (fw.begun && fw.err.empty()) {
        fw.sha.update(up.buf, up.currentSize);
        fw.size += up.currentSize;
        if (Update.write(up.buf, up.currentSize) != up.currentSize) fw.err = Update.errorString();
      }
    } else if (up.status == UPLOAD_FILE_END) {
      if (fw.begun && fw.err.empty()) {
        fw.err = fw_upload_check(std::string(server.arg("sha").c_str()), fw.sha.hexFinal(), fw.size);
        if (fw.err.empty()) {
          if (Update.end(true)) {
            fw.done = true;
            storage_hal::log_append("fw web ok, size=" + std::to_string(fw.size));
          } else {
            fw.err = Update.errorString();
          }
        }
      }
      if (!fw.done && fw.begun) Update.abort();
    } else if (up.status == UPLOAD_FILE_ABORTED) {
      if (fw.begun) Update.abort();
    }
  });
  // 캡티브 포털: 폰이 인터넷 확인용으로 아무 주소나 열면(hotspot-detect.html, generate_204 등) 설정 화면으로 보낸다
  const std::string home = std::string("http://") + ip.c_str() + "/";
  server.onNotFound([&]() {
    server.sendHeader("Location", home.c_str());
    server.send(302, "text/plain", "");
  });
  server.begin();
  DNSServer dns;
  dns.start(53, "*", WiFi.softAPIP());  // 모든 이름을 이 기기로 돌린다(이 임시 Wi-Fi 안에서만)

  Result res = Result::Timeout;
  for (;;) {
    dns.processNextRequest();
    server.handleClient();
    if (saved) {
      delay(1500);  // 응답이 폰에 도착하도록
      res = Result::Saved;
      break;
    }
    if (cancelRequested && cancelRequested()) {
      res = Result::Cancelled;
      break;
    }
    if (restartRequested) {
      delay(1500);  // 응답이 폰에 도착하도록
      power_hal::restart();
    }
    if (millis() - t0 >= kTimeoutMs) break;
    delay(2);
  }
  dns.stop();
  server.stop();
  WiFi.softAPdisconnect(true);
  WiFi.mode(WIFI_OFF);
  return res;
}
}  // namespace setup_hal
