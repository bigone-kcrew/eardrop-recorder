// SD카드: 마운트, 설정, 파일 목록, 메타, 정리, 복구, 상태.
#pragma once
#include <stdint.h>

#include <string>
#include <vector>

#include "../core/config.h"
#include "../core/meta.h"
#include "../core/policy.h"

namespace storage_hal {
struct State {
  int64_t lastActivityEpoch = 0;
  uint32_t bootNo = 0;
};

bool mount();
bool mounted();
bool ensure_mounted();  // 접근이 안 되면 다시 마운트를 시도(카드를 뽑았다 꽂은 경우)
uint64_t free_bytes();
uint64_t total_bytes();
bool mkdirs_for(const std::string& filePath);                         // 파일 경로의 상위 폴더를 만든다
bool load_config(Config& out, std::string& err, bool devHttp);        // /config.json → config_validate
bool write_meta(const std::string& base, const RecMeta& m);           // base + ".json"
bool read_text(const std::string& path, std::string& out);
bool write_text(const std::string& path, const std::string& text);  // 임시 파일에 쓴 뒤 이름을 바꿔 안전하게 교체
std::vector<SdFile> scan();                                           // /rec 아래 *.wav (경로는 .wav 포함)
bool exists(const std::string& path);
bool is_sent(const std::string& wavPath);
void unmark_sent(const std::string& wavPath);                         // <base>.sent 삭제(다시 전송 시험용)
bool is_conflict(const std::string& wavPath);                         // 서버와 recording_id가 충돌한 녹음(<base>.conflict)
bool mark_conflict(const std::string& wavPath);
void clear_sha_cache(const std::string& wavPath);
bool mark_sent(const std::string& wavPath);                           // <base>.sent
bool remove_recording(const std::string& wavPath);                  // wav와 딸린 파일(.json .sent .sha .conflict) 삭제
int cleanup(int keepDaysPersonal = 0, int keepDaysMeeting = 0, int64_t nowEpoch = 0);  // 공간 정리 + 보존 기간 지난 전송 완료본 삭제. 정리한 건수                                                        // 정리한 건수
int recover_orphans(const std::string& deviceId, bool agcOn);          // 메타 없는 wav 복구 건수
std::string compute_sha256(const std::string& path, const volatile bool* abort = nullptr);  // 파일 전체의 해시(느림). 중단되면 ""
std::string base_of(const std::string& wavPath);                      // ".wav" 제거
// 이벤트 로그(/log.txt, 64KB를 넘으면 log.old로 넘기고 새로 시작). 실패해도 조용히 무시한다.
void log_append(const std::string& line);
State read_state();
void write_state(const State&);
}  // namespace storage_hal
