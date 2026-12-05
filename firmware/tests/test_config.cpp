#include <string>
#include "check.h"
#include "config.h"
#include "upload_plan.h"

static bool has(const std::string& s, const char* sub) { return s.find(sub) != std::string::npos; }

static Config good() {
  Config c;
  c.wifi = {{"home", "password1"}};
  c.personal = {"https://rec.example.com/ingest", "T1", ""};
  c.meeting = {"https://meeting.example.com/ingest", "T2", ""};
  c.deviceId = "rec-01";
  return c;
}

static void test_missing_config_defaults_record_only() {
  Config c;
  std::string err;
  config_validate(c, false, err);
  CHECK_EQ(c.sampleRate, 16000u);
  CHECK_EQ(c.micGainDb, 36);
  CHECK(c.agc);
  CHECK(!c.uploadEnabled);
  CHECK(!c.deviceId.empty());
}
static void test_button_mode_persists_and_legacy_defaults() {
  Config old;
  CHECK(old.dualServerButtons);
  SetupForm f;
  f.dualServerButtons = false;
  Config single = apply_form(old, f);
  CHECK(!single.dualServerButtons);
  CHECK(has(config_to_json(single), "\"dual_server_buttons\":false"));
  f.dualServerButtons = true;
  CHECK(apply_form(single, f).dualServerButtons);
}
static void test_good_config_enables_upload() {
  Config c = good();
  std::string err;
  config_validate(c, false, err);
  CHECK(c.uploadEnabled);
  CHECK(err.empty());
}
static void test_play_volume_defaults_and_clamps() {
  Config c;
  CHECK_EQ(c.playVolume, 70);
  std::string err;
  c.playVolume = 5;
  config_validate(c, false, err);
  CHECK_EQ(c.playVolume, 70);
  CHECK(err.find("play_volume") != std::string::npos);
  Config d;
  d.playVolume = 90;
  std::string e2;
  config_validate(d, false, e2);
  CHECK_EQ(d.playVolume, 90);
  CHECK(config_to_json(d).find("\"play_volume\":90") != std::string::npos);
}
static void test_keep_days_default_off_and_range() {
  Config c;
  CHECK_EQ(c.keepDays, 0);
  CHECK_EQ(c.keepDaysMeeting, 0);
  c.keepDays = -1;
  c.keepDaysMeeting = 4000;
  std::string err;
  config_validate(c, false, err);
  CHECK_EQ(c.keepDays, 0);
  CHECK_EQ(c.keepDaysMeeting, 0);
  CHECK(err.find("keep_days") != std::string::npos);
  Config d;
  d.keepDays = 30;
  d.keepDaysMeeting = 7;
  std::string e2;
  config_validate(d, false, e2);
  CHECK(e2.empty());
  const std::string j = config_to_json(d);
  CHECK(j.find("\"keep_days\":30") != std::string::npos);
  CHECK(j.find("\"keep_days_meeting\":7") != std::string::npos);
  SetupForm f;
  f.keepDays = 14;
  f.keepDaysMeeting = 3;
  CHECK_EQ(apply_form(d, f).keepDays, 14);
  CHECK_EQ(apply_form(d, f).keepDaysMeeting, 3);
}
static void test_rejects_bad_sample_rate() {
  Config c = good();
  c.sampleRate = 44100;
  std::string err;
  config_validate(c, false, err);
  CHECK_EQ(c.sampleRate, 16000u);
  CHECK(has(err, "sample_rate"));
  Config d = good();
  d.sampleRate = 48000;
  std::string e2;
  config_validate(d, false, e2);
  CHECK_EQ(d.sampleRate, 48000u);
}
static void test_mic_gain_must_be_multiple_of_6_0_to_42() {
  const int ok[] = {0, 6, 12, 18, 24, 30, 36, 42};
  for (int g : ok) {
    Config c = good();
    c.micGainDb = g;
    std::string err;
    config_validate(c, false, err);
    CHECK_EQ(c.micGainDb, g);
  }
  const int bad[] = {37, 48, -6, 5};
  for (int g : bad) {
    Config c = good();
    c.micGainDb = g;
    std::string err;
    config_validate(c, false, err);
    CHECK_EQ(c.micGainDb, 36);
    CHECK(has(err, "mic_gain"));
  }
}
static void test_http_rejected_unless_dev() {
  Config c = good();
  c.personal.url = "http://192.168.0.5:8080";
  c.meeting.url = "http://192.168.0.5:8080";
  std::string err;
  config_validate(c, false, err);
  CHECK(!c.uploadEnabled);
  CHECK(has(err, "https"));
  Config d = good();
  d.personal.url = "http://192.168.0.5:8080";
  d.meeting.url = "http://192.168.0.5:8080";
  std::string e2;
  config_validate(d, true, e2);
  CHECK(d.uploadEnabled);
}
static void test_one_bad_server_keeps_the_other() {
  Config c = good();
  c.meeting.token = "";
  std::string err;
  config_validate(c, false, err);
  CHECK(c.uploadEnabled);
  CHECK(c.meeting.url.empty());
  CHECK(!c.personal.url.empty());
  CHECK(has(err, "meeting"));
}
static void test_no_wifi_disables_upload() {
  Config c = good();
  c.wifi.clear();
  std::string err;
  config_validate(c, false, err);
  CHECK(!c.uploadEnabled);
}
static void test_url_allowed() {
  CHECK(url_allowed("https://a.example/x", false));
  CHECK(!url_allowed("http://a.example", false));
  CHECK(url_allowed("http://a.example", true));
  CHECK(!url_allowed("ftp://a.example", true));
  CHECK(!url_allowed("", true));
  CHECK(!url_allowed("https://", false));
}

static void test_json_escape() {
  CHECK_EQ(json_escape("a\"b\\c\nd"), std::string("a\\\"b\\\\c\\u000ad"));
  CHECK_EQ(json_escape("한글"), std::string("한글"));
}
static void test_config_to_json_exact() {
  Config c;
  c.deviceId = "rec-01";
  c.wifi = {{"home", "pw"}, {"phone", ""}};
  c.personal = {"https://a/x", "T1", ""};
  c.meeting = {"https://b/y", "T2", ""};
  c.sampleRate = 32000;
  c.micGainDb = 42;
  c.agc = false;
  const std::string want =
      "{\"device_id\":\"rec-01\",\"wifi\":[{\"ssid\":\"home\",\"pass\":\"pw\"},{\"ssid\":\"phone\",\"pass\":\"\"}],"
      "\"personal\":{\"url\":\"https://a/x\",\"token\":\"T1\",\"pin\":\"\"},\"meeting\":{\"url\":\"https://b/y\",\"token\":\"T2\",\"pin\":\"\"},"
      "\"sample_rate\":32000,\"mic_gain_db\":42,\"agc\":false,\"dual_server_buttons\":true,\"play_volume\":70,\"keep_days\":0,\"keep_days_meeting\":0}";
  CHECK_EQ(config_to_json(c), want);
}
static Config current_cfg() {
  Config c;
  c.deviceId = "rec-01";
  c.wifi = {{"home", "pw"}, {"phone", "pp"}};
  c.personal = {"https://a/x", "T1", ""};
  c.meeting = {"https://b/y", "T2", ""};
  return c;
}
static void test_apply_form_keeps_password_when_blank() {
  SetupForm f;
  f.wifi = {{"home", ""}, {"cafe", ""}, {"", "ignored"}, {"phone", "new"}};
  f.personalUrl = "https://a/x"; f.meetingUrl = "https://b/y";
  Config n = apply_form(current_cfg(), f);
  CHECK_EQ(n.wifi.size(), (size_t)3);                 // 이름이 빈 칸은 삭제
  CHECK(n.wifi[0].ssid == "home" && n.wifi[0].pass == "pw");      // 비밀번호 유지
  CHECK(n.wifi[1].ssid == "cafe" && n.wifi[1].pass == "");        // 새 이름 + 빈 비밀번호 = 비밀번호 없는 네트워크
  CHECK(n.wifi[2].ssid == "phone" && n.wifi[2].pass == "new");    // 새 비밀번호로 변경
}
static void test_wifi_form_pick_from_list_appends() {  // 목록에서 고른 Wi-Fi를 맨 뒤에 붙이고, 저장된 것은 비밀번호를 그대로 둔다
  SetupForm f;
  f.wifi = wifi_from_form(current_cfg(), {}, "cafe", "", "cafepass1");
  f.personalUrl = "https://a/x"; f.meetingUrl = "https://b/y";
  Config n = apply_form(current_cfg(), f);
  CHECK_EQ(n.wifi.size(), (size_t)3);
  CHECK(n.wifi[0].ssid == "home" && n.wifi[0].pass == "pw");
  CHECK(n.wifi[1].ssid == "phone" && n.wifi[1].pass == "pp");
  CHECK(n.wifi[2].ssid == "cafe" && n.wifi[2].pass == "cafepass1");
}
static void test_wifi_form_typed_name_wins_over_pick() {
  auto w = wifi_from_form(current_cfg(), {}, "cafe", "office", "officepw1");
  CHECK_EQ(w.size(), (size_t)3);
  CHECK(w[2].ssid == "office" && w[2].pass == "officepw1");
}
static void test_wifi_form_delete_removes_and_keeps_order() {
  Config c = current_cfg();
  c.wifi.push_back({"cafe", "cafepw12"});
  SetupForm f;
  f.wifi = wifi_from_form(c, {"phone"}, "", "", "");
  Config n = apply_form(c, f);
  CHECK_EQ(n.wifi.size(), (size_t)2);
  CHECK(n.wifi[0].ssid == "home" && n.wifi[0].pass == "pw");
  CHECK(n.wifi[1].ssid == "cafe" && n.wifi[1].pass == "cafepw12");
}
static void test_wifi_form_existing_name_blank_pass_keeps_old() {  // 이미 저장된 이름을 다시 고르면: 빈 비밀번호 = 기존 유지, 새 비밀번호 = 교체(중복 없이)
  SetupForm f;
  f.wifi = wifi_from_form(current_cfg(), {}, "home", "", "");
  Config n = apply_form(current_cfg(), f);
  CHECK_EQ(n.wifi.size(), (size_t)2);
  CHECK(n.wifi[0].ssid == "home" && n.wifi[0].pass == "pw");
  f.wifi = wifi_from_form(current_cfg(), {}, "", "phone", "newpass12");
  n = apply_form(current_cfg(), f);
  CHECK_EQ(n.wifi.size(), (size_t)2);
  CHECK(n.wifi[1].ssid == "phone" && n.wifi[1].pass == "newpass12");
}
static void test_wifi_form_nothing_chosen_changes_nothing_and_caps_at_5() {
  CHECK_EQ(wifi_from_form(current_cfg(), {}, "", "", "ignored").size(), (size_t)2);  // 이름 없이 비밀번호만 = 추가 안 함
  Config c;
  for (int i = 0; i < 5; i++) c.wifi.push_back({"n" + std::to_string(i), "password"});
  CHECK_EQ(wifi_from_form(c, {}, "extra", "", "password").size(), (size_t)5);   // 최대 5개
  auto w = wifi_from_form(c, {"n0"}, "extra", "", "password");                 // 하나 지우면 들어간다
  CHECK_EQ(w.size(), (size_t)5);
  CHECK(w[4].ssid == "extra");
}
static void test_apply_form_token_rules() {
  SetupForm f;
  f.personalUrl = "https://a/x"; f.personalToken = "";     // 같은 주소에서 토큰 칸이 비면 기존 토큰 유지
  f.meetingUrl = "";           f.meetingToken = "x";       // 주소를 지우면 서버 설정 전체를 지운다
  Config n = apply_form(current_cfg(), f);
  CHECK(n.personal.url == "https://a/x" && n.personal.token == "T1");
  CHECK(n.meeting.url.empty() && n.meeting.token.empty());
  SetupForm g;
  g.personalUrl = "https://a/x"; g.personalToken = "T9";
  g.meetingUrl = "https://b/y";
  Config m = apply_form(current_cfg(), g);
  CHECK(m.personal.token == "T9");
  CHECK(m.meeting.token == "T2");
}
static void test_apply_form_new_host_does_not_inherit_old_token() {  // 주소만 바꾸면 옛 토큰이 새 서버로 가지 않는다
  SetupForm f;
  f.personalUrl = "https://evil.example/x"; f.personalToken = "";
  f.meetingUrl = "https://b/y";
  Config n = apply_form(current_cfg(), f);
  CHECK(n.personal.token.empty());
  std::string err;
  config_validate(n, false, err);
  CHECK(n.personal.url.empty());  // 토큰이 없으므로 이 서버는 쓰지 않는다
  CHECK(err.find("token missing") != std::string::npos);
}
static const char* kPinHex = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
static void test_pin_normalizes_colons_and_case() {
  const std::string colons = "01:23:45:67:89:AB:CD:EF:01:23:45:67:89:AB:CD:EF:01:23:45:67:89:AB:CD:EF:01:23:45:67:89:AB:CD:EF";
  CHECK(pin_valid(colons));
  CHECK_EQ(pin_normalize(colons), std::string(kPinHex));
  CHECK_EQ(pin_normalize(std::string(" ") + kPinHex + " "), std::string(kPinHex));
  CHECK(pin_valid(kPinHex));
}
static void test_pin_invalid_rejected_with_error() {
  CHECK(!pin_valid("abc"));
  CHECK(!pin_valid(std::string(63, 'a')));
  CHECK(!pin_valid(std::string(63, 'a') + "g"));
  CHECK(pin_normalize("abc").empty());
  Config c = current_cfg();
  c.wifi = {{"home", "pw"}};
  c.personal.pin = "xyz";
  c.meeting.pin = kPinHex;
  std::string err;
  config_validate(c, false, err);
  CHECK_EQ(c.personal.pin, "xyz");  // Invalid input remains blocked, never CA fallback.
  CHECK(err.find("personal: pin") != std::string::npos);
  CHECK_EQ(c.meeting.pin, std::string(kPinHex));
  CHECK(err.find("meeting") == std::string::npos);
}
static void test_pin_roundtrip_in_config_json() {
  Config c = current_cfg();
  c.personal.pin = kPinHex;
  const std::string j = config_to_json(c);
  CHECK(j.find(std::string("\"personal\":{\"url\":\"https://a/x\",\"token\":\"T1\",\"pin\":\"") + kPinHex + "\"}") != std::string::npos);
  CHECK(j.find("\"meeting\":{\"url\":\"https://b/y\",\"token\":\"T2\",\"pin\":\"\"}") != std::string::npos);
}
static void test_setup_form_keeps_old_pin_when_blank() {
  Config cur = current_cfg();
  cur.personal.pin = kPinHex;
  cur.meeting.pin = kPinHex;
  SetupForm f;
  f.personalUrl = "https://a/x"; f.personalPin = "";
  f.meetingUrl = "https://other/y"; f.meetingToken = "T3"; f.meetingPin = "";  // 주소가 바뀌면 옛 pin을 잇지 않는다
  Config n = apply_form(cur, f);
  CHECK_EQ(n.personal.pin, std::string(kPinHex));
  CHECK(n.meeting.pin.empty());
  SetupForm g;
  g.personalUrl = "https://a/x"; g.personalPin = std::string(64, 'B');
  g.meetingUrl = "https://b/y";
  Config m = apply_form(cur, g);
  CHECK_EQ(m.personal.pin, std::string(64, 'B'));  // 정규화는 config_validate가 한다
  CHECK_EQ(m.meeting.pin, std::string(kPinHex));
  std::string err;
  m.wifi = {{"home", "pw"}};
  config_validate(m, false, err);
  CHECK_EQ(m.personal.pin, std::string(64, 'b'));
}
static void test_url_with_port_allowed() {
  CHECK(url_allowed("https://example.com:8443/recorder", false));
  CHECK(url_allowed("https://192.168.0.5:8443", false));
  CHECK(!url_allowed("http://example.com:8080", false));
}
static void test_wifi_credentials_length_rules() {  // 연결이 영원히 실패하는 값은 저장 때 걸러 사유를 보인다
  Config c;
  c.wifi = {{std::string(33, 'a'), "12345678"}, {"ok", "1234567"}, {"ok2", std::string(64, 'p')}, {"open", ""}, {"good", "12345678"}};
  std::string err;
  config_validate(c, false, err);
  CHECK_EQ(c.wifi.size(), (size_t)2);  // 비밀번호 없는 열린 망과 정상 망만 남는다
  CHECK(c.wifi[0].ssid == "open" && c.wifi[1].ssid == "good");
  CHECK(err.find("wifi") != std::string::npos);
}
static void test_apply_form_numbers_and_device_id() {
  SetupForm f;
  f.personalUrl = "https://a/x"; f.meetingUrl = "https://b/y";
  f.micGainDb = 42; f.agc = false; f.sampleRate = 48000; f.deviceId = "";
  Config n = apply_form(current_cfg(), f);
  CHECK_EQ(n.micGainDb, 42);
  CHECK(!n.agc);
  CHECK_EQ(n.sampleRate, 48000u);
  CHECK_EQ(n.deviceId, std::string("rec-01"));  // 빈 값이면 기존 이름 유지
  f.deviceId = "rec-02";
  CHECK_EQ(apply_form(current_cfg(), f).deviceId, std::string("rec-02"));
}
static void test_form_result_is_validated_like_config() {
  SetupForm f;
  f.wifi = {{"home", "pw"}};
  f.personalUrl = "http://192.168.0.5"; f.personalToken = "T";
  Config n = apply_form(current_cfg(), f);
  std::string err;
  config_validate(n, false, err);
  CHECK(err.find("https") != std::string::npos);
}

static const uint64_t MB4 = 4ull * 1024 * 1024;

static void test_chunks_115mb() {
  const uint64_t total = 115ull * 1024 * 1024 + 123;
  uint64_t off = 0, sum = 0, last = 0;
  int count = 0;
  for (;;) {
    Chunk c = next_chunk(total, off);
    if (c.len == 0) break;
    CHECK_EQ(c.offset, off);
    off += c.len;
    sum += c.len;
    last = c.len;
    count++;
  }
  CHECK_EQ(count, 29);
  CHECK_EQ(sum, total);
  CHECK_EQ(last, (uint32_t)(total - 28 * MB4));
}
static void test_resume_from_server_offset() {
  Chunk c = next_chunk(115ull * 1024 * 1024, 8ull * 1024 * 1024);
  CHECK_EQ(c.offset, 8ull * 1024 * 1024);
  CHECK_EQ(c.len, (uint32_t)MB4);
}
static void test_chunk_under_10mb_always() {
  Chunk c = next_chunk(100ull * 1024 * 1024, 0, 50u * 1024 * 1024);
  CHECK(c.len < 10u * 1024 * 1024);
  CHECK(c.len > 0);
}
static void test_done_when_offset_equals_total() {
  CHECK_EQ(next_chunk(1000, 1000).len, 0u);
  CHECK_EQ(next_chunk(1000, 2000).len, 0u);
  CHECK_EQ(next_chunk(0, 0).len, 0u);
}
static void test_retry_delay_backoff_caps_at_300s() {
  CHECK_EQ(retry_delay_ms(0), 2000u);
  CHECK_EQ(retry_delay_ms(1), 4000u);
  CHECK_EQ(retry_delay_ms(2), 8000u);
  CHECK_EQ(retry_delay_ms(7), 256000u);
  CHECK_EQ(retry_delay_ms(8), 300000u);
  CHECK_EQ(retry_delay_ms(50), 300000u);
  CHECK_EQ(retry_delay_ms(-3), 2000u);
}

int main() {
  test_json_escape();
  test_config_to_json_exact();
  test_apply_form_keeps_password_when_blank();
  test_apply_form_token_rules();
  test_wifi_form_pick_from_list_appends();
  test_wifi_form_typed_name_wins_over_pick();
  test_wifi_form_delete_removes_and_keeps_order();
  test_wifi_form_existing_name_blank_pass_keeps_old();
  test_wifi_form_nothing_chosen_changes_nothing_and_caps_at_5();
  test_apply_form_new_host_does_not_inherit_old_token();
  test_wifi_credentials_length_rules();
  test_apply_form_numbers_and_device_id();
  test_form_result_is_validated_like_config();
  test_missing_config_defaults_record_only();
  test_button_mode_persists_and_legacy_defaults();
  test_good_config_enables_upload();
  test_play_volume_defaults_and_clamps();
  test_keep_days_default_off_and_range();
  test_rejects_bad_sample_rate();
  test_mic_gain_must_be_multiple_of_6_0_to_42();
  test_http_rejected_unless_dev();
  test_one_bad_server_keeps_the_other();
  test_no_wifi_disables_upload();
  test_url_allowed();
  test_pin_normalizes_colons_and_case();
  test_pin_invalid_rejected_with_error();
  test_pin_roundtrip_in_config_json();
  test_setup_form_keeps_old_pin_when_blank();
  test_url_with_port_allowed();
  test_chunks_115mb();
  test_resume_from_server_offset();
  test_chunk_under_10mb_always();
  test_done_when_offset_equals_total();
  test_retry_delay_backoff_caps_at_300s();
  return g_failures ? 1 : 0;
}
