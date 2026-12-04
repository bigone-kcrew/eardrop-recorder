#include "meta.h"

#include <cstdio>

static std::string esc(const std::string& s) {
  std::string o;
  for (unsigned char c : s) {
    if (c == '"') o += "\\\"";
    else if (c == '\\') o += "\\\\";
    else if (c < 0x20) { char b[8]; std::snprintf(b, sizeof(b), "\\u%04x", c); o += b; }
    else o += (char)c;
  }
  return o;
}

static std::string q(const std::string& s) { return "\"" + esc(s) + "\""; }

std::string recording_id_hex(const uint32_t r[4]) {
  char b[40];
  std::snprintf(b, sizeof(b), "%08x%08x%08x%08x", (unsigned)r[0], (unsigned)r[1], (unsigned)r[2], (unsigned)r[3]);
  return b;
}

std::string iso_kst(const Tm& t) {
  char b[40];
  std::snprintf(b, sizeof(b), "%04d-%02d-%02dT%02d:%02d:%02d+09:00", t.year, t.mon, t.day, t.hour, t.min, t.sec);
  return b;
}

std::string rec_base_path(bool timeValid, const Tm& t, char mode, uint32_t bootNo, uint32_t seq) {
  char b[96];
  if (!timeValid) {
    std::snprintf(b, sizeof(b), "/rec/unsynced/b%u-%u-%c", (unsigned)bootNo, (unsigned)seq, mode);
    return b;
  }
  std::snprintf(b, sizeof(b), "/rec/%04d/%02d/%04d%02d%02d-%02d%02d%02d-%c", t.year, t.mon, t.year, t.mon, t.day, t.hour, t.min, t.sec, mode);
  std::string p = b;
  if (seq > 0) p += "-" + std::to_string(seq);
  return p;
}

std::string meta_to_json(const RecMeta& m) {
  char num[32];
  std::string o = "{";
  o += "\"recording_id\":" + q(m.recordingId);
  o += std::string(",\"mode\":") + (m.mode == 'm' ? "\"meeting\"" : "\"personal\"");
  o += ",\"device_id\":" + q(m.deviceId);
  o += ",\"start\":" + q(m.startIso);
  o += std::string(",\"time_valid\":") + (m.timeValid ? "true" : "false");
  o += ",\"duration_s\":" + std::to_string(m.durationS);
  o += ",\"sample_rate\":" + std::to_string(m.sampleRate);
  std::snprintf(num, sizeof(num), "%.2f", (double)m.agcMeanGain);
  o += std::string(",\"agc\":{\"on\":") + (m.agcOn ? "true" : "false") + ",\"mean_gain\":" + num + "}";
  o += ",\"mic_gain_db\":" + std::to_string(m.micGainDb);
  o += ",\"markers\":[";
  for (size_t i = 0; i < m.markersS.size(); i++) {
    if (i) o += ",";
    o += std::to_string(m.markersS[i]);
  }
  o += "]";
  o += ",\"dropped_bytes\":" + std::to_string(m.droppedBytes);
  o += std::string(",\"recovered\":") + (m.recovered ? "true" : "false");
  o += ",\"sha256\":" + q(m.sha256);
  o += ",\"fw_version\":" + q(m.fwVersion);
  o += "}";
  return o;
}
