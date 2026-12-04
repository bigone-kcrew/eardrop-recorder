#include <string>
#include "check.h"
#include "meta.h"

static RecMeta sample() {
  RecMeta m;
  m.mode = 'p';
  m.recordingId = "0000000100abcdef00000000ffffffff";
  m.deviceId = "rec-01";
  m.startIso = "2026-12-04T06:59:00+09:00";
  m.timeValid = true;
  m.recovered = false;
  m.durationS = 123;
  m.sampleRate = 16000;
  m.agcOn = true;
  m.agcMeanGain = 1.5f;
  m.micGainDb = 36;
  m.markersS = {3, 10};
  m.droppedBytes = 0;
  m.sha256 = "abc";
  m.fwVersion = "0.1.0";
  return m;
}

static void test_valid_time_path() {
  Tm t{2026, 12, 4, 6, 59, 0};
  CHECK_EQ(rec_base_path(true, t, 'p', 3, 0), std::string("/rec/2026/12/20261204-065900-p"));
  CHECK_EQ(rec_base_path(true, t, 'm', 3, 0), std::string("/rec/2026/12/20261204-065900-m"));
}
static void test_same_second_gets_distinct_names() {
  Tm t{2026, 12, 4, 6, 59, 0};
  std::string a = rec_base_path(true, t, 'p', 3, 0);
  std::string b = rec_base_path(true, t, 'p', 3, 1);
  CHECK(a != b);
  CHECK_EQ(b, std::string("/rec/2026/12/20261204-065900-p-1"));
}
static void test_unsynced_path() {
  Tm t{2000, 1, 1, 0, 0, 5};
  CHECK_EQ(rec_base_path(false, t, 'm', 3, 7), std::string("/rec/unsynced/b3-7-m"));
}
static void test_iso_kst() {
  CHECK_EQ(iso_kst(Tm{2026, 12, 4, 6, 59, 0}), std::string("2026-12-04T06:59:00+09:00"));
  CHECK_EQ(iso_kst(Tm{2026, 1, 2, 3, 4, 5}), std::string("2026-01-02T03:04:05+09:00"));
}
static void test_recording_id_hex_32_lowercase() {
  const uint32_t r[4] = {0x1, 0xabcdef, 0, 0xffffffff};
  std::string id = recording_id_hex(r);
  CHECK_EQ(id.size(), (size_t)32);
  CHECK_EQ(id, std::string("0000000100abcdef00000000ffffffff"));
}
static void test_meta_json_exact() {
  const std::string want =
      "{\"recording_id\":\"0000000100abcdef00000000ffffffff\",\"mode\":\"personal\",\"device_id\":\"rec-01\","
      "\"start\":\"2026-12-04T06:59:00+09:00\",\"time_valid\":true,\"duration_s\":123,\"sample_rate\":16000,"
      "\"agc\":{\"on\":true,\"mean_gain\":1.50},\"mic_gain_db\":36,\"markers\":[3,10],\"dropped_bytes\":0,"
      "\"recovered\":false,\"sha256\":\"abc\",\"fw_version\":\"0.1.0\"}";
  CHECK_EQ(meta_to_json(sample()), want);
}
static void test_meta_json_meeting_and_flags() {
  RecMeta m = sample();
  m.mode = 'm';
  m.recovered = true;
  m.timeValid = false;
  m.agcOn = false;
  m.markersS.clear();
  std::string j = meta_to_json(m);
  CHECK(j.find("\"mode\":\"meeting\"") != std::string::npos);
  CHECK(j.find("\"time_valid\":false") != std::string::npos);
  CHECK(j.find("\"recovered\":true") != std::string::npos);
  CHECK(j.find("\"agc\":{\"on\":false") != std::string::npos);
  CHECK(j.find("\"markers\":[]") != std::string::npos);
}
static void test_meta_json_has_recording_id_and_recovered() {
  std::string j = meta_to_json(sample());
  CHECK(j.find("\"recording_id\":\"0000000100abcdef00000000ffffffff\"") != std::string::npos);
  CHECK(j.find("\"recovered\":") != std::string::npos);
}
static void test_meta_json_escapes_strings() {
  RecMeta m = sample();
  m.deviceId = "a\"b\\c\nd";
  std::string j = meta_to_json(m);
  CHECK(j.find("\"device_id\":\"a\\\"b\\\\c\\u000ad\"") != std::string::npos);
}

int main() {
  test_valid_time_path();
  test_same_second_gets_distinct_names();
  test_unsynced_path();
  test_iso_kst();
  test_recording_id_hex_32_lowercase();
  test_meta_json_exact();
  test_meta_json_meeting_and_flags();
  test_meta_json_has_recording_id_and_recovered();
  test_meta_json_escapes_strings();
  return g_failures ? 1 : 0;
}
