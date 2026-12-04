#include "policy.h"

#include <algorithm>

int battery_percent(uint32_t mv) {
  static const uint32_t m[] = {3300, 3500, 3650, 3750, 3850, 4000, 4150};
  static const int p[] = {0, 5, 20, 40, 60, 80, 100};
  if (mv <= m[0]) return 0;
  if (mv >= m[6]) return 100;
  for (int i = 0; i < 6; i++) {
    if (mv < m[i + 1]) return p[i] + (int)((int64_t)(p[i + 1] - p[i]) * (mv - m[i]) / (m[i + 1] - m[i]));
  }
  return 100;
}

BattPolicy battery_policy(uint32_t mv) {
  if (mv <= 3300) return BattPolicy::ShutDown;
  if (battery_percent(mv) <= 5) return BattPolicy::BlockNewRecording;
  return BattPolicy::Ok;
}

BattLevel battery_level(uint32_t mv) {
  if (mv <= 3400) return BattLevel::Stop;
  if (mv <= 3530) return BattLevel::Critical;
  if (mv <= 3650) return BattLevel::Low;
  return BattLevel::Ok;
}

SdState sd_state(uint64_t freeBytes) {
  if (freeBytes < 150 * kMB) return SdState::BlockNew;
  if (freeBytes < 300 * kMB) return SdState::Warn;
  return SdState::Ok;
}

bool sd_must_stop_recording(uint64_t freeBytes) { return freeBytes < 20 * kMB; }

std::vector<std::string> pick_deletions(const std::vector<SdFile>& files, uint64_t totalBytes, uint64_t freeBytes) {
  std::vector<std::string> out;
  const uint64_t target = totalBytes / 10;
  if (freeBytes >= target) return out;
  std::vector<const SdFile*> sent;
  for (const auto& f : files)
    if (f.sent) sent.push_back(&f);
  std::sort(sent.begin(), sent.end(), [](const SdFile* a, const SdFile* b) { return a->startEpoch < b->startEpoch; });
  uint64_t freed = freeBytes;
  for (const SdFile* f : sent) {
    if (freed >= target) break;
    out.push_back(f->path);
    freed += f->size;
  }
  return out;
}

bool is_meeting_path(const std::string& wavPath) {
  std::string base = wavPath;
  if (base.size() > 4 && base.compare(base.size() - 4, 4, ".wav") == 0) base.erase(base.size() - 4);
  return base.size() > 1 && (base.back() == 'm' || base.find("-m-") != std::string::npos);
}

std::vector<std::string> pick_expired(const std::vector<SdFile>& files, int64_t nowEpoch, int keepP, int keepM) {
  std::vector<std::string> out;
  if (nowEpoch <= 0) return out;
  for (const auto& f : files) {
    if (!f.sent || f.startEpoch <= 0) continue;
    const int days = is_meeting_path(f.path) ? keepM : keepP;
    if (days > 0 && nowEpoch - f.startEpoch >= (int64_t)days * 86400) out.push_back(f.path);
  }
  return out;
}

PowerAction power_decide(const PowerInputs& in) {
  if (in.recording || in.uploading) return PowerAction::None;
  // 마지막 사용 시각이 0이면(상태 파일이 없거나 시각을 모를 때) 7일 규칙을 쓰지 않는다
  if (in.lastActivityEpochS != 0 && in.nowEpochS >= in.lastActivityEpochS && in.nowEpochS - in.lastActivityEpochS >= 7ull * 86400) return PowerAction::FullOff;
  if (in.idleMs >= 300000) return PowerAction::DeepSleep;
  return PowerAction::None;
}

int page_count(int n, int perPage) {
  if (n <= 0) return 1;
  return (n + perPage - 1) / perPage;
}

std::vector<int> page_indices(int n, int page, int perPage) {
  std::vector<int> out;
  if (page < 0) return out;
  for (int i = page * perPage; i < n && i < (page + 1) * perPage; i++) out.push_back(i);
  return out;
}

int next_page(int page, int pageCount) { return pageCount <= 1 ? 0 : (page + 1) % pageCount; }
int prev_page(int page, int pageCount) { return pageCount <= 1 ? 0 : (page + pageCount - 1) % pageCount; }

bool idle_needs_refresh(int64_t lastDrawnDay, int lastPending, int64_t nowEpoch, int pending) {
  if (pending != lastPending) return true;
  if (nowEpoch == 0) return false;
  return lastDrawnDay == 0 || nowEpoch / 86400 != lastDrawnDay;
}
