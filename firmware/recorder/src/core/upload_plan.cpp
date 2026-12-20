#include "upload_plan.h"

#include <algorithm>

static const uint32_t kMaxChunk = 8u * 1024 * 1024;

Chunk next_chunk(uint64_t totalBytes, uint64_t serverOffset, uint32_t chunkBytes) {
  if (serverOffset >= totalBytes) return Chunk{serverOffset, 0};
  const uint32_t cap = std::min(chunkBytes, kMaxChunk);
  const uint64_t left = totalBytes - serverOffset;
  return Chunk{serverOffset, (uint32_t)std::min<uint64_t>(left, cap)};
}

uint32_t retry_delay_ms(int attempt) {
  if (attempt < 0) attempt = 0;
  if (attempt >= 8) return 300000;
  return std::min<uint32_t>(2000u << attempt, 300000u);
}

std::vector<int> visible_networks(const std::vector<std::string>& configured, const std::vector<std::string>& scanned) {
  std::vector<int> out;
  for (size_t i = 0; i < configured.size(); i++)
    if (std::find(scanned.begin(), scanned.end(), configured[i]) != scanned.end()) out.push_back((int)i);
  return out;
}

bool url_allowed(const std::string& url, bool devHttp) {
  const std::string https = "https://", http = "http://";
  size_t hostStart;
  if (url.compare(0, https.size(), https) == 0) hostStart = https.size();
  else if (devHttp && url.compare(0, http.size(), http) == 0) hostStart = http.size();
  else return false;
  return url.size() > hostStart;
}

void ChunkSizer::onFailure() {
  streak_ = 0;
  if (bytes_ > 256u * 1024) bytes_ /= 2;
}

void ChunkSizer::onSuccess() {
  if (++streak_ >= 3) {
    streak_ = 0;
    if (bytes_ < 4u * 1024 * 1024) bytes_ *= 2;
  }
}
