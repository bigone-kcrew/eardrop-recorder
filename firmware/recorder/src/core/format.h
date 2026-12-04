// 화면에 쓰는 짧은 문자열 만들기: 용량, 속도, 남은 시간, 전송 진행.
#pragma once
#include <cstdint>
#include <string>

struct UploadProgress {
  int pct;           // 0~100
  uint32_t rateBps;  // 지금까지의 평균 속도(바이트/초). 모르면 0
  int etaSec;        // 남은 시간(초). 속도를 모르면 -1
};
UploadProgress upload_progress(uint64_t doneBytes, uint64_t totalBytes, uint32_t elapsedMs);

std::string format_mb(uint64_t bytes);                         // "0.3MB", "12.3MB", "79MB", "1.5GB"
std::string format_rate(uint32_t bytesPerSec);                 // "41KB/s", "1.2MB/s"
std::string format_eta(int seconds);                           // "약 12분 남음", "1분 미만 남음", "계산 중"
// SD 이벤트 로그 한 줄(시각이 유효하면 'YYYY-MM-DD HH:MM', 아니면 '---'; 부팅 번호와 켜진 뒤 초).
std::string log_line(bool timeValid, int y, int mo, int d, int h, int mi, uint32_t bootNo, uint32_t uptimeS, const char* msg);
std::string format_just_sent(int count);                      // "방금 2건 전송"(전송 직후 대기 화면의 마지막 줄)
std::string format_elapsed(uint32_t seconds);                   // 녹음 중 큰 글씨: "1:25" (시:분, 분 단위로 내림)
std::string format_capacity(uint64_t freeBytes, uint32_t sampleRate);  // "SD 14.7GB · 약 137시간" (16비트 모노 기준)
