#include "app.h"

#include <Arduino.h>
#include <esp_random.h>
#include <freertos/FreeRTOS.h>
#include <freertos/task.h>

#include <algorithm>
#include <string>
#include <vector>

#include "../core/config.h"
#include "../core/format.h"
#include "../core/framebuffer.h"
#include "../core/gesture.h"
#include "../core/meta.h"
#include "../core/policy.h"
#include "../core/screens.h"
#include "../core/setup_page.h"
#include "../core/texts.h"
#include "../core/timeutil.h"
#include "../core/ui_state.h"
#include "../core/version.h"
#include "../hal/diag.h"
#include "../hal/display_hal.h"
#include "../hal/feedback.h"
#include "../hal/fwupdate_hal.h"
#include "../hal/hw.h"
#include "../hal/net_hal.h"
#include "../hal/playback_hal.h"
#include "../hal/power_hal.h"
#include "../hal/recorder_hal.h"
#include "../hal/rtc_hal.h"
#include "../hal/setup_hal.h"
#include "../hal/storage_hal.h"
#include "../hal/upload_hal.h"

#ifdef RECORDER_DEV_HTTP
static const bool kDevHttp = true;
#else
static const bool kDevHttp = false;
#endif

namespace app {
static const uint32_t kMaxRecordS = 4 * 3600;  // 서버 규격서의 녹음당 최대 4시간과 같다
static Config g_cfg;
static std::string g_cfgErr;
static Frame4 g_frame;
static ButtonPair g_buttons;
static ComboHold g_combo;
static UiMachine g_ui;
static PressCounter g_counter;                 // 목록: BOOT 번호(1.5초 창)
static PressCounter g_pageCounter(500);        // 목록: PWR 1번 다음, 2번 이전(0.5초 창)
static storage_hal::State g_state;
static uint32_t g_lastInputMs = 0, g_lastBattMs = 0, g_unsyncedSeq = 0;
static bool g_awaitRelease = false;
// 딥슬립을 지나도 남는 값: 마지막으로 그린 대기 화면의 날짜와 전송 대기 건수
static RTC_DATA_ATTR int64_t g_drawnDay = 0;
static RTC_DATA_ATTR int g_drawnPending = -1;
// 녹음 중 CPU 클럭(MHz). 80은 화면 갱신과 겹칠 때 안전한지 시험하지 못했고, 스파이크에서 손실 없이 녹음된 것은 240이었다. 끊기면 240으로 올린다.
static const int kRecordCpuMhz = 160;
// 대기 화면 Wi-Fi 아이콘용: 마지막 연결 시도의 결과. Ok = 연결에 성공했고 서버 확인(internet_ok)도 실패하지 않음.
// 연결은 됐어도 서버 확인이 한 번이라도 안 되면 Failed. Wi-Fi 설정이 없어 시도하지 않았으면 Unknown 유지.
static RTC_DATA_ATTR WifiState g_wifi = WifiState::Unknown;
static bool g_housekeeping = false;  // 녹음으로 깨어났으면 정리·복구는 대기 상태가 될 때까지 미룬다
static bool g_wasPlaying = false;
static int g_playingIndex = -1;
static int g_listPage = 0;
static std::vector<SdFile> g_list;  // 최신순

struct ActiveRec {
  std::string wavPath, base, startText;
  RecMeta meta;
  Mode mode = Mode::Personal;
} g_rec;

// ---- 업로드 작업 ----
static volatile bool g_uploading = false, g_abortUpload = false, g_uploadDone = false;
static volatile int g_uploadOk = 0, g_uploadFail = 0, g_uploadConflict = 0;
static volatile bool g_uploadNoNet = false;
static volatile PinFailure g_uploadPinFailure = PinFailure::None;
static bool g_sleepAfterUpload = false;
static bool g_uploadManual = false;
// 전송 진행(업로드 작업이 쓰고 화면이 읽는다)
static volatile uint64_t g_progDone = 0, g_progTotal = 0, g_progBase = UINT64_MAX;  // base: 이번 연결에서 시작한 위치(이어올리기 대비)
static volatile int g_fileIdx = 0, g_fileCount = 0;
static volatile uint32_t g_fileStartMs = 0, g_fileDurS = 0;
static volatile char g_fileMode = 'p';
static uint32_t g_lastProgDraw = 0;
// 녹음 중 배터리 경고 단계(올라가기만 한다)
static BattLevel g_recBattLevel = BattLevel::Ok;
static int g_stopHits = 0, g_shutHits = 0;  // 전압이 연속으로 낮았던 횟수(녹음이 새로 시작되면 0부터)
static uint32_t g_lastRecBattMs = 0;
static int g_lastRecDrawMin = 0;  // 녹음 중 화면을 마지막으로 갱신한 경과 분(5분마다)  // 사용자가 목록에서 직접 보냈는가(자동 전송과 실패 때의 화면이 다르다)
static bool abort_cb() { return g_abortUpload; }

// ---------- 보조 ----------
static bool now_tm(Tm& t, bool& valid) {
  valid = false;
  if (!rtc_hal::read(t, valid)) {
    t = Tm{2000, 1, 1, 0, 0, 0};
    return false;
  }
  return true;
}

// RTC는 I2C라서 매 루프마다 읽지 않고 1초 단위로 캐시한다.
static int64_t now_epoch() {
  static int64_t cache = 0;
  static uint32_t at = 0;
  static bool have = false;
  if (!have || millis() - at >= 1000) {
    Tm t;
    bool v;
    now_tm(t, v);
    cache = v ? tm_to_epoch(t) : 0;
    at = millis();
    have = true;
  }
  return cache;
}

static void logev(const std::string& msg) {  // SD 이벤트 로그 한 줄(시각이 없으면 '---')
  Tm t;
  bool v;
  now_tm(t, v);
  storage_hal::log_append(log_line(v, t.year, t.mon, t.day, t.hour, t.min, g_state.bootNo, millis() / 1000, msg.c_str()));
}

static std::string clock_text() {  // 지금 시각 "09:35"(RTC가 유효하지 않으면 "--:--")
  Tm t;
  bool v;
  now_tm(t, v);
  char b[8];
  if (v) snprintf(b, sizeof(b), "%02d:%02d", t.hour, t.min);
  else snprintf(b, sizeof(b), "--:--");
  return b;
}

static std::string weekday_text(const Tm& t) {
  const int idx = (int)(((tm_to_epoch(t) / 86400) + 4) % 7);  // 1970-01-01은 목요일, 일요일=0
  return std::string(texts::Weekdays).substr(idx * 3, 3);
}

static bool is_meeting(const std::string& wavPath) { return is_meeting_path(wavPath); }

// 아직 보낼 것(전송 안 됨, 충돌 아님)의 개수
static int count_pending() {
  int n = 0;
  for (const auto& f : storage_hal::scan())
    if (!f.sent && !storage_hal::is_conflict(f.path)) n++;
  return n;
}

static void show(bool fast = false) { display_hal::show(g_frame, fast); }

static void draw_error_screen(const char* title, const char* line, ErrorIcon icon) {
  g_ui.forceIdle();
  draw_error(g_frame, title, line, icon);
  show();
  feedback::led_flash_green();  // 오류: 초록 빠른 3번(이 보드의 LED는 초록뿐)
}

static void redraw_idle(int justSent = 0) {  // justSent>0이면 마지막 줄을 "방금 N건 전송"으로(전송 직후 화면)
  g_ui.forceIdle();
  Tm t;
  bool valid;
  now_tm(t, valid);
  char date[16], week[16], time[8], last[32];
  if (valid) {
    snprintf(date, sizeof(date), "%02d/%02d", t.mon, t.day);
    snprintf(week, sizeof(week), "(%s)", weekday_text(t).c_str());
    snprintf(time, sizeof(time), "%02d:%02d", t.hour, t.min);
  } else {
    snprintf(date, sizeof(date), "--/--");
    snprintf(week, sizeof(week), "(-)");
    snprintf(time, sizeof(time), "--:--");
  }
  last[0] = 0;
  int pending = 0;
  int64_t newest = 0;
  for (const auto& f : storage_hal::scan()) {
    if (!f.sent && !storage_hal::is_conflict(f.path)) pending++;
    if (f.startEpoch > newest) newest = f.startEpoch;
  }
  if (newest > 0) {
    const Tm lt = epoch_to_tm(newest);
    snprintf(last, sizeof(last), "%s %02d:%02d", texts::LastPrefix, lt.hour, lt.min);
  }
  static std::string sent;
  if (justSent > 0) {
    sent = format_just_sent(justSent);
    snprintf(last, sizeof(last), "%s", sent.c_str());
  }
  static std::string sdText;
  const uint64_t sdFree = storage_hal::free_bytes();  // 느리므로 한 번만 읽는다
  sdText = format_capacity(sdFree, g_cfg.sampleRate);
  draw_idle(g_frame, IdleInfo{pending, battery_percent(power_hal::battery_mv()), date, week, time, last, sdText.c_str(), sd_state(sdFree) != SdState::Ok, g_cfg.dualServerButtons, g_cfg.uploadEnabled ? g_wifi : WifiState::Unknown});
  show();
  feedback::led_off();
  g_drawnDay = valid ? tm_to_epoch(t) / 86400 : 0;
  g_drawnPending = pending;
}

static std::string time_label(int64_t epoch, int64_t nowE) {
  if (epoch <= 0) return "--:--";
  const Tm t = epoch_to_tm(epoch);
  const int64_t today = nowE / 86400, day = epoch / 86400;
  char b[24];
  if (nowE > 0 && day == today) snprintf(b, sizeof(b), "%02d:%02d", t.hour, t.min);
  else if (nowE > 0 && day == today - 1) snprintf(b, sizeof(b), "%s %02d:%02d", texts::Yesterday, t.hour, t.min);
  else snprintf(b, sizeof(b), "%d/%d %d:%02d", t.mon, t.day, t.hour, t.min);  // 오래된 날짜는 0을 빼 줄 폭을 아낀다
  return b;
}

static void draw_list_page() {
  const int pages = page_count((int)g_list.size());
  if (g_listPage >= pages) g_listPage = 0;
  const auto idx = page_indices((int)g_list.size(), g_listPage);
  static std::string times[6], durs[6];
  ListRow rows[6];
  const int64_t nowE = now_epoch();
  int n = 0;
  for (int i : idx) {
    const SdFile& f = g_list[i];
    times[n] = time_label(f.startEpoch, nowE);
    durs[n] = format_duration(f.size > 44 ? (uint32_t)((f.size - 44) / (g_cfg.sampleRate * 2)) : 0);
    const int state = storage_hal::is_conflict(f.path) ? 3 : (f.sent ? 0 : 1);
    rows[n] = ListRow{is_meeting(f.path) ? 'm' : 'p', times[n].c_str(), durs[n].c_str(), state, i == g_playingIndex};
    n++;
  }
  static std::string stamp;
  stamp = clock_text();
  draw_list(g_frame, rows, n, (int)g_list.size(), stamp == "--:--" ? "" : stamp.c_str(), g_listPage, pages, g_cfg.dualServerButtons);
  show();
}

static void open_list() {
  feedback::open_list_sound();  // 두 버튼 방식 모두 목록 진입을 소리로 알린다
  g_list = storage_hal::scan();
  std::sort(g_list.begin(), g_list.end(), [](const SdFile& a, const SdFile& b) { return a.startEpoch > b.startEpoch; });
  g_listPage = 0;
  g_counter.reset();
  g_pageCounter.reset();
  draw_list_page();
}

static void play_item(int n) {
  const auto idx = page_indices((int)g_list.size(), g_listPage);
  if (n < 1 || n > (int)idx.size()) return;
  feedback::beep(n);
  if (playback_hal::play(g_list[idx[n - 1]].path, g_cfg.playVolume)) {
    g_playingIndex = idx[n - 1];
    g_wasPlaying = true;  // 아주 짧은 재생도 종료 화면을 예약한다
    feedback::led_green();
    draw_list_page();
  }
}

static void write_activity() {
  const int64_t e = now_epoch();
  if (e > 0) g_state.lastActivityEpoch = e;
  storage_hal::write_state(g_state);
}

// 마지막 사용 시각을 모르면(0) 시각이 유효해진 순간으로 채운다(7일 규칙이 바로 걸리지 않도록)
static void fix_last_activity() {
  if (g_state.lastActivityEpoch == 0) {
    const int64_t e = now_epoch();
    if (e > 0) {
      g_state.lastActivityEpoch = e;
      storage_hal::write_state(g_state);
    }
  }
}

// ---------- 업로드 ----------
static void upload_body() {
  g_uploadOk = g_uploadFail = g_uploadConflict = 0;
  g_uploadNoNet = false;
  g_uploadPinFailure = PinFailure::None;
  const ServerCfg& timeServer = !g_cfg.personal.url.empty() ? g_cfg.personal : g_cfg.meeting;
  if (!net_hal::connect(g_cfg, 15000, abort_cb)) {
    g_uploadNoNet = true;
    g_wifi = WifiState::Failed;
    return;
  }
  g_wifi = WifiState::Ok;  // 아래에서 서버 확인이 실패하면 Failed로 바꾼다
  std::string src;
  net_hal::sync_time(timeServer, kDevHttp, src, abort_cb);
  // 서버마다 따로 확인한다(한쪽이 죽어도 다른 쪽은 올린다): -1 모름, 0 안 됨, 1 됨, 2 토큰 거부, 3 지문 오류
  int reach[2] = {-1, -1};
  auto files = storage_hal::scan();
  std::sort(files.begin(), files.end(), [](const SdFile& a, const SdFile& b) { return a.startEpoch < b.startEpoch; });
  int total = 0;
  for (const auto& f : files)
    if (!f.sent && !storage_hal::is_conflict(f.path)) total++;
  g_fileCount = total;
  g_fileIdx = 0;
  for (const auto& f : files) {
    if (f.sent || storage_hal::is_conflict(f.path)) continue;
    if (g_abortUpload) break;
    const bool meeting = is_meeting(f.path);
    const ServerCfg& srv = meeting ? g_cfg.meeting : g_cfg.personal;
    if (srv.url.empty()) continue;
    int& r = reach[meeting ? 1 : 0];
    if (r == 2 || r == 3) continue;  // 이 서버는 토큰 또는 지문이 거부됨
    if (r < 0) {
      PinFailure failure;
      r = net_hal::internet_ok(srv, kDevHttp, &failure) ? 1 : 0;
      if (failure != PinFailure::None) {
        g_uploadPinFailure = failure;
        logev(pin_failure_text(failure));
        g_uploadFail++;
        g_wifi = WifiState::Failed;
        r = 3;
        continue;
      }
    }
    if (r == 0) {
      g_wifi = WifiState::Failed;
      g_uploadNoNet = true;
      continue;
    }
    g_fileIdx = g_fileIdx + 1;
    g_progDone = 0;
    g_progBase = UINT64_MAX;
    g_progTotal = f.size;
    g_fileStartMs = millis();
    g_fileMode = meeting ? 'm' : 'p';
    g_fileDurS = f.size > 44 ? (uint32_t)((f.size - 44) / (g_cfg.sampleRate * 2)) : 0;
    const UpResult res = upload_recording(srv, meeting ? "meeting" : "personal", f.path, kDevHttp, &g_abortUpload,
                                          [](uint64_t d, uint64_t t) {
                                            if (g_progBase == UINT64_MAX) {  // 첫 보고 = 시작 위치. 시간도 여기서 다시 센다(해시 계산 시간 제외)
                                              g_progBase = d;
                                              g_fileStartMs = millis();
                                            }
                                            g_progDone = d;
                                            g_progTotal = t;
                                          });
    logev("up res=" + std::to_string((int)res) + " " + f.path);
    if (res == UpResult::Ok) {
      g_uploadOk++;
    } else if (res == UpResult::Aborted) {
      break;
    } else if (res == UpResult::Conflict) {
      storage_hal::mark_conflict(f.path);  // SD에 보관하고 다시 시도하지 않는다
      g_uploadConflict++;
    } else {
      g_uploadFail++;
      if (res == UpResult::PinMismatch || res == UpResult::PinInvalid || res == UpResult::PinMissing) {
        g_uploadPinFailure = res == UpResult::PinMismatch ? PinFailure::Mismatch :
                             (res == UpResult::PinInvalid ? PinFailure::Invalid : PinFailure::MissingCertificate);
        logev(pin_failure_text(g_uploadPinFailure));
        reach[meeting ? 1 : 0] = 3;
        g_wifi = WifiState::Failed;
      }
      if (res == UpResult::AuthFail) reach[meeting ? 1 : 0] = 2;  // 토큰이 거부됐다: 이 서버의 나머지 파일은 건너뛴다(파일마다 해시 계산과 401 반복 방지)
      if (res == UpResult::NoNet || res == UpResult::TlsFail) {
        g_wifi = WifiState::Failed;
        g_uploadNoNet = true;
        break;
      }
    }
  }
}

static void upload_task(void*) {
  upload_body();  // 소멸자가 있는 객체는 vTaskDelete 전에 정리되도록 함수 안에 둔다
  net_hal::off();
  g_uploading = false;
  g_uploadDone = true;
  vTaskDelete(nullptr);
}

// 전송 진행 화면(약 1분마다): 진행 막대, 전송한 양, 속도, 남은 시간, 몇 번째 녹음
static void draw_upload_progress() {
  static char size[40], file[16], line[48];
  static std::string eta, rate;
  const uint64_t done = g_progDone, total = g_progTotal;
  const uint64_t base = (g_progBase == UINT64_MAX || g_progBase > done) ? 0 : g_progBase;
  UploadProgress p = upload_progress(done, total, millis() - g_fileStartMs);
  const UploadProgress q = upload_progress(done - base, total - base, millis() - g_fileStartMs);
  p.rateBps = q.rateBps;  // 퍼센트는 전체 기준, 속도·남은 시간은 이번에 보낸 양 기준
  p.etaSec = q.etaSec;
  snprintf(size, sizeof(size), "%s / %s", format_mb(done).c_str(), format_mb(total).c_str());
  snprintf(file, sizeof(file), "%d / %d", (int)g_fileIdx, (int)g_fileCount);
  snprintf(line, sizeof(line), "%s%s%s", g_fileMode == 'm' ? "회의" : "개인", texts::Separator, format_duration(g_fileDurS).c_str());
  eta = format_eta(p.etaSec);
  rate = format_rate(p.rateBps);
  static std::string stamp;
  stamp = clock_text();
  draw_uploading(g_frame, texts::UploadingTitle, UploadView{total > 0 ? p.pct : -1, size, rate.c_str(), eta.c_str(), file, line, stamp == "--:--" ? "" : stamp.c_str()});
  show();
}

static void start_upload(bool manual) {
  if (g_uploading || !g_cfg.uploadEnabled || g_ui.state() == UiState::Recording) {
    if (manual && !g_cfg.uploadEnabled) draw_error_screen(texts::ConfigCheck, texts::ConfigCheckLine, ErrorIcon::Warning);
    return;
  }
  if (!manual && !power_hal::usb_present() && battery_percent(power_hal::battery_mv()) < 30) return;  // 배터리만이면 30% 이상에서만
  if (count_pending() == 0) {
    if (manual) redraw_idle();
    return;
  }
  g_abortUpload = false;
  g_uploading = true;
  g_uploadDone = false;
  g_uploadManual = manual;
  g_ui.forceIdle();
  g_progDone = g_progTotal = 0;
  g_fileIdx = g_fileCount = 0;
  draw_uploading(g_frame, texts::UploadingTitle, UploadView{-1, "", "", "", "", "", ""});  // 준비 중(해시 계산·연결)
  show();
  g_lastProgDraw = millis();
  power_hal::set_cpu_mhz(160);  // Wi-Fi·TLS는 80MHz보다 160MHz가 안정적이고 빠르다
  if (xTaskCreatePinnedToCore(upload_task, "upload", 16384, nullptr, 2, nullptr, 0) != pdPASS) {
    g_uploading = false;
    power_hal::set_cpu_mhz(80);
    redraw_idle();  // 전송 작업을 시작하지 못했으면 준비 화면을 남기지 않는다
  }
}

// 새 녹음이 우선이다. 진행 중인 업로드는 잠깐 멈추도록 알리고, 그래도 안 끝나면 Wi-Fi를 꺼서 요청을 빨리 실패시킨다(기다리지 않는다).
static void abort_upload() {
  if (!g_uploading) return;
  g_abortUpload = true;
  const uint32_t t0 = millis();
  while (g_uploading && millis() - t0 < 2000) delay(20);
  if (g_uploading) net_hal::off();
}

// ---------- 녹음 ----------
// 녹음 중 화면: 경과 시간(큰 글씨)과 "시작 09:10 · 09:35 기준". 배터리 경고 단계면 노란 띠를 함께 그린다.
static void draw_recording_now() {
  static std::string elapsed, info;
  elapsed = format_elapsed(recorder_hal::elapsedS());
  info = std::string(texts::StartWord) + " " + g_rec.startText + texts::Separator + clock_text() + texts::AsOf;
  const char* warnTitle = g_recBattLevel == BattLevel::Ok ? nullptr : texts::BatteryWarnTitle;
  const char* warnLine = g_recBattLevel == BattLevel::Critical ? texts::BatteryWarnCritical : (g_recBattLevel == BattLevel::Low ? texts::BatteryWarnLow : nullptr);
  draw_recording(g_frame, RecordingView{g_rec.mode, elapsed.c_str(), info.c_str(), (int)recorder_hal::markerCount(), warnTitle, warnLine, g_cfg.dualServerButtons});
  show();
}

static void start_recording(Mode mode) {
  const uint32_t mv = power_hal::battery_mv();
  const BattPolicy bp = battery_policy(mv);
  if (bp == BattPolicy::ShutDown) {
    draw_error_screen(texts::BatteryLow, texts::BatteryLowLine, ErrorIcon::Battery);
    const uint32_t t0 = millis();
    while (display_hal::busy() && millis() - t0 < 40000) delay(100);
    power_hal::full_off();
    return;
  }
  if (bp == BattPolicy::BlockNewRecording) {
    draw_error_screen(texts::BatteryLow, texts::BlockedBattery, ErrorIcon::Battery);
    return;
  }
  if (!storage_hal::ensure_mounted()) {  // 카드를 뽑았다 꽂았다면 다시 마운트
    draw_error_screen(texts::SdMissing, texts::CannotRecord, ErrorIcon::Sd);
    return;
  }
  const uint64_t freeBytes = storage_hal::free_bytes();  // f_getfree는 큰 카드에서 느리므로 한 번만
  if (freeBytes == 0) {
    draw_error_screen(texts::SdMissing, texts::CannotRecord, ErrorIcon::Sd);
    return;
  }
  if (sd_state(freeBytes) == SdState::BlockNew) {
    draw_error_screen(texts::SdFull, texts::SdFullBlock, ErrorIcon::Sd);  // 시작 전이므로 "마쳤어요"가 아니라 "할 수 없어요"
    return;
  }
  abort_upload();
  bool valid;
  Tm t;
  now_tm(t, valid);
  const char modeCh = mode == Mode::Meeting ? 'm' : 'p';
  std::string base;
  for (uint32_t seq = 0; seq < 100; seq++) {
    base = rec_base_path(valid, t, modeCh, g_state.bootNo, valid ? seq : g_unsyncedSeq++);
    // 이전 녹음의 흔적(.json/.sent/.sha/.conflict)이 남아 있어도 새 녹음으로 착각하지 않도록 모두 확인
    if (!storage_hal::exists(base + ".wav") && !storage_hal::exists(base + ".json") && !storage_hal::exists(base + ".sent") &&
        !storage_hal::exists(base + ".sha") && !storage_hal::exists(base + ".conflict"))
      break;
  }
  g_rec = ActiveRec();
  g_rec.base = base;
  g_rec.wavPath = base + ".wav";
  g_rec.mode = mode;
  uint32_t r[4] = {esp_random(), esp_random(), esp_random(), esp_random()};
  g_rec.meta.mode = modeCh;
  g_rec.meta.recordingId = recording_id_hex(r);
  g_rec.meta.deviceId = g_cfg.deviceId;
  g_rec.meta.timeValid = valid;
  g_rec.meta.startIso = valid ? iso_kst(t) : "";
  g_rec.meta.sampleRate = g_cfg.sampleRate;
  g_rec.meta.agcOn = g_cfg.agc;
  g_rec.meta.micGainDb = g_cfg.micGainDb;
  g_rec.meta.fwVersion = FW_VERSION;
  feedback::led_green();
  feedback::recording_start_sound();  // 안내음이 끝난 다음 마이크를 연다.
  if (!recorder_hal::start(g_rec.wavPath, g_cfg.sampleRate, g_cfg.micGainDb, g_cfg.agc, freeBytes)) {
    draw_error_screen(texts::SdMissing, texts::CannotRecord, ErrorIcon::Sd);
    return;
  }
  g_ui.onRecordingStarted(millis());
  logev(std::string("rec start ") + (mode == Mode::Meeting ? "meeting " : "personal ") + g_rec.base);
  feedback::led_blink(true);
  power_hal::set_cpu_mhz(kRecordCpuMhz);
  g_recBattLevel = BattLevel::Ok;
  g_stopHits = g_shutHits = 0;
  g_lastRecBattMs = millis();
  char st[8];
  if (valid) snprintf(st, sizeof(st), "%02d:%02d", t.hour, t.min);
  else snprintf(st, sizeof(st), "--:--");
  g_rec.startText = st;
  g_lastRecDrawMin = 0;
  draw_recording_now();
  g_lastInputMs = millis();
  g_sleepAfterUpload = false;
}

static void stop_recording(bool lowBattery = false) {
  feedback::led_blink(false);
  RecResult r = recorder_hal::stop();
  power_hal::set_cpu_mhz(80);  // 녹음이 끝나면 대기 속도로
  g_ui.onRecordingStopped();
  g_rec.meta.durationS = r.durationS;
  g_rec.meta.agcMeanGain = r.agcMeanGain;
  g_rec.meta.markersS = r.markersS;
  g_rec.meta.droppedBytes = r.droppedBytes;
  storage_hal::write_meta(g_rec.base, g_rec.meta);
  logev("rec stop " + g_rec.base + " dur=" + std::to_string(r.durationS) + " dropped=" + std::to_string(r.droppedBytes) + (r.sdFull ? " sdfull" : "") + (r.sdError ? " sderr" : "") + (lowBattery ? " lowbatt" : ""));
  write_activity();
  feedback::recording_stop_sound(r.droppedBytes > 0);  // 샘플이 빠졌다면 종료음 뒤에 경고음을 덧붙인다.
  g_lastInputMs = millis();
  if (lowBattery) {  // 배터리가 바닥나기 전에 파일을 마무리했다: 알리고 끈다(전송·정리는 하지 않는다)
    draw_error_screen(texts::BatteryLow, texts::BatteryStopped, ErrorIcon::Battery);
    return;
  }
  if (r.sdFull) draw_error_screen(texts::SdFull, texts::SdFullLine, ErrorIcon::Sd);
  else if (r.sdError) draw_error_screen(texts::SdMissing, texts::CannotRecord, ErrorIcon::Sd);
  else redraw_idle();
  storage_hal::cleanup(g_cfg.keepDays, g_cfg.keepDaysMeeting, now_epoch());
  start_upload(false);
}

// 녹음 중 배터리: 20%에서 미리 알리고, 8%에서 한 번 더, 3400mV 이하면 파일을 마무리하고 끈다
static void off_now();
static void check_recording_battery() {
  const BattLevel lv = battery_level(power_hal::battery_mv());
  g_stopHits = lv == BattLevel::Stop ? g_stopHits + 1 : 0;
  if (g_stopHits >= 2) {  // 순간 전압 강하 한 번으로 회의 녹음을 끊지 않도록 두 번 연속일 때만
    g_stopHits = 0;
    stop_recording(true);
    off_now();
    return;
  }
  if (lv > g_recBattLevel) {
    g_recBattLevel = lv;
    draw_recording_now();  // 경과 시간과 함께 노란 경고 띠
    feedback::led_blink_period(200);  // LED를 빠르게 깜빡여 알린다(녹음 중에는 스피커를 쓸 수 없다)
  }
}

// ---------- 전원 ----------
static bool g_seenBoot = false, g_seenPwr = false;  // 화면 갱신을 기다리는 동안 눌린 버튼(타이머로 깬 중 누른 버튼을 놓치지 않으려고)
static void wait_display() {
  const uint32_t t0 = millis();
  while (display_hal::busy() && millis() - t0 < 45000) {
    if (digitalRead(hw::kBtnBoot) == LOW) g_seenBoot = true;
    if (digitalRead(hw::kBtnPwr) == LOW) g_seenPwr = true;
    delay(50);
  }
}

static void sleep_now() {
  wait_display();
  write_activity();
  power_hal::deep_sleep(24 * 3600);
}

static void off_now() {
  wait_display();
  write_activity();
  power_hal::full_off();
}

// ---------- 설정 모드 ----------
static void enter_setup_mode() {
  Serial.println("[setup] enter");
  power_hal::set_cpu_mhz(160);
  const auto showScreen = [](const char* ssid, const char* pass, const char* url) {
    draw_setup(g_frame, ssid, pass, url);
    show();
  };
  bool released = false;  // 누르고 있던 버튼을 한 번 뗀 뒤의 누름만 취소로 센다(화면은 바로 띄운다)
  const auto cancel = [&released]() {
    const bool down = digitalRead(hw::kBtnBoot) == LOW || digitalRead(hw::kBtnPwr) == LOW;
    if (!down) released = true;
    return down && released;
  };
  // 설정 페이지의 녹음 관리: 최근 60건 보기와 삭제(요청 경로는 실제 목록과 대조한다)
  setup_hal::RecHooks hooks;
  hooks.rows = []() {
    auto files = storage_hal::scan();
    std::sort(files.begin(), files.end(), [](const SdFile& a, const SdFile& b) { return a.startEpoch > b.startEpoch; });
    std::vector<RecRow> rows;
    const int64_t nowE = now_epoch();
    for (const auto& f : files) {
      if (rows.size() >= 60) break;
      const uint32_t secs = f.size > 44 ? (uint32_t)((f.size - 44) / (g_cfg.sampleRate * 2)) : 0;
      const std::string label = time_label(f.startEpoch, nowE) + " · " + (is_meeting(f.path) ? "회의" : "개인") + " · " + format_duration(secs);
      rows.push_back(RecRow{f.path, label, f.sent, storage_hal::is_conflict(f.path)});
    }
    return rows;
  };
  hooks.remove = [](const std::vector<std::string>& ids) {
    std::vector<std::string> known;
    for (const auto& f : storage_hal::scan()) known.push_back(f.path);
    int n = 0;
    for (const auto& p : validate_delete_ids(ids, known))
      if (storage_hal::remove_recording(p)) {
        logev("deleted via setup page: " + p);
        n++;
      }
    return n;
  };
  hooks.status = []() {
    SetupStatus st;
    st.fw = FW_VERSION;
    st.deviceId = g_cfg.deviceId;
    const uint32_t mv = power_hal::battery_mv();
    st.battery = std::to_string(mv) + "mV (" + std::to_string(battery_percent(mv)) + "%)";
    st.sd = format_capacity(storage_hal::free_bytes(), g_cfg.sampleRate);
    st.pending = std::to_string(count_pending()) + "건";
    st.cfgErr = g_cfgErr;
    Tm t;
    bool v;
    now_tm(t, v);
    char b[24];
    if (v) snprintf(b, sizeof(b), "%04d-%02d-%02d %02d:%02d", t.year, t.mon, t.day, t.hour, t.min);
    else snprintf(b, sizeof(b), "아직 맞추지 않았어요");
    st.nowText = b;
    return st;
  };
  hooks.resolve = [](const std::string& id) {
    std::vector<std::string> known;
    for (const auto& f : storage_hal::scan()) known.push_back(f.path);
    const auto ok = validate_delete_ids({id}, known);
    return ok.empty() ? std::string() : ok[0];
  };
  hooks.log = []() {  // 기록의 끝 16KB
    std::string all;
    if (!storage_hal::read_text("/log.txt", all)) return std::string("(기록 없음)");
    return all.size() > 16384 ? all.substr(all.size() - 16384) : all;
  };
  hooks.setClock = [](const Tm& kst) {
    const bool ok = rtc_hal::set(kst);
    if (ok) logev("clock set from phone");
    return ok;
  };
  const setup_hal::Result r = setup_hal::run(g_cfg, kDevHttp, showScreen, cancel, &hooks);
  Serial.printf("[setup] result=%d (0 saved, 1 cancelled, 2 timeout)\n", (int)r);
  if (r == setup_hal::Result::Saved) {
    wait_display();
    storage_hal::load_config(g_cfg, g_cfgErr, kDevHttp);  // 재시작하지 않고 SD의 새 설정을 다시 읽는다(배터리 전원 유지 핀 문제 방지)
    logev("setup saved");
  }
  g_ui.setDualServerButtons(g_cfg.dualServerButtons);
  power_hal::set_cpu_mhz(80);
  write_activity();  // 설정을 만진 것도 사용 기록(폰 시각으로 시계가 크게 바뀌어도 7일 규칙이 바로 걸리지 않게)
  g_awaitRelease = true;
  g_lastInputMs = millis();
  redraw_idle();
}

// ---------- 동작 처리 ----------
static void handle(const Action& a) {
  switch (a.type) {
    case ActType::StartRecording: start_recording(a.mode); break;
    case ActType::StopRecording: stop_recording(); break;
    case ActType::AddMarker:
      recorder_hal::addMarker();
      feedback::led_flash_green();  // 눌렸다는 확인(녹음 중에는 스피커를 쓸 수 없다)
      break;
    case ActType::OpenList: open_list(); break;
    case ActType::CloseList: redraw_idle(); break;
    case ActType::PowerOff: off_now(); break;
    case ActType::SendNow: start_upload(true); break;
    case ActType::PageKey: g_pageCounter.onShort(millis()); break;
    case ActType::SelectItem: g_counter.onShort(millis()); break;
    case ActType::None: break;
  }
}

// ---------- 시작 ----------
static void housekeeping() {
  const int recovered = storage_hal::recover_orphans(g_cfg.deviceId, g_cfg.agc);
  storage_hal::cleanup(g_cfg.keepDays, g_cfg.keepDaysMeeting, now_epoch());
  g_housekeeping = false;
  Serial.printf("[boot] housekeeping recovered=%d\n", recovered);
}

void begin() {
  power_hal::early_init();
  power_hal::set_cpu_mhz(80);  // 대기 중에는 80MHz(녹음은 시작할 때 160MHz로 올린다)
  Serial.begin(115200);
  for (int i = 0; i < 2 && !storage_hal::mount(); i++) delay(200);
  g_state = storage_hal::read_state();
  g_state.bootNo++;
  if (power_hal::wake_cause() == WakeCause::PowerOn) fwupdate_hal::try_sd_update(power_hal::battery_mv());  // 파일이 있을 때만 동작
  storage_hal::load_config(g_cfg, g_cfgErr, kDevHttp);
  g_ui.setDualServerButtons(g_cfg.dualServerButtons);
  display_hal::begin();
  const WakeCause c = power_hal::wake_cause();
  logev(std::string("boot ") + FW_VERSION + " wake=" + std::to_string((int)c));
  Serial.printf("[boot] recorder %s boot#%u wake=%d cfg=%s\n", FW_VERSION, (unsigned)g_state.bootNo, (int)c, g_cfgErr.empty() ? "ok" : g_cfgErr.c_str());
  g_awaitRelease = digitalRead(hw::kBtnBoot) == LOW || digitalRead(hw::kBtnPwr) == LOW;
  g_lastInputMs = millis();

  if (c == WakeCause::Timer) {
    storage_hal::write_state(g_state);
    PowerInputs in{(uint64_t)now_epoch(), (uint64_t)g_state.lastActivityEpoch, 999999, false, false};
    if (in.nowEpochS == 0) in.nowEpochS = in.lastActivityEpochS;
    if (power_decide(in) == PowerAction::FullOff || battery_policy(power_hal::battery_mv()) == BattPolicy::ShutDown) power_hal::full_off();  // 7일 미사용 또는 배터리 바닥
    // 하루에 한 번 확인: 날짜나 전송 대기 건수가 달라졌을 때만 대기 화면을 다시 그린다(달라진 게 없으면 그대로 둔다)
    if (idle_needs_refresh(g_drawnDay, g_drawnPending, now_epoch(), count_pending())) {
      redraw_idle();
      wait_display();
    }
    if (g_seenBoot || g_seenPwr) {  // 화면을 갱신하는 동안 버튼을 눌렀다면 잠들지 않고 녹음을 시작한다
      g_awaitRelease = digitalRead(hw::kBtnBoot) == LOW || digitalRead(hw::kBtnPwr) == LOW;
      if (!g_seenBoot && !g_cfg.dualServerButtons) handle(g_ui.onGesture(millis(), Btn::Pwr, Gesture::Short));
      else start_recording(g_seenBoot ? Mode::Personal : Mode::Meeting);
      g_housekeeping = true;
      return;
    }
    if (digitalRead(hw::kBtnBoot) == LOW || digitalRead(hw::kBtnPwr) == LOW) {  // 화면 갱신이 없던 날에도 지금 눌려 있으면 녹음을 시작한다
      g_awaitRelease = true;
      if (digitalRead(hw::kBtnBoot) != LOW && !g_cfg.dualServerButtons) handle(g_ui.onGesture(millis(), Btn::Pwr, Gesture::Short));
      else start_recording(digitalRead(hw::kBtnBoot) == LOW ? Mode::Personal : Mode::Meeting);
      g_housekeeping = true;
      return;
    }
    power_hal::deep_sleep(24 * 3600);
  }
  if (c == WakeCause::Boot || c == WakeCause::Pwr) {
    if (c == WakeCause::Pwr && !g_cfg.dualServerButtons) handle(g_ui.onGesture(millis(), Btn::Pwr, Gesture::Short));
    else start_recording(c == WakeCause::Boot ? Mode::Personal : Mode::Meeting);
    storage_hal::write_state(g_state);
    g_housekeeping = true;  // 파일 목록 훑기는 녹음이 끝난 뒤에
  } else {
    storage_hal::write_state(g_state);
    write_activity();  // 사용자가 켠 것 자체가 사용 기록이다(7일 자동 꺼짐 뒤 켰을 때 곧바로 다시 꺼지지 않게)
    housekeeping();
    if (!g_cfgErr.empty()) draw_error_screen(texts::ConfigCheck, texts::ConfigCheckLine, ErrorIcon::Warning);  // 설정 문제는 켤 때 한 번 알린다
    else redraw_idle();
  }
}

void tick() {
  const uint32_t now = millis();
  const bool boot = digitalRead(hw::kBtnBoot) == LOW, pwr = digitalRead(hw::kBtnPwr) == LOW;
  if (boot || pwr) g_lastInputMs = now;
  const ButtonEvent ev = g_buttons.update(now, boot, pwr);
  if (g_awaitRelease) {
    if (!boot && !pwr) g_awaitRelease = false;  // 깨우려고 누른 버튼을 뗄 때까지 입력 무시
  } else if (ev.has) {
    if (playback_hal::playing()) playback_hal::stop();
    else handle(g_ui.onGesture(now, ev.btn, ev.gesture));
  }
  if (g_combo.update(now, boot, pwr) && g_ui.state() == UiState::Idle && !g_uploading && !playback_hal::playing() && !g_awaitRelease) enter_setup_mode();
  if (g_ui.state() == UiState::List) {
    const int n = g_counter.poll(now);
    if (n > 0) play_item(n);
    const int pk = display_hal::busy() ? 0 : g_pageCounter.poll(now);  // 갱신 중에는 세지 않고 두었다가 끝난 뒤 처리
    if (pk > 0) {
      const int pages = page_count((int)g_list.size());
      g_listPage = pk == 1 ? next_page(g_listPage, pages) : prev_page(g_listPage, pages);
      draw_list_page();
    }
  }
  if (g_ui.state() == UiState::Recording && recorder_hal::stoppedByError()) stop_recording();
  if (g_ui.state() == UiState::Recording && recorder_hal::elapsedS() >= kMaxRecordS) {  // 깜빡 잊은 녹음(주머니 속)이 배터리·SD를 다 쓰지 않도록
    logev("rec auto-stop: max length");
    stop_recording();
  }
  if (g_ui.state() == UiState::Recording) {  // 5분마다 경과 시간·기준 시각 갱신(갱신 중이면 다음 틱에 다시 시도)
    const int min = (int)(recorder_hal::elapsedS() / 60);
    if (min > 0 && min % 5 == 0 && min != g_lastRecDrawMin && !display_hal::busy()) {
      g_lastRecDrawMin = min;
      draw_recording_now();
    }
  }
  if (g_ui.state() == UiState::Recording && now - g_lastRecBattMs >= 15000) {
    g_lastRecBattMs = now;
    check_recording_battery();
  }
  if (g_uploading && g_ui.state() == UiState::Idle && g_progTotal > 0 && now - g_lastProgDraw >= 60000 && !display_hal::busy()) {
    g_lastProgDraw = now;
    draw_upload_progress();  // 약 1분마다 진행 화면 갱신(갱신 한 번이 약 20초)
  }

  const bool playing = playback_hal::playing();
  if (g_wasPlaying && !playing) {
    feedback::led_off();
    g_playingIndex = -1;
    if (g_ui.state() == UiState::List) draw_list_page();  // 정지·종료 시 재생 표시를 지운다
  }
  g_wasPlaying = playing;

  if (g_uploadDone) {
    g_uploadDone = false;
    power_hal::set_cpu_mhz(g_ui.state() == UiState::Recording ? kRecordCpuMhz : 80);  // 업로드를 멈추고 녹음을 시작했다면 녹음 속도 유지
    fix_last_activity();  // 첫 시각 보정 직후 7일 규칙이 바로 걸리지 않게
    if (g_ui.state() != UiState::Recording) {
      if (g_uploadOk > 0 && g_uploadFail == 0 && g_uploadConflict == 0) {
        redraw_idle(g_uploadOk);  // 별도의 "전송 완료" 화면 대신 대기 화면에 "방금 N건 전송": 절전 중 오래 남는 화면이 쓸모 있게
        g_sleepAfterUpload = true;  // 끝나면 바로 절전(스펙 5.7.2)
      } else if (g_uploadNoNet || g_uploadFail > 0 || g_uploadConflict > 0) {
        // 전송이 끝났으므로 자동 전송 실패도 준비·진행 화면에서 벗어나야 한다.
        if (g_uploadManual && g_uploadPinFailure != PinFailure::None) {
          g_ui.forceIdle();
          draw_error_screen(pin_failure_text(g_uploadPinFailure), texts::PinCheckLine, ErrorIcon::Warning);
        } else if (g_uploadManual && g_uploadNoNet) {
          g_ui.forceIdle();
          draw_pending(g_frame, count_pending(), g_cfg.dualServerButtons);
          show();
        } else {
          redraw_idle();  // 전송 대기·충돌 상태를 다시 표시한다
        }
        g_lastInputMs = now - (300000 - 180000);  // 연결이 안 되면 3분 뒤 절전
      } else {
        redraw_idle();
      }
    }
  }

  if (now - g_lastBattMs > 30000) {
    g_lastBattMs = now;
    g_shutHits = battery_policy(power_hal::battery_mv()) == BattPolicy::ShutDown ? g_shutHits + 1 : 0;
    if (g_shutHits >= 2) {  // 두 번 연속일 때만(순간 강하 방지)
      if (g_ui.state() == UiState::Recording) stop_recording(true);  // 녹음 중이라도 보호 종료 전에 마무리해 파일을 지킨다
      off_now();
    }
  }

  if (g_housekeeping && g_ui.state() == UiState::Idle && !g_uploading) housekeeping();
  if (g_sleepAfterUpload && g_ui.state() == UiState::Idle && !g_uploading && !playing && !g_awaitRelease) {
    g_sleepAfterUpload = false;
    sleep_now();
  }
  if (g_ui.state() != UiState::Recording && !playing && !g_uploading && !g_awaitRelease) {
    PowerInputs in{(uint64_t)now_epoch(), (uint64_t)g_state.lastActivityEpoch, now - g_lastInputMs, false, false};
    if (in.nowEpochS == 0) in.nowEpochS = in.lastActivityEpochS;
    const PowerAction act = power_decide(in);
    if (act == PowerAction::FullOff) off_now();
    else if (act == PowerAction::DeepSleep) sleep_now();
  }
  diag::poll();
}

// ---------- 진단 ----------
void diag_cfg() {
  Serial.printf("[diag] wifi=%u personal=%s agc=%d rate=%u gain=%d upload=%d id=%s err=%s\n", (unsigned)g_cfg.wifi.size(),
                g_cfg.personal.url.c_str(), g_cfg.agc, (unsigned)g_cfg.sampleRate, g_cfg.micGainDb, g_cfg.uploadEnabled, g_cfg.deviceId.c_str(),
                g_cfgErr.c_str());
}
void diag_rec(int sec, int hz) {
  (void)hz;
  start_recording(Mode::Personal);
  const uint32_t t0 = millis();
  while (recorder_hal::isRecording() && millis() - t0 < (uint32_t)sec * 1000) delay(50);
  if (recorder_hal::isRecording() || recorder_hal::stoppedByError()) stop_recording();
  Serial.printf("[diag] rec done meta=%s\n", g_rec.base.c_str());
}
void diag_stop() {
  if (recorder_hal::isRecording()) stop_recording();
}
void diag_screen(const char* name) {
  const std::string n = name;
  if (n == "idle") redraw_idle();
  else if (n == "rec") { draw_recording(g_frame, RecordingView{Mode::Personal, "0:25", "시작 09:10 · 09:35 기준", 2, nullptr, nullptr}); show(); }
  else if (n == "upl") { draw_uploading(g_frame, texts::UploadingTitle, UploadView{62, "49MB / 79MB", "41KB/s", "약 12분 남음", "2 / 3", "회의 · 41:08", "09:35"}); show(); }
  else if (n == "done") { draw_uploaded(g_frame, 2); show(); }
  else if (n == "pend") { draw_pending(g_frame, 2); show(); }
  else if (n == "list") open_list();
  else if (n == "sd") draw_error_screen(texts::SdMissing, texts::CannotRecord, ErrorIcon::Sd);
  else if (n == "batt") draw_error_screen(texts::BatteryLow, texts::BatteryLowLine, ErrorIcon::Battery);
}
void diag_lastactivity(int daysAgo) {
  g_state.lastActivityEpoch = now_epoch() - (int64_t)daysAgo * 86400;
  storage_hal::write_state(g_state);
  Serial.printf("[diag] lastActivity set %d days ago\n", daysAgo);
}
void diag_timerwake() {
  PowerInputs in{(uint64_t)now_epoch(), (uint64_t)g_state.lastActivityEpoch, 999999, false, false};
  const PowerAction a = power_decide(in);
  Serial.printf("[diag] timerwake decision=%d (0 none,1 sleep,2 off)\n", (int)a);
  if (a == PowerAction::FullOff) off_now();
}
void diag_resend() {
  for (const auto& f : storage_hal::scan()) storage_hal::unmark_sent(f.path);
  start_upload(true);
}
}  // namespace app
