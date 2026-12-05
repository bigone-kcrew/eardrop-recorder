#include "config.h"

#include <cstdio>

#include "upload_plan.h"

static void note(std::string& err, const std::string& msg) {
  if (!err.empty()) err += "; ";
  err += msg;
}

std::string pin_normalize(const std::string& s) {
  std::string o;
  for (char ch : s) {
    if (ch == ' ' || ch == ':') continue;
    if (ch >= 'A' && ch <= 'F') ch = (char)(ch - 'A' + 'a');
    if (!((ch >= '0' && ch <= '9') || (ch >= 'a' && ch <= 'f'))) return "";
    o += ch;
  }
  return o.size() == 64 ? o : "";
}

bool pin_valid(const std::string& s) { return !pin_normalize(s).empty(); }

static void check_server(ServerCfg& s, const char* name, bool devHttp, std::string& err) {
  if (s.url.empty() && s.token.empty()) return;  // 쓰지 않는 서버
  if (!s.pin.empty()) {
    const std::string normalized = pin_normalize(s.pin);
    if (normalized.empty()) note(err, std::string(name) + ": pin must be 64 hex chars (SHA-256), connection blocked");
    else s.pin = normalized;  // Keep malformed input nonempty so TLS cannot silently fall back to CA trust.
  }
  if (!url_allowed(s.url, devHttp)) {
    note(err, std::string(name) + ": https url required");
    s.url.clear();
  } else if (s.token.empty()) {
    note(err, std::string(name) + ": token missing");
    s.url.clear();
  }
}

void config_validate(Config& c, bool devHttp, std::string& err) {
  if (c.sampleRate != 16000 && c.sampleRate != 32000 && c.sampleRate != 48000) {
    note(err, "sample_rate must be 16000/32000/48000, using 16000");
    c.sampleRate = 16000;
  }
  if (c.micGainDb < 0 || c.micGainDb > 42 || c.micGainDb % 6 != 0) {
    note(err, "mic_gain_db must be a multiple of 6 in 0..42, using 36");
    c.micGainDb = 36;
  }
  if (c.keepDays < 0 || c.keepDays > 3650 || c.keepDaysMeeting < 0 || c.keepDaysMeeting > 3650) {
    note(err, "keep_days must be 0..3650, using 0 (off)");
    c.keepDays = c.keepDaysMeeting = 0;
  }
  if (c.playVolume < 10 || c.playVolume > 100) {
    note(err, "play_volume must be 10..100, using 70");
    c.playVolume = 70;
  }
  // 연결이 영원히 실패하는 Wi-Fi 값(이름 32바이트 초과, 비밀번호 8자 미만·63자 초과)은 버리고 사유를 남긴다
  for (size_t i = c.wifi.size(); i-- > 0;) {
    const auto& w = c.wifi[i];
    if (w.ssid.size() > 32 || (!w.pass.empty() && (w.pass.size() < 8 || w.pass.size() > 63))) {
      note(err, "wifi '" + w.ssid.substr(0, 20) + "': ssid up to 32 bytes, password 8..63 chars (or empty)");
      c.wifi.erase(c.wifi.begin() + i);
    }
  }
  if (c.deviceId.empty()) c.deviceId = "rec-device";
  check_server(c.personal, "personal", devHttp, err);
  check_server(c.meeting, "meeting", devHttp, err);
  c.uploadEnabled = !c.wifi.empty() && (!c.personal.url.empty() || !c.meeting.url.empty());
}

std::string json_escape(const std::string& s) {
  std::string o;
  for (unsigned char c : s) {
    if (c == '"') o += "\\\"";
    else if (c == '\\') o += "\\\\";
    else if (c < 0x20) {
      char b[8];
      snprintf(b, sizeof(b), "\\u%04x", c);
      o += b;
    } else {
      o += (char)c;
    }
  }
  return o;
}

static std::string q(const std::string& s) { return "\"" + json_escape(s) + "\""; }

std::string config_to_json(const Config& c) {
  std::string o = "{\"device_id\":" + q(c.deviceId) + ",\"wifi\":[";
  for (size_t i = 0; i < c.wifi.size(); i++) {
    if (i) o += ",";
    o += "{\"ssid\":" + q(c.wifi[i].ssid) + ",\"pass\":" + q(c.wifi[i].pass) + "}";
  }
  o += "],\"personal\":{\"url\":" + q(c.personal.url) + ",\"token\":" + q(c.personal.token) + ",\"pin\":" + q(c.personal.pin) + "}";
  o += ",\"meeting\":{\"url\":" + q(c.meeting.url) + ",\"token\":" + q(c.meeting.token) + ",\"pin\":" + q(c.meeting.pin) + "}";
  o += ",\"sample_rate\":" + std::to_string(c.sampleRate) + ",\"mic_gain_db\":" + std::to_string(c.micGainDb);
  o += std::string(",\"agc\":") + (c.agc ? "true" : "false");
  o += std::string(",\"dual_server_buttons\":") + (c.dualServerButtons ? "true" : "false");
  o += ",\"play_volume\":" + std::to_string(c.playVolume);
  o += ",\"keep_days\":" + std::to_string(c.keepDays) + ",\"keep_days_meeting\":" + std::to_string(c.keepDaysMeeting) + "}";
  return o;
}

static ServerCfg merge_server(const std::string& url, const std::string& token, const std::string& pin, const ServerCfg& old) {
  ServerCfg s;
  s.url = url;
  // 토큰 칸이 비면 같은 주소일 때만 기존 토큰을 유지한다(주소를 바꾸면 옛 토큰이 새 서버로 가지 않게). 주소를 지우면 설정 전체를 지움
  if (!url.empty()) {
    s.token = token.empty() && url == old.url ? old.token : token;
    s.pin = pin.empty() && url == old.url ? old.pin : pin;  // pin도 토큰과 같은 규칙
  }
  return s;
}

Config apply_form(const Config& cur, const SetupForm& f) {
  Config n = cur;
  n.wifi.clear();
  for (const auto& w : f.wifi) {
    if (w.ssid.empty()) continue;
    std::string pass = w.pass;
    if (pass.empty()) {
      for (const auto& c : cur.wifi)
        if (c.ssid == w.ssid) { pass = c.pass; break; }
    }
    n.wifi.push_back({w.ssid, pass});
  }
  n.personal = merge_server(f.personalUrl, f.personalToken, f.personalPin, cur.personal);
  n.meeting = merge_server(f.meetingUrl, f.meetingToken, f.meetingPin, cur.meeting);
  n.micGainDb = f.micGainDb;
  n.agc = f.agc;
  n.dualServerButtons = f.dualServerButtons;
  n.sampleRate = f.sampleRate;
  n.keepDays = f.keepDays;
  n.keepDaysMeeting = f.keepDaysMeeting;
  if (!f.deviceId.empty()) n.deviceId = f.deviceId;
  n.uploadEnabled = false;  // config_validate가 다시 채운다
  return n;
}

std::vector<WifiNet> wifi_from_form(const Config& cur, const std::vector<std::string>& removed, const std::string& picked, const std::string& typed,
                                    const std::string& pass) {
  std::vector<WifiNet> out;
  for (const auto& w : cur.wifi) {
    bool gone = false;
    for (const auto& r : removed) gone = gone || r == w.ssid;
    if (!gone) out.push_back({w.ssid, ""});
  }
  const std::string name = typed.empty() ? picked : typed;
  if (name.empty()) return out;
  for (auto& w : out)
    if (w.ssid == name) {
      w.pass = pass;
      return out;
    }
  if (out.size() < 5) out.push_back({name, pass});
  return out;
}

// Pairing is intentionally narrower than the manual form: one pinned HTTPS server only.
static bool pairing_url_ok(const std::string& url) {
  if (!url_allowed(url, false) || url.back() == '/') return false;
  for (unsigned char ch : url)
    if (ch <= 32 || ch >= 127 || ch == '?' || ch == '#' || ch == '@') return false;
  const size_t end = url.find('/', 8);
  const std::string authority = url.substr(8, end == std::string::npos ? std::string::npos : end - 8);
  const size_t colon = authority.find(':');
  const std::string host = authority.substr(0, colon);
  if (host.empty()) return false;
  for (unsigned char ch : host)
    if (!((ch >= 'a' && ch <= 'z') || (ch >= 'A' && ch <= 'Z') ||
          (ch >= '0' && ch <= '9') || ch == '-' || ch == '.')) return false;
  if (colon != std::string::npos) {
    unsigned port = 0;
    if (colon + 1 == authority.size()) return false;
    for (size_t i = colon + 1; i < authority.size(); ++i) {
      if (authority[i] < '0' || authority[i] > '9') return false;
      port = port * 10 + (authority[i] - '0');
      if (port > 65535) return false;
    }
    if (!port) return false;
  }
  return true;
}

bool apply_server_pairing(const Config& current, const std::string& mode, const ServerCfg& server, Config& out, std::string& err) {
  err.clear();
  if (mode != "personal" && mode != "meeting") err = "서버 용도를 확인해 주세요";
  else if (!pairing_url_ok(server.url)) err = "HTTPS 서버 주소를 확인해 주세요";
  else if (server.token.empty()) err = "새 업로드 토큰이 필요해요";
  else if (!pin_valid(server.pin)) err = "올바른 인증서 지문이 필요해요";
  for (unsigned char ch : server.token)
    if (ch <= 32 || ch >= 127) { err = "업로드 토큰 형식이 올바르지 않아요"; break; }
  if (!err.empty()) return false;
  Config candidate = current;
  ServerCfg selected = server;
  selected.pin = pin_normalize(server.pin);
  if (mode == "personal") candidate.personal = selected;
  else candidate.meeting = selected;
  // Validate all settings on a copy; never rewrite unrelated settings as a side effect.
  Config validated = candidate;
  std::string validationError;
  config_validate(validated, false, validationError);
  if (!validationError.empty()) { err = "기기 설정을 확인한 뒤 다시 연결해 주세요"; return false; }
  candidate.uploadEnabled = validated.uploadEnabled;
  out = candidate;
  return true;
}
