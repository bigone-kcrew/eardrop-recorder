#include "format.h"

#include <cstdio>

#include "texts.h"

static const uint64_t kMiB = 1024ull * 1024;
static const uint64_t kGiB = 1024 * kMiB;

UploadProgress upload_progress(uint64_t done, uint64_t total, uint32_t elapsedMs) {
  UploadProgress p{0, 0, -1};
  if (total > 0) p.pct = (int)(done >= total ? 100 : done * 100 / total);
  if (elapsedMs > 0 && done > 0) {
    p.rateBps = (uint32_t)(done * 1000 / elapsedMs);
    if (total <= done) p.etaSec = 0;
    else if (p.rateBps > 0) p.etaSec = (int)((total - done) / p.rateBps);
  } else if (total > 0 && done >= total) {
    p.etaSec = 0;
  }
  return p;
}

std::string format_mb(uint64_t bytes) {
  char b[24];
  if (bytes >= kGiB) std::snprintf(b, sizeof(b), "%.1fGB", (double)bytes / kGiB);
  else if (bytes >= 100 * kMiB) std::snprintf(b, sizeof(b), "%uMB", (unsigned)(bytes / kMiB));
  else if (bytes >= 10 * kMiB) std::snprintf(b, sizeof(b), "%.1fMB", (double)bytes / kMiB);
  else if (bytes >= kMiB) std::snprintf(b, sizeof(b), "%.1fMB", (double)bytes / kMiB);
  else std::snprintf(b, sizeof(b), "%.1fMB", (double)bytes / kMiB);
  std::string s = b;
  // 10MB 이상 100MB 미만의 정수(예: "79.0MB")는 소수점을 뗀다
  if (bytes >= 10 * kMiB && bytes < 100 * kMiB && s.size() > 4 && s.compare(s.size() - 4, 4, ".0MB") == 0) s = s.substr(0, s.size() - 4) + "MB";
  return s;
}

std::string format_rate(uint32_t bps) {
  char b[24];
  if (bps >= 1024 * 1024) std::snprintf(b, sizeof(b), "%.1fMB/s", (double)bps / (1024 * 1024));
  else std::snprintf(b, sizeof(b), "%uKB/s", (unsigned)(bps / 1024));
  return b;
}

std::string format_eta(int sec) {
  if (sec < 0) return texts::Calculating;
  if (sec < 60) return texts::LessThanMinute;
  const int mins = (sec + 59) / 60;  // 올림
  if (sec >= 3600) {
    const int h = sec / 3600, m = (sec % 3600 + 59) / 60;
    return std::string(texts::About) + std::to_string(h + m / 60) + texts::Hour + " " + std::to_string(m % 60) + texts::Minute + texts::EtaLeft;
  }
  return std::string(texts::About) + std::to_string(mins) + texts::Minute + texts::EtaLeft;
}

std::string format_capacity(uint64_t freeBytes, uint32_t rate) {
  if (freeBytes == 0 || rate == 0) return texts::SdCheck;
  char b[48];
  std::string size;
  if (freeBytes >= 100 * kGiB) { std::snprintf(b, sizeof(b), "%uGB", (unsigned)(freeBytes / kGiB)); size = b; }
  else if (freeBytes >= kGiB) { std::snprintf(b, sizeof(b), "%.1fGB", (double)freeBytes / kGiB); size = b; }
  else { std::snprintf(b, sizeof(b), "%uMB", (unsigned)(freeBytes / kMiB)); size = b; }
  const uint64_t secs = freeBytes / ((uint64_t)rate * 2);
  std::string t;
  if (secs >= 3600) t = std::string(texts::About) + std::to_string(secs / 3600) + texts::Hour;
  else t = std::string(texts::About) + std::to_string(secs / 60) + texts::Minute;
  return "SD " + size + " · " + t;
}

std::string format_elapsed(uint32_t s) {
  char b[16];
  std::snprintf(b, sizeof(b), "%u:%02u", (unsigned)(s / 3600), (unsigned)(s % 3600 / 60));
  return b;
}

std::string log_line(bool timeValid, int y, int mo, int d, int h, int mi, uint32_t bootNo, uint32_t uptimeS, const char* msg) {
  char b[80];
  if (timeValid) std::snprintf(b, sizeof(b), "%04d-%02d-%02d %02d:%02d #%u +%us ", y, mo, d, h, mi, (unsigned)bootNo, (unsigned)uptimeS);
  else std::snprintf(b, sizeof(b), "--- #%u +%us ", (unsigned)bootNo, (unsigned)uptimeS);
  return std::string(b) + msg;
}

std::string format_just_sent(int count) { return std::string(texts::JustSentPrefix) + std::to_string(count) + texts::JustSentSuffix; }
