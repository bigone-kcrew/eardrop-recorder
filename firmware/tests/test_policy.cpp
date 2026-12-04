#include <string>
#include <vector>
#include "check.h"
#include "policy.h"

static void test_battery_percent_table() {
  CHECK_EQ(battery_percent(3300), 0);
  CHECK_EQ(battery_percent(3500), 5);
  CHECK_EQ(battery_percent(3650), 20);
  CHECK_EQ(battery_percent(3750), 40);
  CHECK_EQ(battery_percent(3850), 60);
  CHECK_EQ(battery_percent(4000), 80);
  CHECK_EQ(battery_percent(4150), 100);
  CHECK_EQ(battery_percent(4200), 100);
  CHECK_EQ(battery_percent(3000), 0);
  CHECK_EQ(battery_percent(3575), 12);  // 3500(5%)~3650(20%) 사이 보간
}
static void test_battery_policy() {
  CHECK(battery_policy(3500) == BattPolicy::BlockNewRecording);
  CHECK(battery_policy(3300) == BattPolicy::ShutDown);
  CHECK(battery_policy(3250) == BattPolicy::ShutDown);
  CHECK(battery_policy(3800) == BattPolicy::Ok);
  CHECK(battery_policy(3520) == BattPolicy::Ok);  // 6%
}
static void test_sd_state_boundaries() {
  CHECK(sd_state(150 * kMB - 1) == SdState::BlockNew);
  CHECK(sd_state(150 * kMB) == SdState::Warn);
  CHECK(sd_state(300 * kMB - 1) == SdState::Warn);
  CHECK(sd_state(300 * kMB) == SdState::Ok);
}
static void test_sd_must_stop() {
  CHECK(sd_must_stop_recording(20 * kMB - 1));
  CHECK(!sd_must_stop_recording(20 * kMB));
}
static std::vector<SdFile> files() {
  return {
      {"/rec/a", 100 * kMB, true, 100},
      {"/rec/b", 100 * kMB, false, 200},
      {"/rec/c", 100 * kMB, true, 50},
      {"/rec/d", 100 * kMB, true, 300},
      {"/rec/e", 100 * kMB, false, 10},
  };
}
static void test_pick_deletions_only_sent_oldest_first() {
  const uint64_t total = 1000 * kMB;
  // 여유 20MB, 목표 10% = 100MB → 80MB가 더 필요 → 가장 오래된 전송 완료분(c, 50) 하나면 충분
  auto del = pick_deletions(files(), total, 20 * kMB);
  CHECK_EQ(del.size(), (size_t)1);
  CHECK_EQ(del[0], std::string("/rec/c"));
  // 전체 2000MB(목표 200MB), 여유 0 → c, a (오래된 순)
  del = pick_deletions(files(), 2000 * kMB, 0);
  CHECK(del.size() == 2 && del[0] == "/rec/c" && del[1] == "/rec/a");
}
static void test_is_meeting_path() {
  CHECK(is_meeting_path("/rec/2026/12/20261204-0910-m.wav"));
  CHECK(is_meeting_path("/rec/2026/12/20261204-0910-m-1.wav"));  // 같은 분에 겹쳐 번호가 붙은 회의 녹음
  CHECK(!is_meeting_path("/rec/2026/12/20261204-0910-p.wav"));
  CHECK(!is_meeting_path("/rec/2026/12/20261204-0910-p-1.wav"));
  CHECK(is_meeting_path("/rec/2026/12/b3-0-m.wav"));
}
static void test_pick_expired_by_age_and_mode() {  // 전송 완료본만, 개인/회의 보존 일수를 따로
  const int64_t DAY = 86400, now = 100 * DAY;
  std::vector<SdFile> f = {
      {"/rec/2026/12/a-p.wav", kMB, true, now - 40 * DAY},   // 개인 40일, 완료 → 30일 기준 만료
      {"/rec/2026/12/b-p.wav", kMB, true, now - 10 * DAY},   // 개인 10일 → 유지
      {"/rec/2026/12/c-m.wav", kMB, true, now - 10 * DAY},   // 회의 10일 → 7일 기준 만료
      {"/rec/2026/12/d-m.wav", kMB, false, now - 90 * DAY},  // 미전송은 절대 삭제 안 함
      {"/rec/2026/12/e-p.wav", kMB, true, 0},                // 시각을 모르면 삭제 안 함
      {"/rec/2026/12/f-m-1.wav", kMB, true, now - 10 * DAY}, // 번호가 붙은 회의 녹음도 회의 기준(7일)
  };
  auto del = pick_expired(f, now, 30, 7);
  CHECK_EQ((int)del.size(), 3);
  CHECK(del[0] == "/rec/2026/12/a-p.wav" && del[1] == "/rec/2026/12/c-m.wav" && del[2] == "/rec/2026/12/f-m-1.wav");
  CHECK(pick_expired(f, now, 0, 0).empty());  // 0 = 끔
  CHECK(pick_expired(f, 0, 30, 7).empty());   // 지금 시각을 모르면 아무것도 안 지운다
  CHECK_EQ((int)pick_expired(f, now, 0, 7).size(), 2);
}
static void test_pick_deletions_nothing_needed_when_free_enough() {
  CHECK(pick_deletions(files(), 1000 * kMB, 100 * kMB).empty());
}
static void test_pick_deletions_never_unsent() {
  std::vector<SdFile> f = {{"/rec/x", 100 * kMB, false, 1}, {"/rec/y", 100 * kMB, false, 2}};
  CHECK(pick_deletions(f, 1000 * kMB, 0).empty());
  // 전송 완료분을 다 지워도 부족하면 거기까지만(미전송분은 건드리지 않음)
  std::vector<SdFile> g = {{"/rec/x", 10 * kMB, false, 1}, {"/rec/s", 10 * kMB, true, 2}};
  auto del = pick_deletions(g, 1000 * kMB, 0);
  CHECK_EQ(del.size(), (size_t)1);
  CHECK_EQ(del[0], std::string("/rec/s"));
}
static void test_power_idle_sleep() {
  PowerInputs p{1000000, 1000000, 299999, false, false};
  CHECK(power_decide(p) == PowerAction::None);
  p.idleMs = 300000;
  CHECK(power_decide(p) == PowerAction::DeepSleep);
  p.recording = true;
  CHECK(power_decide(p) == PowerAction::None);
  p.recording = false;
  p.uploading = true;
  CHECK(power_decide(p) == PowerAction::None);
}
static void test_power_seven_days_full_off() {
  const uint64_t day = 86400;
  PowerInputs p{100 * day, 93 * day, 0, false, false};
  CHECK(power_decide(p) == PowerAction::FullOff);        // 정확히 7일
  p.lastActivityEpochS = 93 * day + 1;
  CHECK(power_decide(p) == PowerAction::None);           // 7일 직전
  p.idleMs = 400000;
  CHECK(power_decide(p) == PowerAction::DeepSleep);
  PowerInputs q{200 * day, 100 * day, 0, true, false};   // 녹음 중에는 꺼지지 않음
  CHECK(power_decide(q) == PowerAction::None);
}
static void test_power_unknown_last_activity_never_full_off() {  // I5: 상태 파일이 없거나 0이면 7일 규칙을 쓰지 않는다
  const uint64_t day = 86400;
  PowerInputs p{200 * day, 0, 0, false, false};
  CHECK(power_decide(p) == PowerAction::None);
  p.idleMs = 300000;
  CHECK(power_decide(p) == PowerAction::DeepSleep);
}
static void test_idle_needs_refresh_only_when_something_changed() {  // 하루 한 번 깰 때 화면을 다시 그릴지
  const int64_t day = 20000, now = day * 86400 + 100;
  CHECK(!idle_needs_refresh(day, 2, now, 2));            // 날짜도 건수도 같음 → 그대로 둔다
  CHECK(idle_needs_refresh(day, 2, now, 3));             // 대기 건수가 달라짐
  CHECK(idle_needs_refresh(day, 2, (day + 1) * 86400 + 5, 2));  // 날짜가 바뀜
  CHECK(idle_needs_refresh(0, -1, now, 2));              // 한 번도 그린 적 없음
}
static void test_idle_refresh_with_unknown_time_looks_only_at_count() {
  CHECK(!idle_needs_refresh(20000, 2, 0, 2));            // 시각을 모르면 날짜는 비교하지 않는다
  CHECK(idle_needs_refresh(20000, 2, 0, 0));
}
static void test_battery_level_during_recording() {  // 녹음이 끊기기 전에 미리 알리고, 꺼지기 전에 스스로 마무리
  CHECK(battery_level(3800) == BattLevel::Ok);
  CHECK(battery_level(3651) == BattLevel::Ok);
  CHECK(battery_level(3650) == BattLevel::Low);        // 20% 이하
  CHECK(battery_level(3531) == BattLevel::Low);
  CHECK(battery_level(3530) == BattLevel::Critical);   // 약 8% 이하
  CHECK(battery_level(3401) == BattLevel::Critical);
  CHECK(battery_level(3400) == BattLevel::Stop);       // 약 2% 이하: 지금 마무리
  CHECK(battery_level(3000) == BattLevel::Stop);
}
static void test_list_paging() {
  CHECK_EQ(page_count(0), 1);
  CHECK_EQ(page_count(6), 1);
  CHECK_EQ(page_count(7), 2);
  CHECK_EQ(page_count(13), 3);
  auto p = page_indices(13, 2);
  CHECK(p.size() == 1 && p[0] == 12);
  p = page_indices(13, 0);
  CHECK_EQ(p.size(), (size_t)6);
  CHECK_EQ(p.front(), 0);
  CHECK_EQ(p.back(), 5);
  CHECK(page_indices(13, 3).empty());
}

static void test_prev_page_wraps_to_last() {
  CHECK_EQ(prev_page(2, 3), 1);
  CHECK_EQ(prev_page(1, 3), 0);
  CHECK_EQ(prev_page(0, 3), 2);
  CHECK_EQ(prev_page(0, 1), 0);
}
static void test_next_page_wraps_to_first() {
  CHECK_EQ(next_page(0, 3), 1);
  CHECK_EQ(next_page(1, 3), 2);
  CHECK_EQ(next_page(2, 3), 0);
  CHECK_EQ(next_page(0, 1), 0);
}

int main() {
  test_battery_percent_table();
  test_battery_policy();
  test_sd_state_boundaries();
  test_sd_must_stop();
  test_pick_deletions_only_sent_oldest_first();
  test_pick_deletions_nothing_needed_when_free_enough();
  test_pick_deletions_never_unsent();
  test_power_idle_sleep();
  test_power_seven_days_full_off();
  test_power_unknown_last_activity_never_full_off();
  test_idle_needs_refresh_only_when_something_changed();
  test_idle_refresh_with_unknown_time_looks_only_at_count();
  test_battery_level_during_recording();
  test_list_paging();
  test_next_page_wraps_to_first();
  test_prev_page_wraps_to_last();
  test_is_meeting_path();
  test_pick_expired_by_age_and_mode();
  return g_failures ? 1 : 0;
}
