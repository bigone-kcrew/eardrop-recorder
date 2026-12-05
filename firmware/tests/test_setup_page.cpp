#include <string>
#include <vector>
#include "check.h"
#include "config.h"
#include "setup_page.h"
#include "meta.h"

static bool has(const std::string& s, const char* sub) { return s.find(sub) != std::string::npos; }

static Config cfg() {
  Config c;
  c.deviceId = "rec-01";
  c.wifi = {{"home", "secretpw"}, {"<script>x</script>", "pw2"}};
  c.personal = {"https://a/x", "T1secret", ""};
  c.meeting = {"https://b/y", "T2secret", ""};
  c.sampleRate = 32000;
  c.micGainDb = 42;
  c.agc = true;
  return c;
}

static void test_page_has_form_and_fields() {
  const std::string h = setup_page_html(cfg(), "");
  CHECK(has(h, "charset=utf-8"));
  CHECK(has(h, "action=\"/save\""));
  CHECK(has(h, "method=\"post\""));
  CHECK(has(h, "name=\"ns\""));   // 주변 Wi-Fi 고르기
  CHECK(has(h, "name=\"nm\""));   // 직접 입력
  CHECK(has(h, "name=\"np\" type=\"password\""));
  CHECK(!has(h, "name=\"w0s\""));  // 예전 5칸 입력은 없다
  CHECK(has(h, "name=\"pu\""));
  CHECK(has(h, "name=\"pt\""));
  CHECK(has(h, "name=\"mu\""));
  CHECK(has(h, "name=\"mt\""));
  CHECK(has(h, "name=\"gain\""));
  CHECK(has(h, "name=\"rate\""));
  CHECK(has(h, "name=\"agc\""));
  CHECK(has(h, "name=\"id\""));
}
static void test_page_saved_wifi_names_only_with_delete() {
  const std::string h = setup_page_html(cfg(), "");
  CHECK(has(h, "name=\"wd\" value=\"home\""));  // 저장된 Wi-Fi마다 삭제 체크
  CHECK(has(h, "삭제"));
  CHECK(has(h, "<b>home</b>"));
  CHECK(!has(h, "secretpw"));
  CHECK(!has(h, "pw2"));
  CHECK(h.find("value=\"home\"") < h.find("value=\"&lt;script&gt;x&lt;/script&gt;\""));  // 순서 유지
}
static void test_page_prefills_ssid_but_never_passwords_or_tokens() {
  const std::string h = setup_page_html(cfg(), "");
  CHECK(has(h, "name=\"pu\" value=\"https://a/x\""));
  CHECK(!has(h, "secretpw"));
  CHECK(!has(h, "pw2"));
  CHECK(!has(h, "T1secret"));
  CHECK(!has(h, "T2secret"));
}
static std::vector<WifiScanEntry> scan_raw() {
  return {{"weak", -88, true}, {"strong", -40, true}, {"", -30, true}, {"mid", -65, false}, {"strong", -70, false}};
}
static void test_scan_top_sorts_dedups_and_caps() {
  auto t = wifi_scan_top(scan_raw());
  CHECK_EQ(t.size(), (size_t)3);  // 숨김(빈 이름) 빠짐, 같은 이름은 하나
  CHECK_EQ(t[0].ssid, std::string("strong"));
  CHECK_EQ(t[0].rssi, -40);
  CHECK(t[0].secured);
  CHECK_EQ(t[1].ssid, std::string("mid"));
  CHECK_EQ(t[2].ssid, std::string("weak"));
  std::vector<WifiScanEntry> many;
  for (int i = 0; i < 20; i++) many.push_back({"net" + std::to_string(i), -90 + i, true});
  auto m = wifi_scan_top(many);
  CHECK_EQ(m.size(), (size_t)12);
  CHECK_EQ(m[0].ssid, std::string("net19"));
}
static void test_page_lists_scanned_networks_by_signal() {
  const std::string h = setup_page_html(cfg(), "", {}, nullptr, "", scan_raw());
  const size_t s = h.find("<option value=\"strong\""), m = h.find("<option value=\"mid\""), w = h.find("<option value=\"weak\"");
  CHECK(s != std::string::npos && m != std::string::npos && w != std::string::npos);
  CHECK(s < m && m < w);
  CHECK(h.find("<option value=\"strong\"", s + 1) == std::string::npos);  // 중복 없음
  CHECK(has(h, "strong (신호 강함, 잠금)"));
  CHECK(has(h, "mid (신호 보통)"));
  CHECK(has(h, "weak (신호 약함, 잠금)"));
  CHECK(has(h, "목록에 없음(직접 입력)"));
  CHECK(has(h, "직접 입력(목록에 없을 때)"));
  CHECK(has(h, "비밀번호"));
  CHECK(!has(h, "Wi‑Fi를 찾지 못했어요"));
  std::vector<WifiScanEntry> many;
  for (int i = 0; i < 20; i++) many.push_back({"net" + std::to_string(i), -90 + i, true});
  const std::string hm = setup_page_html(cfg(), "", {}, nullptr, "", many);
  CHECK(has(hm, "value=\"net8\""));
  CHECK(!has(hm, "value=\"net7\""));  // 12개까지
}
static void test_page_escapes_malicious_scanned_ssid() {
  const std::string evil = "\"><script>alert(1)</script>";
  const std::string h = setup_page_html(cfg(), "", {}, nullptr, "", {{evil, -50, true}});
  CHECK(!has(h, "<script>alert(1)"));
  CHECK(!has(h, "value=\"\"><script>"));  // 속성 밖으로 빠져나가지 않는다
  CHECK(has(h, "value=\"&quot;&gt;&lt;script&gt;alert(1)&lt;/script&gt;\""));
}
static void test_page_scan_empty_keeps_manual_input() {
  const std::string h = setup_page_html(cfg(), "");
  CHECK(has(h, "Wi‑Fi를 찾지 못했어요. 직접 입력해 주세요."));
  CHECK(has(h, "name=\"nm\""));
}
static void test_page_hides_add_form_when_five_saved() {
  Config c = cfg();
  c.wifi = {{"a", "pw"}, {"b", "pw"}, {"c", "pw"}, {"d", "pw"}, {"e", "pw"}};
  const std::string h = setup_page_html(c, "", {}, nullptr, "", scan_raw());
  CHECK(!has(h, "name=\"ns\""));
  CHECK(!has(h, "name=\"nm\""));
  CHECK(!has(h, "name=\"np\""));
  CHECK(has(h, "최대 5개"));
  CHECK(has(h, "name=\"wd\" value=\"e\""));
}
static void test_page_step_cards_and_temp_ap_notice() {
  const std::string h = setup_page_html(cfg(), "");
  CHECK(has(h, "이 기기가 쓸 Wi‑Fi"));
  CHECK(has(h, "녹음을 보낼 서버"));
  CHECK(has(h, "③"));
  CHECK(has(h, "지금 연결된 EARDROP-XXXX는 설정용 임시 Wi‑Fi예요. 아래에는 집·사무실 Wi‑Fi를 넣으세요."));
  CHECK(has(h, "기기는 2.4GHz만 볼 수 있어요"));
  CHECK(has(h, "호환성 극대화"));
  CHECK(h.find("설정용 임시 Wi‑Fi") < h.find("이 기기가 쓸 Wi‑Fi"));
  CHECK(h.find("이 기기가 쓸 Wi‑Fi") < h.find("녹음을 보낼 서버"));
}
static void test_setup_page_shows_only_pin_tail() {
  Config c = cfg();
  c.personal.pin = "0123456789abcdef0123456789abcdef0123456789abcdef01234567deadbeef";
  const std::string h = setup_page_html(c, "");
  CHECK(has(h, "name=\"pp\""));
  CHECK(has(h, "name=\"mp\""));
  CHECK(has(h, "deadbeef"));
  CHECK(!has(h, "89abcdef0123456789abcdef01234567deadbeef"));
  CHECK(!has(h, "0123456789abcdef0123456789abcdef"));
}
static void test_page_escapes_html() {
  const std::string h = setup_page_html(cfg(), "");
  CHECK(has(h, "&lt;script&gt;x&lt;/script&gt;"));
  CHECK(!has(h, "<script>x</script>"));  // 입력값은 스크립트로 살아나지 않는다(페이지 자체의 시각 맞추기 스크립트는 따로 있다)
  const std::string m = setup_page_html(cfg(), "bad <b>input</b>");
  CHECK(has(m, "bad &lt;b&gt;input&lt;/b&gt;"));
  CHECK_EQ(html_escape("a&b\"c'<d>"), std::string("a&amp;b&quot;c&#39;&lt;d&gt;"));
}
static void test_page_selected_values() {
  const std::string h = setup_page_html(cfg(), "");
  CHECK(has(h, "<option value=\"42\" selected>"));
  CHECK(!has(h, "<option value=\"36\" selected>"));
  CHECK(has(h, "<option value=\"32000\" selected>"));
  CHECK(has(h, "name=\"agc\" value=\"on\" checked"));
  Config c = cfg();
  c.agc = false;
  CHECK(!has(setup_page_html(c, ""), "value=\"on\" checked"));
}
static void test_page_lists_recordings_with_delete_form() {  // 설정 페이지에서 녹음을 골라 지운다
  std::vector<RecRow> rows = {{"/rec/2026/12/a-p.wav", "12/04 09:10 · 개인 · 41:08", true, false},
                              {"/rec/2026/12/b-m.wav", "12/04 08:00 · 회의 · 1:02:00", false, false},
                              {"/rec/2026/12/c-p.wav", "12/03 <b>x</b>", false, true}};
  const std::string h = setup_page_html(cfg(), "", rows);
  CHECK(has(h, "action=\"/delete\""));
  CHECK(has(h, "name=\"d\" value=\"/rec/2026/12/a-p.wav\""));
  CHECK(has(h, "전송 완료"));
  CHECK(has(h, "전송 안 됨"));  // 지우면 서버에도 없는 녹음임을 알린다
  CHECK(has(h, "충돌"));
  CHECK(!has(h, "<b>x</b>"));    // 이스케이프
  CHECK(has(h, "id=\"recordings\""));
  CHECK(has(h, "<summary>선택한 녹음 지우기</summary>"));
  CHECK(has(h, "정말 지우기"));
  CHECK(!has(h, "return confirm('선택한 녹음"));  // 캡티브 브라우저의 대화상자 없이 확인
  CHECK(!has(setup_page_html(cfg(), ""), "action=\"/delete\""));  // 녹음이 없으면 삭제 칸도 없다
}
static void test_delete_ids_only_accept_known_recordings() {  // 요청한 경로가 실제 목록에 있는 것만 지운다(경로 조작 차단)
  const std::vector<std::string> known = {"/rec/2026/12/a-p.wav", "/rec/2026/12/b-m.wav"};
  const auto ok = validate_delete_ids({"/rec/2026/12/b-m.wav", "/../config.json", "/rec/2026/12/zzz.wav", "/rec/2026/12/b-m.wav"}, known);
  CHECK_EQ((int)ok.size(), 1);
  CHECK_EQ(ok[0], std::string("/rec/2026/12/b-m.wav"));
  CHECK(validate_delete_ids({}, known).empty());
}
static void test_page_shows_status_block_escaped() {
  SetupStatus st;
  st.fw = "0.9.1"; st.deviceId = "rec-<01>"; st.battery = "4,010mV (78%)"; st.sd = "SD 14.7GB"; st.pending = "2건";
  st.cfgErr = "personal: token missing"; st.nowText = "2026-12-04 09:35";
  const std::string h = setup_page_html(cfg(), "", {}, &st);
  CHECK(has(h, "0.9.1"));
  CHECK(has(h, "rec-&lt;01&gt;"));
  CHECK(has(h, "4,010mV (78%)"));
  CHECK(has(h, "token missing"));
  CHECK(has(h, "href=\"/log\""));
  CHECK(!has(setup_page_html(cfg(), ""), "href=\"/log\""));  // 상태를 안 주면 상태 칸도 없다
}
static void test_page_has_manual_and_time_sync() {
  const std::string h = setup_page_html(cfg(), "");
  CHECK(has(h, "<details"));
  CHECK(has(h, "BOOT"));
  CHECK(has(h, "PWR"));
  CHECK(has(h, "마커"));
  CHECK(has(h, "충돌"));
  CHECK(has(h, "전송 완료"));
  CHECK(has(h, "fetch('/time'"));  // 폰 시각으로 시계 맞추기
  CHECK(has(h, "Date.now()"));
}
static void test_phone_time_to_kst() {
  Tm t;
  CHECK(phone_time_ok(1796376900, t));  // 2026-12-04 09:35:00 UTC → 18:35 KST
  CHECK_EQ(t.year, 2026);
  CHECK_EQ(t.mon, 12);
  CHECK_EQ(t.day, 4);
  CHECK_EQ(t.hour, 18);
  CHECK(!phone_time_ok(0, t));
  CHECK(!phone_time_ok(-5, t));
  CHECK(!phone_time_ok(4102444800LL * 2, t));  // 말도 안 되게 먼 미래
}
static void test_url_encode() {
  CHECK_EQ(url_encode("/rec/2026/12/a b.wav"), std::string("%2Frec%2F2026%2F12%2Fa%20b.wav"));
  CHECK_EQ(url_encode("AZaz09-_.~"), std::string("AZaz09-_.~"));
  CHECK_EQ(url_encode("한"), std::string("%ED%95%9C"));
}
static void test_rows_have_download_links() {
  std::vector<RecRow> rows = {{"/rec/2026/12/a-p.wav", "12/04 09:10", true, false}};
  const std::string h = setup_page_html(cfg(), "", rows);
  CHECK(has(h, "href=\"/rec?f=%2Frec%2F2026%2F12%2Fa-p.wav\""));
  CHECK(has(h, "받기"));
}
static void test_page_has_firmware_upload_form() {
  const std::string h = setup_page_html(cfg(), "");
  CHECK(has(h, "action=\"/fw\""));
  CHECK(has(h, "enctype=\"multipart/form-data\""));
  CHECK(has(h, "name=\"sha\""));
  CHECK(has(h, "type=\"file\""));
  CHECK(has(h, "sha256sum"));  // 해시를 어떻게 얻는지 안내
}
static void test_page_has_keep_days_inputs() {
  Config c = cfg();
  c.keepDays = 30;
  c.keepDaysMeeting = 7;
  const std::string h = setup_page_html(c, "");
  CHECK(has(h, "name=\"kd\" type=\"number\""));
  CHECK(has(h, "name=\"kdm\""));
  CHECK(has(h, "value=\"30\""));
  CHECK(has(h, "value=\"7\""));
}
static void test_normalize_sha256_file_formats() {  // PowerShell(대문자)·sha256sum("해시  파일이름")·BOM·개행을 모두 받는다
  const std::string h(64, 'A');
  const std::string want(64, 'a');
  CHECK_EQ(normalize_sha256(h), want);
  CHECK_EQ(normalize_sha256(want + "  firmware.bin\n"), want);
  CHECK_EQ(normalize_sha256("\xEF\xBB\xBF" + want + "\r\n"), want);
  CHECK_EQ(normalize_sha256("  " + want + " "), want);
  CHECK_EQ(normalize_sha256("zz"), std::string(""));
  CHECK_EQ(normalize_sha256(""), std::string(""));
}
static void test_forms_carry_session_token() {  // 다른 사이트의 페이지가 대신 POST하지 못하게 폼마다 세션 토큰
  std::vector<RecRow> rows = {{"/rec/a-p.wav", "x", true, false}};
  const std::string h = setup_page_html(cfg(), "", rows, nullptr, "tok123");
  CHECK(has(h, "name=\"t\" value=\"tok123\""));          // /save, /delete 폼의 숨은 칸
  CHECK(has(h, "action=\"/fw?t=tok123\""));              // 업로드는 쿼리로(업로드 콜백에서도 읽힘)
  CHECK(has(h, "fetch('/time?t=tok123'"));
  CHECK(!has(setup_page_html(cfg(), ""), "name=\"t\" value="));  // 토큰이 없으면 칸도 없다
}
static void test_fw_upload_check() {
  const std::string good(64, 'a');
  const std::string up(64, 'A');  // 대문자 입력도 같은 값
  CHECK_EQ(fw_upload_check(good, good, 1500000), std::string(""));
  CHECK_EQ(fw_upload_check(up, good, 1500000), std::string(""));
  CHECK(!fw_upload_check("zz", good, 1500000).empty());                 // 형식
  CHECK(!fw_upload_check(good, std::string(64, 'b'), 1500000).empty()); // 불일치
  CHECK(!fw_upload_check(good, good, 1000).empty());                    // 너무 작음
  CHECK(!fw_upload_check(good, good, 4000000).empty());                 // 파티션보다 큼
}
static void test_done_page() {
  CHECK(has(setup_done_html(), "charset=utf-8"));
}
static void test_server_fields_follow_button_mode() {
  for (bool dual : {false, true}) {
    Config c = cfg();
    c.dualServerButtons = dual;
    const std::string h = setup_page_html(c, "");
    CHECK(h.find("id=buttons") < h.find("id=meeting-server"));
    CHECK(has(h, "id=personal-server-title"));
    CHECK(has(h, "id=meeting-server"));
    CHECK(has(h, "name=buttons"));
    CHECK(has(h, "name=\"pu\""));
    CHECK(has(h, "name=\"mu\""));
    CHECK(has(h, "meeting.hidden=buttons.value!==\"dual\""));
    CHECK(has(h, "buttons.addEventListener(\"change\""));
    CHECK(!has(h, "id=meeting-server hidden")); // JS 비활성화 시 두 서버 모두 접근 가능
    CHECK(has(h, dual ? "value=dual selected" : "value=single selected"));
  }
}

static void test_setup_names() {
  CHECK_EQ(setup_ssid(0x1234abcd), std::string("EARDROP-ABCD"));
  const std::string a = setup_password(0u, 0u), b = setup_password(123456789u, 987654321u), c = setup_password(0xFFFFFFFFu, 0xFFFFFFFFu);
  CHECK_EQ(a.size(), (size_t)8);
  CHECK_EQ(b.size(), (size_t)8);
  CHECK_EQ(c.size(), (size_t)8);
  CHECK(a != b && b != c);
  for (const std::string& s : {a, b, c})
    for (char ch : s) CHECK(ch >= '0' && ch <= '9');  // 숫자만(사용자가 8자리 숫자로 정함. QR로 입력하므로 입력 부담은 없다)
}
static void test_token_field_allows_long_tokens() {
  CHECK(has(setup_page_html(cfg(), ""), "type=\"password\" maxlength=\"512\""));
}

int main() {
  test_page_has_form_and_fields();
  test_page_saved_wifi_names_only_with_delete();
  test_scan_top_sorts_dedups_and_caps();
  test_page_lists_scanned_networks_by_signal();
  test_page_escapes_malicious_scanned_ssid();
  test_page_scan_empty_keeps_manual_input();
  test_page_hides_add_form_when_five_saved();
  test_page_step_cards_and_temp_ap_notice();
  test_page_prefills_ssid_but_never_passwords_or_tokens();
  test_page_escapes_html();
  test_setup_page_shows_only_pin_tail();
  test_page_selected_values();
  test_page_lists_recordings_with_delete_form();
  test_delete_ids_only_accept_known_recordings();
  test_page_shows_status_block_escaped();
  test_page_has_manual_and_time_sync();
  test_phone_time_to_kst();
  test_url_encode();
  test_rows_have_download_links();
  test_page_has_firmware_upload_form();
  test_page_has_keep_days_inputs();
  test_normalize_sha256_file_formats();
  test_forms_carry_session_token();
  test_fw_upload_check();
  test_done_page();
  test_server_fields_follow_button_mode();
  test_setup_names();
  test_token_field_allows_long_tokens();
  return g_failures ? 1 : 0;
}
