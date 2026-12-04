// 서버 응답 해석(순수 함수). HTTP 상태 코드만 믿지 않고 본문의 값(ok, received, offset, upload_id)을 확인한다.
// 200이어도 본문이 약속한 JSON이 아니면 받은 것으로 치지 않는다(프록시·만료된 앱의 대체 페이지 방지).
#pragma once
#include <cstdint>
#include <string>

// 평평한 JSON 객체에서 키를 찾는 아주 작은 해석기(서버 응답 전용). 형식이 다르면 false.
bool json_u64(const std::string& body, const char* key, uint64_t& out);
bool json_bool(const std::string& body, const char* key, bool& out);
bool json_str(const std::string& body, const char* key, std::string& out);

enum class Step {
  Advance,   // 다음 조각으로 (offset = 서버가 받았다고 한 위치)
  Resync,    // offset으로 되돌아가 그 위치부터 다시
  Restart,   // 만료(410): start부터 다시
  Retry,     // 일시 오류: 잠시 뒤 같은 요청 재시도
  Done,      // 수신 완료(ack)
  Auth,      // 401/403
  Conflict,  // 같은 recording_id에 다른 내용(409 id_conflict)
  Fail       // 더 시도해도 소용없음
};

struct Decision {
  Step step;
  uint64_t offset;
};
struct StartReply {
  Step step;
  std::string uploadId;
  uint64_t offset;
  bool done;
};

StartReply decide_start(int httpCode, const std::string& body, uint64_t totalBytes);
Decision decide_put(int httpCode, const std::string& body, uint64_t triedOffset, uint32_t triedLen);
Decision decide_finish(int httpCode, const std::string& body, uint64_t totalBytes);
