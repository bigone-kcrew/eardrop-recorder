// 배터리·SD·전원·목록 쪽수 정책(스펙 5.6, 5.7.4~5.7.7). 순수 함수.
#pragma once
#include <cstdint>
#include <string>
#include <vector>

static const uint64_t kMB = 1024ull * 1024;

int battery_percent(uint32_t mv);  // 전압표 보간: 3300=0, 3500=5, 3650=20, 3750=40, 3850=60, 4000=80, 4150=100
enum class BattPolicy { Ok, BlockNewRecording, ShutDown };
BattPolicy battery_policy(uint32_t mv);  // 5% 이하 새 녹음 차단, 3300mV 이하 완전 꺼짐

// 녹음 도중의 배터리 단계(미리 알리고, 꺼지기 전에 스스로 마무리하기 위한 것)
enum class BattLevel { Ok, Low /* 20% 이하 */, Critical /* 약 8% 이하 */, Stop /* 3400mV 이하(약 2%): 지금 마무리 */ };
BattLevel battery_level(uint32_t mv);

enum class SdState { Ok, Warn, BlockNew };
SdState sd_state(uint64_t freeBytes);              // <150MB 차단, <300MB 경고
bool sd_must_stop_recording(uint64_t freeBytes);   // <20MB

struct SdFile {
  std::string path;
  uint64_t size;
  bool sent;
  int64_t startEpoch;
};
// 남은 용량이 전체의 10%가 될 때까지 전송 완료분만 오래된 순으로 고른다. 미전송분은 절대 고르지 않는다.
std::vector<std::string> pick_deletions(const std::vector<SdFile>& files, uint64_t totalBytes, uint64_t freeBytes);

enum class PowerAction { None, DeepSleep, FullOff };
struct PowerInputs {
  uint64_t nowEpochS, lastActivityEpochS;
  uint32_t idleMs;
  bool recording, uploading;
};
// 전송 완료본 중 보존 기간(개인/회의 일수, 0=끔)이 지난 것. 미전송·시각 모름은 절대 고르지 않고, 지금 시각을 모르면(0) 아무것도 고르지 않는다.
// 개인/회의 구분은 경로가 "-m.wav"로 끝나는가로 한다.
// 경로가 회의 녹음("…-m.wav", 같은 분에 겹쳐 번호가 붙은 "…-m-1.wav")인가
bool is_meeting_path(const std::string& wavPath);
std::vector<std::string> pick_expired(const std::vector<SdFile>& files, int64_t nowEpoch, int keepDaysPersonal, int keepDaysMeeting);
PowerAction power_decide(const PowerInputs&);  // 녹음·업로드 중 None, 7일 미사용 FullOff, 5분 무입력 DeepSleep

int page_count(int n, int perPage = 6);                     // 0건이어도 1쪽
std::vector<int> page_indices(int n, int page, int perPage = 6);
int next_page(int page, int pageCount);  // 마지막 쪽에서 한 번 더 넘기면 첫 쪽으로
int prev_page(int page, int pageCount);  // 첫 쪽에서 이전으로 가면 마지막 쪽으로

// 하루 한 번 깨어났을 때 대기 화면을 다시 그릴지: 날짜(에포크/86400)가 바뀌었거나 전송 대기 건수가 달라졌을 때만.
// lastDrawnDay==0이면 한 번도 그린 적이 없다. nowEpoch==0이면 시각을 모르므로 건수만 비교한다.
bool idle_needs_refresh(int64_t lastDrawnDay, int lastPending, int64_t nowEpoch, int pending);
