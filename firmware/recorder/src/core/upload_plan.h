// 이어올리기 계획: 조각 계산, 재시도 간격, 서버 주소 허용 규칙.
#pragma once
#include <cstdint>
#include <string>
#include <vector>

struct Chunk {
  uint64_t offset;
  uint32_t len;  // 0이면 전송 완료
};

// 서버가 확정한 offset부터 다음 조각. 조각은 chunkBytes(기본 4MB)를 넘지 않고 어떤 경우에도 8MB로 제한한다(서버 본문 10MB 미만).
Chunk next_chunk(uint64_t totalBytes, uint64_t serverOffset, uint32_t chunkBytes = 4u * 1024 * 1024);

// 조각 크기 조절: 실패하면 절반(최소 256KB), 연속 3번 성공하면 두 배(최대 4MB)
class ChunkSizer {
 public:
  uint32_t bytes() const { return bytes_; }
  void onFailure();
  void onSuccess();

 private:
  uint32_t bytes_ = 4u * 1024 * 1024;
  int streak_ = 0;
};

uint32_t retry_delay_ms(int attempt);  // 2s, 4s, 8s … 최대 300s

// https만 허용. devHttp(개발 빌드)이면 http도 허용. 호스트가 비면 거부.
// 설정된 Wi-Fi 이름 중 주변 검색 결과에 보이는 것의 위치(설정 순서 = 우선순위). 안 보이는 곳에는 연결을 시도하지 않는다.
std::vector<int> visible_networks(const std::vector<std::string>& configured, const std::vector<std::string>& scanned);
bool url_allowed(const std::string& url, bool devHttp);
