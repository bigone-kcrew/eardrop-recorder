#include "diag.h"

#include <Arduino.h>

#include "../app/app.h"
#include "../core/config.h"
#include "../core/timeutil.h"
#include "feedback.h"
#include "playback_hal.h"
#include "power_hal.h"
#include "recorder_hal.h"
#include "rtc_hal.h"
#include "storage_hal.h"

namespace diag {
static String g_line;

static void help() {
  Serial.println("[diag] cfg | scan | sent <n> | cleanup | recover | rtc | rtcclear | led green|off | beep <n> | play <n>");
  Serial.println("[diag] rec <sec> [hz] | mark | stop | screen idle|rec|upl|done|pend|list|sd|batt | battmv <mv|0>");
  Serial.println("[diag] lastactivity <daysAgo> | timerwake | resend | sha <n>");
}

static bool busy_recording(const char* what) {
  if (!recorder_hal::isRecording()) return false;
  Serial.printf("[diag] %s refused while recording\n", what);  // 녹음 중인 파일을 복구·해시하면 손상되거나 잘못된 캐시가 남는다
  return true;
}

static void handle(const String& cmd) {
  int n = 0;
  if (cmd == "help") help();
  else if (cmd == "cfg") app::diag_cfg();
  else if (cmd == "scan") {
    auto v = storage_hal::scan();
    for (size_t i = 0; i < v.size(); i++) Serial.printf("[diag] #%u %s %llu bytes sent=%d\n", (unsigned)i, v[i].path.c_str(), (unsigned long long)v[i].size, v[i].sent);
    Serial.printf("[diag] total=%u free=%lluMB\n", (unsigned)v.size(), (unsigned long long)(storage_hal::free_bytes() / kMB));
  } else if (sscanf(cmd.c_str(), "sent %d", &n) == 1) {
    auto v = storage_hal::scan();
    if (n >= 0 && n < (int)v.size()) Serial.println(storage_hal::mark_sent(v[n].path) ? "[diag] marked" : "[diag] fail");
  } else if (sscanf(cmd.c_str(), "sha %d", &n) == 1) {
    if (busy_recording("sha")) return;
    auto v = storage_hal::scan();
    if (n >= 0 && n < (int)v.size()) Serial.printf("[diag] sha256 %s\n", storage_hal::compute_sha256(v[n].path).c_str());
  } else if (cmd == "cleanup") { if (busy_recording("cleanup")) return; Serial.printf("[diag] cleaned %d\n", storage_hal::cleanup()); }
  else if (cmd == "recover") { if (busy_recording("recover")) return; Serial.printf("[diag] recovered=%d\n", storage_hal::recover_orphans("", false)); }
  else if (cmd == "rtc") {
    Tm t;
    bool valid = false;
    if (rtc_hal::read(t, valid)) Serial.printf("[diag] rtc %04d-%02d-%02d %02d:%02d:%02d valid=%d\n", t.year, t.mon, t.day, t.hour, t.min, t.sec, valid);
    else Serial.println("[diag] rtc read failed");
  } else if (cmd == "rtcclear") { rtc_hal::invalidate(); Serial.println("[diag] rtc invalidated"); }
  else if (cmd == "led green") feedback::led_green();
  else if (cmd == "led off") feedback::led_off();
  else if (sscanf(cmd.c_str(), "beep %d", &n) == 1) feedback::beep(n);
  else if (sscanf(cmd.c_str(), "play %d", &n) == 1) {
    auto v = storage_hal::scan();
    if (n >= 0 && n < (int)v.size()) Serial.println(playback_hal::play(v[n].path) ? "[diag] playing" : "[diag] busy");
  } else if (cmd.startsWith("rec ")) {
    int sec = 10, hz = 16000;
    sscanf(cmd.c_str(), "rec %d %d", &sec, &hz);
    app::diag_rec(sec, hz);
  } else if (cmd == "mark") recorder_hal::addMarker();
  else if (cmd == "stop") app::diag_stop();
  else if (cmd.startsWith("screen ")) app::diag_screen(cmd.substring(7).c_str());
  else if (sscanf(cmd.c_str(), "battmv %d", &n) == 1) { power_hal::set_battery_override((uint32_t)n); Serial.printf("[diag] battery override %d\n", n); }
  else if (sscanf(cmd.c_str(), "lastactivity %d", &n) == 1) app::diag_lastactivity(n);
  else if (cmd == "timerwake") app::diag_timerwake();
  else if (cmd == "resend") app::diag_resend();
  else Serial.println("[diag] unknown, try: help");
}

void poll() {
  while (Serial.available()) {
    const char c = (char)Serial.read();
    if (c == '\n' || c == '\r') {
      if (g_line.length()) handle(g_line);
      g_line = "";
    } else if (g_line.length() < 120) {
      g_line += c;
    }
  }
}
}  // namespace diag
