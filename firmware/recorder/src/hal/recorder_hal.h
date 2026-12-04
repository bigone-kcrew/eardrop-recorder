// 녹음 엔진: 마이크 읽기 → 링 버퍼(1MB, PSRAM) → SD 쓰기(별도 작업). 헤더는 10초마다 갱신.
#pragma once
#include <stdint.h>

#include <string>
#include <vector>

struct RecResult {
  bool ok = false;
  uint32_t bytes = 0;         // SD에 쓴 PCM 바이트
  uint32_t droppedBytes = 0;  // 링 버퍼가 가득 차서 버린 양
  uint32_t durationS = 0;
  float agcMeanGain = 1.0f;
  std::vector<uint32_t> markersS;
  bool sdError = false;       // 쓰기 실패
  bool sdFull = false;        // 남은 용량 20MB 미만으로 스스로 종료
};

namespace recorder_hal {
// freeBytes: 시작 시점의 SD 남은 용량(호출 측이 한 번만 구해 넘긴다. f_getfree는 큰 카드에서 느리다)
bool start(const std::string& wavPath, uint32_t sampleRate, int micGainDb, bool agcOn, uint64_t freeBytes);
void addMarker();               // 녹음 시작부터의 초를 기록
uint32_t markerCount();
RecResult stop();               // 남은 데이터를 쓰고 헤더를 마감
bool isRecording();
bool stoppedByError();          // 쓰기 실패·용량 부족으로 스스로 멈췄는가(앱이 stop()으로 마무리해야 함)
uint32_t elapsedS();
}  // namespace recorder_hal
