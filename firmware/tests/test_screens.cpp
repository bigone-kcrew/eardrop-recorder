#include <cstring>
#include "check.h"
#include "framebuffer.h"
#include "qr.h"
#include "screens.h"
#include "texts.h"

static int count_color(const Frame4& f, Color c) {
  int n = 0;
  for (int y = 0; y < 200; y++)
    for (int x = 0; x < 200; x++)
      if (f.get(x, y) == c) n++;
  return n;
}

static RecordingView rec_view(Mode m, const char* elapsed = "0:25", const char* info = "시작 09:10 · 09:35 기준") {
  return RecordingView{m, elapsed, info, 2, nullptr, nullptr};
}
static IdleInfo idle_info(int pending) { return IdleInfo{pending, 78, "12/04", "(금)", "09:10", "마지막 08:52", "SD 14.7GB · 약 137시간"}; }

static void test_idle_pending_band_yellow_only_when_pending() {
  Frame4 a;
  draw_idle(a, idle_info(2));
  CHECK(a.get(5, 185) == Color::Yellow);
  CHECK(count_color(a, Yellow) > 500);
  Frame4 b;
  draw_idle(b, idle_info(0));
  CHECK_EQ(count_color(b, Yellow), 0);
  CHECK(b.get(5, 185) == Color::White);
  CHECK_EQ(a.missingGlyphs(), 0u);
  CHECK_EQ(b.missingGlyphs(), 0u);
}
static void test_idle_clock_only_in_status_bar() {  // 1: e-paper는 저절로 갱신되지 않으므로 시각이 큰 글씨로 남아 있으면 틀린 시각을 보여 준다
  IdleInfo a = idle_info(0), b = idle_info(0);
  a.timeText = "09:10";
  b.timeText = "21:45";
  Frame4 fa, fb;
  draw_idle(fa, a);
  draw_idle(fb, b);
  CHECK(std::memcmp(fa.data(), fb.data(), 10000) != 0);                              // 상단의 작은 "기준 시각"은 다르다
  CHECK_EQ(std::memcmp(fa.data() + 22 * 50, fb.data() + 22 * 50, 178 * 50), 0);      // 그 아래(큰 날짜 등)는 시각과 무관
  int black = 0;
  for (int y = 30; y < 85; y++)
    for (int x = 0; x < 200; x++)
      if (fa.get(x, y) == Black) black++;
  CHECK(black > 400);  // 큰 날짜가 그려져 있다
  CHECK_EQ(fa.missingGlyphs(), 0u);
}
static void test_idle_shows_sd_capacity_line() {  // 다른 상태: SD 남은 용량과 녹음 가능 시간
  Frame4 a, b;
  IdleInfo ia = idle_info(0), ib = idle_info(0);
  ib.sdText = "";
  draw_idle(a, ia);
  draw_idle(b, ib);
  int diff = 0;
  for (int y = 140; y < 165; y++)
    for (int x = 0; x < 200; x++) diff += a.get(x, y) != b.get(x, y);
  CHECK(diff > 80);                       // 용량 줄이 그려져 있다
  CHECK_EQ(a.missingGlyphs(), 0u);
  CHECK(a.get(5, 185) == Color::White);   // 아래 띠는 그대로(대기 0건)
}
static void test_idle_wifi_icon_only_in_its_region() {
  IdleInfo iu = idle_info(0), io = idle_info(0), ifl = idle_info(0);
  io.wifi = WifiState::Ok;
  ifl.wifi = WifiState::Failed;
  Frame4 u, o, x;
  draw_idle(u, iu);
  draw_idle(o, io);
  draw_idle(x, ifl);
  CHECK(std::memcmp(u.data(), o.data(), 10000) != 0);  // Unknown(윤곽선) != Ok(채움)
  CHECK(std::memcmp(o.data(), x.data(), 10000) != 0);  // Ok != Failed
  int blackU = 0, blackO = 0;
  for (int py = 0; py < 16; py++)
    for (int px = 114; px < 136; px++) {
      blackU += u.get(px, py) == Black;
      blackO += o.get(px, py) == Black;
    }
  CHECK(blackU > 20);          // 윤곽선이 실제로 그려진다
  CHECK(blackU < blackO);      // 채움보다 검정이 적다
  CHECK(u.get(124, 9) == Color::White);  // 가운데 막대 안쪽은 흰색
  CHECK(o.get(124, 9) == Color::Black);
  int redU = 0, redX = 0;
  for (int py = 0; py < 200; py++)
    for (int px = 0; px < 200; px++) {
      const bool inIcon = px >= 114 && px < 136 && py >= 0 && py < 16;
      if (!inIcon) {
        CHECK(o.get(px, py) == u.get(px, py));
        CHECK(x.get(px, py) == u.get(px, py));
      } else {
        redU += u.get(px, py) == Red;
        redX += x.get(px, py) == Red;
      }
    }
  CHECK_EQ(redU, 0);
  CHECK(redX > 5);
  CHECK_EQ(count_color(o, Red), count_color(u, Red));
  CHECK(u.textWidth("09:10 기준", 12) + 6 < 114);  // 시각 글자와 겹치지 않는다
  CHECK(170 - u.textWidth("100%", 12) >= 136);      // 배터리 % 글자와 겹치지 않는다
}
static void test_single_button_screens_fit() {
  Frame4 f;
  IdleInfo in = idle_info(0);
  in.dualServerButtons = false;
  draw_idle(f, in);
  CHECK_EQ(f.missingGlyphs(), 0u);
  draw_list(f, nullptr, 0, 0, "", 0, 1, false);
  CHECK_EQ(f.missingGlyphs(), 0u);
  CHECK(f.textWidth("PWR n번 재생 · BOOT 다음·2번 이전", 12) <= 196);
}
static void test_recording_screen_top_band_red() {
  Frame4 f;
  draw_recording(f, rec_view(Mode::Personal));
  CHECK(f.get(5, 5) == Color::Red);
  CHECK(f.get(5, 100) == Color::White);
  CHECK(count_color(f, Red) > 5000);
  CHECK_EQ(f.missingGlyphs(), 0u);
}
static void test_recording_shows_elapsed_and_clock_info() {  // 녹음 중에도 갱신되는 정보(경과 시간, 기준 시각)
  Frame4 a, b, c;
  draw_recording(a, rec_view(Mode::Personal, "0:25", "시작 09:10 · 09:35 기준"));
  draw_recording(b, rec_view(Mode::Personal, "1:25", "시작 09:10 · 09:35 기준"));
  draw_recording(c, rec_view(Mode::Personal, "0:25", ""));
  int bigDiff = 0, infoDiff = 0;
  for (int y = 70; y < 126; y++)
    for (int x = 0; x < 200; x++) bigDiff += a.get(x, y) != b.get(x, y);
  for (int y = 127; y < 145; y++)
    for (int x = 0; x < 200; x++) infoDiff += a.get(x, y) != c.get(x, y);
  CHECK(bigDiff > 100);    // 큰 경과 시간이 다르다
  CHECK(infoDiff > 80);    // 작은 정보 줄이 그려져 있다
  CHECK_EQ(a.missingGlyphs(), 0u);
}
static void test_list_and_upload_show_refresh_time() {  // 다른 화면도 갱신할 때 "HH:MM 기준"을 찍는다
  ListRow rows[1] = {{'p', "09:10", "41:08", 0}};
  Frame4 a, b;
  draw_list(a, rows, 1, 1, "09:35");
  draw_list(b, rows, 1, 1, "");
  int diff = 0;
  for (int y = 0; y < 22; y++)
    for (int x = 0; x < 200; x++) diff += a.get(x, y) != b.get(x, y);
  CHECK(diff > 40);
  CHECK_EQ(a.missingGlyphs(), 0u);
  UploadView v = UploadView{62, "49MB / 79MB", "41KB/s", "약 12분 남음", "2 / 3", "회의 · 41:08", "09:35"};
  UploadView w = v;
  w.timeText = "";
  Frame4 c, d;
  draw_uploading(c, texts::UploadingTitle, v);
  draw_uploading(d, texts::UploadingTitle, w);
  int diff2 = 0;
  for (int y = 176; y < 200; y++)
    for (int x = 0; x < 200; x++) diff2 += c.get(x, y) != d.get(x, y);
  CHECK(diff2 > 40);
  CHECK_EQ(c.missingGlyphs(), 0u);
}
static void test_recording_battery_warning_banner() {  // 녹음 중 배터리 경고: 아래쪽에 노란 띠
  Frame4 plain, warn;
  draw_recording(plain, rec_view(Mode::Personal));
  RecordingView wv = rec_view(Mode::Personal);
  wv.warnTitle = texts::BatteryWarnTitle;
  wv.warnLine = texts::BatteryWarnLow;
  draw_recording(warn, wv);
  CHECK_EQ(count_color(plain, Yellow), 0);
  int yellow = 0;
  for (int y = 140; y < 200; y++)
    for (int x = 0; x < 200; x++) yellow += warn.get(x, y) == Yellow;
  CHECK(yellow > 3000);
  CHECK(warn.get(5, 5) == Color::Red);  // 위쪽의 빨간 "녹음 중" 띠는 그대로
  CHECK_EQ(warn.missingGlyphs(), 0u);
  Frame4 crit;
  wv.warnLine = texts::BatteryWarnCritical;
  draw_recording(crit, wv);
  CHECK_EQ(crit.missingGlyphs(), 0u);
}
static void test_recording_buttons_identical_for_both_modes() {
  Frame4 p, m;
  draw_recording(p, rec_view(Mode::Personal));
  draw_recording(m, rec_view(Mode::Meeting));
  CHECK(std::memcmp(p.data(), m.data(), 10000) != 0);  // 모드 표시는 다르다
  // 아래쪽 버튼 안내(y>=140, 행당 50바이트)는 개인·회의가 같다
  CHECK_EQ(std::memcmp(p.data() + 140 * 50, m.data() + 140 * 50, 60 * 50), 0);
}
static UploadView sample_view() { return UploadView{62, "49.0 / 79MB", "41KB/s", "약 12분 남음", "2 / 3", "회의 · 41:08", ""}; }
static void test_uploading_yellow_header() {
  Frame4 f;
  draw_uploading(f, texts::UploadingTitle, sample_view());
  CHECK(f.get(5, 5) == Color::Yellow);
  CHECK(count_color(f, Black) > 400);  // 진행 막대와 글자
  CHECK_EQ(f.missingGlyphs(), 0u);
}
static void test_uploading_bar_follows_percent() {  // 진행도: 막대가 퍼센트만큼 채워진다
  Frame4 a, b, c;
  UploadView v = sample_view();
  v.pct = 10;
  draw_uploading(a, texts::UploadingTitle, v);
  v.pct = 90;
  draw_uploading(b, texts::UploadingTitle, v);
  v.pct = 100;
  draw_uploading(c, texts::UploadingTitle, v);
  auto filled = [](const Frame4& f) { int n = 0; for (int x = 13; x < 187; x++) n += f.get(x, 106) == Black; return n; };  // 막대 안쪽 한 줄
  CHECK(filled(a) < filled(b));
  CHECK(filled(b) < filled(c));
  CHECK(filled(c) > 165);
}
static void test_uploading_shows_file_counter_rate_and_eta() {
  Frame4 withInfo, withoutInfo;
  draw_uploading(withInfo, texts::UploadingTitle, sample_view());
  UploadView v = sample_view();
  v.fileText = "";
  v.rateText = "";
  v.etaText = "";
  v.sizeText = "";
  draw_uploading(withoutInfo, texts::UploadingTitle, v);
  int diff = 0;
  for (int y = 0; y < 200; y++)
    for (int x = 0; x < 200; x++) diff += withInfo.get(x, y) != withoutInfo.get(x, y);
  CHECK(diff > 300);  // 몇 번째 파일, 전송한 양, 속도, 남은 시간이 그려진다
}
static void test_uploading_without_percent_has_no_progress_bar() {  // 아직 진행 정도를 알 수 없을 때(준비 중)는 막대를 그리지 않는다
  Frame4 withBar, noBar;
  UploadView v = sample_view();
  draw_uploading(withBar, texts::UploadingTitle, v);
  v.pct = -1;
  draw_uploading(noBar, texts::UploadingTitle, v);
  int barRowBlack = 0, noBarRowBlack = 0;
  for (int x = 10; x < 190; x++) {
    barRowBlack += withBar.get(x, 98) == Black;     // 진행 막대 윗줄
    noBarRowBlack += noBar.get(x, 98) == Black;
  }
  CHECK(barRowBlack > 150);
  CHECK_EQ(noBarRowBlack, 0);
  CHECK(noBar.get(5, 5) == Color::Yellow);
  CHECK_EQ(noBar.missingGlyphs(), 0u);
}
static void test_uploaded_has_no_color() {
  Frame4 f;
  draw_uploaded(f, 2);
  CHECK_EQ(count_color(f, Red), 0);
  CHECK_EQ(count_color(f, Yellow), 0);
  CHECK(count_color(f, Black) > 300);
  CHECK_EQ(f.missingGlyphs(), 0u);
}
static void test_pending_screen_yellow_and_black_footer() {
  Frame4 f;
  draw_pending(f, 2);
  CHECK(count_color(f, Yellow) > 300);
  CHECK(f.get(5, 190) == Color::Black);
  CHECK_EQ(f.missingGlyphs(), 0u);
}
static void test_pending_exclamation_is_inside_triangle_not_on_its_base() {  // 느낌표가 삼각형 아래 변에 붙어 보이던 문제
  Frame4 f;
  draw_pending(f, 2);                       // 삼각형: 꼭대기 y=28, 아래 변 y=106
  CHECK(f.get(100, 45) == Color::Yellow);   // 느낌표 위쪽은 비어 있다
  CHECK(f.get(100, 70) == Color::Black);    // 막대
  CHECK(f.get(100, 90) == Color::Black);    // 점
  CHECK(f.get(100, 101) == Color::Yellow);  // 점과 아래 변 사이에 틈
  CHECK(f.get(100, 106) == Color::Black);   // 아래 변
}
static void test_error_warning_icon_exclamation_centered() {
  Frame4 f;
  draw_error(f, texts::ConfigCheck, texts::ConfigCheckLine, ErrorIcon::Warning);  // 삼각형: 꼭대기 y=84, 아래 변 y=142
  CHECK(f.get(100, 100) == Color::Yellow);
  CHECK(f.get(100, 115) == Color::Black);   // 막대
  CHECK(f.get(100, 130) == Color::Black);   // 점
  CHECK(f.get(100, 139) == Color::Yellow);  // 점 아래 틈
}
static void test_list_page_indicator_and_hint_fit() {  // 쪽 번호가 머리에 보이고 안내 문구가 화면 안에 들어간다
  Frame4 f;
  ListRow rows[1] = {{'p', "09:10", "41:08", 0}};
  draw_list(f, rows, 1, 700, "09:35", 122, 123);
  CHECK_EQ(f.missingGlyphs(), 0u);
  CHECK(f.textWidth(texts::ListHint, 12) <= 196);
  Frame4 g;
  draw_list(g, rows, 1, 700, "09:35", 0, 123);
  bool differs = false;
  for (int y = 0; y < 22 && !differs; y++) for (int x = 70; x < 200; x++) if (f.get(x, y) != g.get(x, y)) { differs = true; break; }
  CHECK(differs);  // 쪽 번호가 달라지면 머리 그림도 달라진다
}
static void test_idle_sd_warning_is_yellow() {  // SD 남은 공간이 300MB 미만이면 용량 줄이 노랗게 눈에 띈다
  Frame4 ok, warn;
  IdleInfo a = idle_info(0), b = idle_info(0);
  b.sdWarn = true;
  draw_idle(ok, a);
  draw_idle(warn, b);
  CHECK(count_color(warn, Yellow) > count_color(ok, Yellow) + 200);
  CHECK_EQ(warn.missingGlyphs(), 0u);
}
static void test_idle_just_sent_text_fits() {  // 전송 직후 대기 화면: 마지막 줄이 "방금 N건 전송"
  IdleInfo a = idle_info(0);
  a.lastText = "방금 137건 전송";
  Frame4 f;
  draw_idle(f, a);
  CHECK_EQ(f.missingGlyphs(), 0u);
  CHECK(f.textWidth("방금 137건 전송", 12) <= 110);  // 왼쪽 문구와 겹치지 않는 폭
}
static void test_setup_screen_wording_fits() {  // 폰이 기기가 만든 Wi-Fi에 접속한다는 점이 분명하고 줄 폭 안에 들어간다
  Frame4 f;
  CHECK(f.textWidth(texts::SetupEnd, 12) <= 190);
  const char* right[] = {texts::SetupScan1, texts::SetupScan2, texts::SetupScan3, texts::SetupBrowse1, texts::SetupBrowse2, "192.168.4.1"};
  for (const char* r : right) CHECK(f.textWidth(r, 12) <= 84);  // 오른쪽 안내 열(x 112~196)
  CHECK(f.textWidth("이름  EARDROP-ABCD", 12) <= 188);
  CHECK(f.textWidth("암호  12345678", 12) <= 188);
  draw_setup(f, "EARDROP-ABCD", "12345678", "192.168.4.1");
  CHECK_EQ(f.missingGlyphs(), 0u);
}
static void test_list_screen() {
  ListRow rows[6] = {{'p', "09:10", "41:08", 2}, {'p', "08:52", "03:21", 1}, {'m', "어제 17:30", "52:14", 0},
                     {'p', "어제 12:03", "00:48", 0}, {'m', "12/02 09:00", "10:00", 0}, {'p', "12/01 08:00", "01:05", 0}};
  Frame4 f;
  draw_list(f, rows, 6, 37);
  CHECK(f.get(5, 5) == Color::Black);
  CHECK(count_color(f, Yellow) > 100);  // 전송중·대기 칩
  CHECK_EQ(f.missingGlyphs(), 0u);
  ListRow done[2] = {{'p', "09:10", "41:08", 0}, {'m', "08:52", "03:21", 0}};
  Frame4 g;
  draw_list(g, done, 2, 2);
  CHECK_EQ(count_color(g, Yellow), 0);
  CHECK_EQ(g.missingGlyphs(), 0u);
}
static void check_row_fits(const char* time, const char* dur) {
  Frame4 f;
  const int px = list_time_px(f, time, dur);
  CHECK(px == 12 || px == 14);
  // 시각 글자(46에서 시작)의 오른쪽 끝 + 여백 3px 이 길이 글자(오른쪽 148 정렬, 12px)의 왼쪽 끝보다 왼쪽이어야 한다
  CHECK(46 + f.textWidth(time, px) + 3 <= 148 - f.textWidth(dur, 12));
}
static void test_list_time_and_duration_never_overlap() {  // 3: 시각 글자와 길이 글자가 겹치던 문제(1시간 이상 녹음 포함)
  check_row_fits("09:10", "41:08");
  check_row_fits("어제 17:30", "1h52m");
  check_row_fits("12/2 9:00", "1h52m");
  check_row_fits("11/30 17:45", "10h+");
}
static void test_list_short_rows_keep_the_larger_font() {
  Frame4 f;
  CHECK_EQ(list_time_px(f, "09:10", "41:08"), 14);
  CHECK_EQ(list_time_px(f, "어제 17:30", "1h52m"), 12);
}
static void test_list_empty_shows_message() {  // 4: 녹음이 없을 때 빈 화면이 아니라 안내
  Frame4 f;
  draw_list(f, nullptr, 0, 0);
  int black = 0;
  for (int y = 60; y < 160; y++)
    for (int x = 0; x < 200; x++)
      if (f.get(x, y) == Black) black++;
  CHECK(black > 150);
  CHECK_EQ(f.missingGlyphs(), 0u);
}
static void test_list_conflict_chip_is_red() {  // 서버와 id가 충돌한 녹음은 눈에 띄게
  ListRow rows[1] = {{'p', "09:10", "41:08", 3}};
  Frame4 f;
  draw_list(f, rows, 1, 1);
  CHECK(count_color(f, Red) > 300);
  CHECK_EQ(f.missingGlyphs(), 0u);
}
static void test_setup_screen() {
  Frame4 f;
  draw_setup(f, "EARDROP-ABCD", "12345678", "192.168.4.1");
  CHECK(f.get(5, 5) == Color::Yellow);          // 노랑 머리: 설정 모드
  CHECK(count_color(f, Black) > 1500);          // QR과 글자
  CHECK_EQ(count_color(f, Red), 0);
  CHECK_EQ(f.missingGlyphs(), 0u);
  // QR이 Wi-Fi 접속 문자열 그대로 그려졌는가: 모든 모듈의 가운데 픽셀이 행렬과 같다
  QrCode q;
  CHECK(qr_encode(wifi_qr_payload("EARDROP-ABCD", "12345678"), q));
  int bad = 0;
  for (int y = 0; y < q.size; y++)
    for (int x = 0; x < q.size; x++) {
      const Color c = f.get(kSetupQrX + x * kSetupQrScale + kSetupQrScale / 2, kSetupQrY + y * kSetupQrScale + kSetupQrScale / 2);
      if ((c == Color::Black) != q.get(x, y)) bad++;
    }
  CHECK_EQ(bad, 0);
  CHECK(kSetupQrX + q.size * kSetupQrScale <= 108);  // 오른쪽 안내 열(x 112~)과 겹치지 않는다
  CHECK(kSetupQrY + q.size * kSetupQrScale <= 132);  // 아래 이름·암호 줄과 겹치지 않는다
}
static void test_error_screens_red_header() {
  Frame4 a, b, c;
  draw_error(a, texts::SdMissing, texts::CannotRecord, ErrorIcon::Sd);
  draw_error(b, texts::SdFull, texts::SdFullLine, ErrorIcon::Sd);
  draw_error(c, texts::BatteryLow, texts::BatteryLowLine, ErrorIcon::Battery);
  CHECK(a.get(5, 5) == Color::Red);
  CHECK(b.get(5, 5) == Color::Red);
  CHECK(c.get(5, 5) == Color::Red);
  CHECK(count_color(c, Red) > count_color(a, Red));  // 배터리 아이콘 안의 빨간 막대
  CHECK_EQ(a.missingGlyphs() + b.missingGlyphs() + c.missingGlyphs(), 0u);
}

static void test_list_playing_row_and_restore() {
  ListRow rows[2] = {{'p', "09:10", "41:08", 1}, {'m', "08:52", "03:21", 0}};
  Frame4 original, playing, restored;
  draw_list(original, rows, 2, 2);
  rows[1].playing = true;
  draw_list(playing, rows, 2, 2);
  CHECK(std::memcmp(original.data(), playing.data(), 10000) != 0);
  CHECK_EQ(playing.missingGlyphs(), 0u);
  CHECK(playing.get(153, 54) == Black);
  rows[1].playing = false;
  draw_list(restored, rows, 2, 2);
  CHECK_EQ(std::memcmp(original.data(), restored.data(), 10000), 0);
}

int main() {
  test_idle_pending_band_yellow_only_when_pending();
  test_idle_clock_only_in_status_bar();
  test_idle_shows_sd_capacity_line();
  test_idle_wifi_icon_only_in_its_region();
  test_single_button_screens_fit();
  test_recording_screen_top_band_red();
  test_recording_shows_elapsed_and_clock_info();
  test_list_and_upload_show_refresh_time();
  test_recording_battery_warning_banner();
  test_recording_buttons_identical_for_both_modes();
  test_uploading_yellow_header();
  test_uploading_bar_follows_percent();
  test_uploading_shows_file_counter_rate_and_eta();
  test_uploading_without_percent_has_no_progress_bar();
  test_uploaded_has_no_color();
  test_pending_screen_yellow_and_black_footer();
  test_pending_exclamation_is_inside_triangle_not_on_its_base();
  test_error_warning_icon_exclamation_centered();
  test_idle_sd_warning_is_yellow();
  test_idle_just_sent_text_fits();
  test_setup_screen_wording_fits();
  test_list_playing_row_and_restore();
  test_list_screen();
  test_list_page_indicator_and_hint_fit();
  test_list_time_and_duration_never_overlap();
  test_list_short_rows_keep_the_larger_font();
  test_list_empty_shows_message();
  test_list_conflict_chip_is_red();
  test_setup_screen();
  test_error_screens_red_header();
  return g_failures ? 1 : 0;
}
