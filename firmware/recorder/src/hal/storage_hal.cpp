#include "storage_hal.h"

#include <Arduino.h>
#include <esp_random.h>
#include <ArduinoJson.h>
#include <SD_MMC.h>

#include <algorithm>
#include <mutex>

#include "../core/sha256.h"
#include "../core/timeutil.h"
#include "../core/wav.h"
#include "hw.h"

namespace storage_hal {
static bool g_mounted = false;

bool mount() {
  if (g_mounted) return true;
  SD_MMC.setPins(hw::kSdClk, hw::kSdCmd, hw::kSdD0);
  g_mounted = SD_MMC.begin("/sdcard", true);  // 1선 모드
  return g_mounted;
}
bool mounted() { return g_mounted; }

bool ensure_mounted() {
  if (g_mounted && SD_MMC.exists("/")) return true;
  if (g_mounted) {
    SD_MMC.end();
    g_mounted = false;
  }
  return mount();
}
uint64_t total_bytes() { return g_mounted ? SD_MMC.totalBytes() : 0; }
uint64_t free_bytes() { return g_mounted ? SD_MMC.totalBytes() - SD_MMC.usedBytes() : 0; }

bool mkdirs_for(const std::string& filePath) {
  if (!g_mounted) return false;
  for (size_t i = 1; i < filePath.size(); i++) {
    if (filePath[i] != '/') continue;
    const std::string dir = filePath.substr(0, i);
    if (!SD_MMC.exists(dir.c_str()) && !SD_MMC.mkdir(dir.c_str())) return false;
  }
  return true;
}

std::string base_of(const std::string& wavPath) {
  if (wavPath.size() > 4 && wavPath.compare(wavPath.size() - 4, 4, ".wav") == 0) return wavPath.substr(0, wavPath.size() - 4);
  return wavPath;
}

bool read_text(const std::string& path, std::string& out) {
  File f = SD_MMC.open(path.c_str(), FILE_READ);
  if (!f) return false;
  out.clear();
  while (f.available()) out.push_back((char)f.read());
  f.close();
  return true;
}

bool load_config(Config& out, std::string& err, bool devHttp) {
  out = Config();
  bool ok = true;
  // 저장 도중 전원이 끊겨 config.json이 없고 config.json.tmp만 남았으면 그것을 쓴다
  const char* cfgPath = (g_mounted && !SD_MMC.exists("/config.json") && SD_MMC.exists("/config.json.tmp")) ? "/config.json.tmp" : "/config.json";
  File f = g_mounted ? SD_MMC.open(cfgPath, FILE_READ) : File();
  if (!f) {
    if (g_mounted && !SD_MMC.exists("/config.json") && !SD_MMC.exists("/config.json.tmp")) out.dualServerButtons = false;
    err = "config.json not found";
    ok = false;
  } else {
    JsonDocument doc;
    DeserializationError e = deserializeJson(doc, f);
    f.close();
    if (e) {
      err = std::string("config.json: ") + e.c_str();
      ok = false;
    } else {
      for (JsonObject w : doc["wifi"].as<JsonArray>()) out.wifi.push_back({w["ssid"] | "", w["pass"] | ""});
      out.personal.url = (const char*)(doc["personal"]["url"] | "");
      out.personal.token = (const char*)(doc["personal"]["token"] | "");
      out.personal.pin = (const char*)(doc["personal"]["pin"] | "");
      out.meeting.url = (const char*)(doc["meeting"]["url"] | "");
      out.meeting.token = (const char*)(doc["meeting"]["token"] | "");
      out.meeting.pin = (const char*)(doc["meeting"]["pin"] | "");
      out.sampleRate = doc["sample_rate"] | 16000;
      out.micGainDb = doc["mic_gain_db"] | 36;
      out.agc = doc["agc"] | true;
      out.dualServerButtons = doc["dual_server_buttons"] | true;
      out.playVolume = doc["play_volume"] | 70;
      out.keepDays = doc["keep_days"] | 0;
      out.keepDaysMeeting = doc["keep_days_meeting"] | 0;
      out.deviceId = (const char*)(doc["device_id"] | "");
    }
  }
  if (out.deviceId.empty()) {
    char b[24];
    snprintf(b, sizeof(b), "rec-%06x", (unsigned)(ESP.getEfuseMac() >> 24) & 0xFFFFFF);
    out.deviceId = b;
  }
  std::string verr;
  config_validate(out, devHttp, verr);
  if (!verr.empty()) err = err.empty() ? verr : err + "; " + verr;
  return ok && verr.empty();
}

bool write_text(const std::string& path, const std::string& text) {
  const std::string tmp = path + ".tmp";
  File f = SD_MMC.open(tmp.c_str(), FILE_WRITE);
  if (!f) return false;
  const size_t w = f.write((const uint8_t*)text.data(), text.size());
  f.close();
  if (w != text.size()) return false;
  if (SD_MMC.exists(path.c_str())) SD_MMC.remove(path.c_str());
  return SD_MMC.rename(tmp.c_str(), path.c_str());
}

static std::mutex g_logMutex;  // 업로드 태스크와 메인 루프가 동시에 기록해도 줄이 겹치지 않게
void log_append(const std::string& line) {
  if (!g_mounted) return;
  std::lock_guard<std::mutex> lock(g_logMutex);
  File f = SD_MMC.open("/log.txt", FILE_READ);
  const size_t sz = f ? f.size() : 0;
  if (f) f.close();
  if (sz > 64 * 1024) {
    if (SD_MMC.exists("/log.old")) SD_MMC.remove("/log.old");
    SD_MMC.rename("/log.txt", "/log.old");
  }
  File w = SD_MMC.open("/log.txt", FILE_APPEND);
  if (!w) return;
  w.println(line.c_str());
  w.close();
}

bool write_meta(const std::string& base, const RecMeta& m) {
  const std::string path = base + ".json", tmp = base + ".json.tmp";
  File f = SD_MMC.open(tmp.c_str(), FILE_WRITE);
  if (!f) return false;
  const std::string j = meta_to_json(m);
  const size_t w = f.write((const uint8_t*)j.data(), j.size());
  f.close();
  if (w != j.size()) return false;
  if (SD_MMC.exists(path.c_str())) SD_MMC.remove(path.c_str());
  return SD_MMC.rename(tmp.c_str(), path.c_str());
}

static int64_t epoch_from_base(const std::string& wavPath) {
  const size_t slash = wavPath.rfind('/');
  const std::string name = wavPath.substr(slash == std::string::npos ? 0 : slash + 1);
  int Y, M, D, h, m, s;
  if (sscanf(name.c_str(), "%4d%2d%2d-%2d%2d%2d", &Y, &M, &D, &h, &m, &s) == 6) return tm_to_epoch(Tm{Y, M, D, h, m, s});
  return 0;
}

bool exists(const std::string& path) { return g_mounted && SD_MMC.exists(path.c_str()); }

void unmark_sent(const std::string& wavPath) { SD_MMC.remove((base_of(wavPath) + ".sent").c_str()); }

bool is_conflict(const std::string& wavPath) { return SD_MMC.exists((base_of(wavPath) + ".conflict").c_str()); }

bool mark_conflict(const std::string& wavPath) {
  File f = SD_MMC.open((base_of(wavPath) + ".conflict").c_str(), FILE_WRITE);
  if (!f) return false;
  f.print("1");
  f.close();
  return true;
}

void clear_sha_cache(const std::string& wavPath) { SD_MMC.remove((base_of(wavPath) + ".sha").c_str()); }

bool is_sent(const std::string& wavPath) { return SD_MMC.exists((base_of(wavPath) + ".sent").c_str()); }

bool mark_sent(const std::string& wavPath) {
  File f = SD_MMC.open((base_of(wavPath) + ".sent").c_str(), FILE_WRITE);
  if (!f) return false;
  f.print("1");
  f.close();
  return true;
}

static void walk(const std::string& dir, std::vector<SdFile>& out) {
  File d = SD_MMC.open(dir.c_str());
  if (!d || !d.isDirectory()) return;
  std::vector<std::string> subdirs;
  for (File f = d.openNextFile(); f; f = d.openNextFile()) {
    std::string p = f.path();
    if (f.isDirectory()) {
      subdirs.push_back(p);
    } else if (p.size() > 4 && p.compare(p.size() - 4, 4, ".wav") == 0) {
      out.push_back({p, (uint64_t)f.size(), false, epoch_from_base(p)});
    }
  }
  d.close();
  for (const auto& s : subdirs) walk(s, out);
}

std::vector<SdFile> scan() {
  std::vector<SdFile> v;
  if (!g_mounted) return v;
  walk("/rec", v);
  for (auto& f : v) f.sent = is_sent(f.path);
  return v;
}

bool remove_recording(const std::string& p) {
  if (!g_mounted) return false;
  const std::string base = base_of(p);
  const bool ok = SD_MMC.remove(p.c_str());
  if (!ok) return false;
  SD_MMC.remove((base + ".json").c_str());
  SD_MMC.remove((base + ".sent").c_str());
  SD_MMC.remove((base + ".sha").c_str());
  SD_MMC.remove((base + ".conflict").c_str());
  return ok;
}

int cleanup(int keepP, int keepM, int64_t nowEpoch) {
  if (!g_mounted) return 0;
  const auto files = scan();
  auto del = pick_expired(files, nowEpoch, keepP, keepM);
  for (const auto& p : pick_deletions(files, total_bytes(), free_bytes()))
    if (std::find(del.begin(), del.end(), p) == del.end()) del.push_back(p);
  for (const auto& p : del) {
    remove_recording(p);
  }
  return (int)del.size();
}

std::string compute_sha256(const std::string& path, const volatile bool* abort) {
  const std::string cache = base_of(path) + ".sha";
  std::string cached;
  if (read_text(cache, cached) && cached.size() == 64) return cached;
  File f = SD_MMC.open(path.c_str(), FILE_READ);
  if (!f) return "";
  Sha256 h;
  static uint8_t buf[16 * 1024];
  const size_t expect = f.size();
  size_t n, got = 0;
  while ((n = f.read(buf, sizeof(buf))) > 0) {
    h.update(buf, n);
    got += n;
    if (abort && *abort) {
      f.close();
      return "";  // 중단: 캐시하지 않는다
    }
  }
  f.close();
  if (got != expect) return "";  // 읽기 오류로 짧게 끝난 해시를 캐시에 남기지 않는다
  const std::string hex = h.hexFinal();
  File c = SD_MMC.open(cache.c_str(), FILE_WRITE);
  if (c) {
    c.print(hex.c_str());
    c.close();
  }
  return hex;
}

int recover_orphans(const std::string& deviceId, bool agcOn) {
  if (!g_mounted) return 0;
  int n = 0;
  for (const auto& f : scan()) {
    const std::string base = base_of(f.path);
    if (SD_MMC.exists((base + ".json").c_str())) continue;
    File w = SD_MMC.open(f.path.c_str(), "r+");
    if (!w) continue;
    uint8_t hdr[44];
    if (w.read(hdr, 44) != 44) { w.close(); continue; }
    WavInfo info = wav_recover(hdr, f.size);
    if (!info.ok) { w.close(); continue; }
    wav_header(hdr, info.sampleRate, info.dataBytes);
    w.seek(0);
    w.write(hdr, 44);
    w.close();
    RecMeta m;
    m.mode = base.size() > 2 && (base.back() == 'm' || base.find("-m") != std::string::npos) ? 'm' : 'p';
    uint32_t r[4] = {esp_random(), esp_random(), esp_random(), esp_random()};
    m.recordingId = recording_id_hex(r);
    m.deviceId = deviceId;
    m.timeValid = f.startEpoch > 0;
    if (m.timeValid) m.startIso = iso_kst(epoch_to_tm(f.startEpoch));
    m.recovered = true;
    m.sampleRate = info.sampleRate;
    m.durationS = info.sampleRate ? info.dataBytes / (info.sampleRate * 2) : 0;
    m.agcOn = agcOn;
    m.fwVersion = "recovered";
    if (write_meta(base, m)) n++;
  }
  return n;
}

State read_state() {
  State s;
  std::string t;
  if (g_mounted && read_text("/state.txt", t)) {
    long long a = 0;
    unsigned b = 0;
    if (sscanf(t.c_str(), "%lld %u", &a, &b) >= 1) {
      s.lastActivityEpoch = a;
      s.bootNo = b;
    }
  }
  return s;
}

void write_state(const State& s) {
  if (!g_mounted) return;
  char b[40];
  snprintf(b, sizeof(b), "%lld %u", (long long)s.lastActivityEpoch, (unsigned)s.bootNo);
  write_text("/state.txt", b);  // 임시 파일에 쓴 뒤 교체: 쓰는 도중 전원이 끊겨도 옛 값이 남는다
}
}  // namespace storage_hal
