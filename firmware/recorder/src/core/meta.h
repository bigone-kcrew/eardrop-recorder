// 녹음 파일 경로 규칙과 메타 JSON(스펙 5.3).
#pragma once
#include <cstdint>
#include <string>
#include <vector>

struct Tm {
  int year, mon, day, hour, min, sec;
};

struct RecMeta {
  char mode = 'p';  // 'p' 개인, 'm' 회의
  std::string recordingId, deviceId, startIso;
  bool timeValid = false;
  bool recovered = false;
  uint32_t durationS = 0, sampleRate = 16000;
  bool agcOn = true;
  float agcMeanGain = 1.0f;
  int micGainDb = 36;
  std::vector<uint32_t> markersS;
  uint32_t droppedBytes = 0;
  std::string sha256, fwVersion;
};

std::string meta_to_json(const RecMeta&);
std::string recording_id_hex(const uint32_t r[4]);  // 소문자 16진수 32자
std::string iso_kst(const Tm& t);                   // "2026-12-04T06:59:00+09:00"

// 확장자 없는 경로. 시각이 유효하면 /rec/YYYY/MM/YYYYMMDD-HHMMSS-<p|m>[-seq], 아니면 /rec/unsynced/b<부팅번호>-<일련번호>-<p|m>.
std::string rec_base_path(bool timeValid, const Tm& t, char mode, uint32_t bootNo, uint32_t seq);
