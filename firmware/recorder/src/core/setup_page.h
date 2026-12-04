// 설정 모드 웹페이지(스펙 5.8). 저장된 비밀번호·토큰은 페이지에 다시 내보내지 않는다.
#pragma once
#include <cstdint>
#include <string>
#include <vector>

#include "config.h"
#include "meta.h"

std::string html_escape(const std::string& s);
// 녹음 관리 칸의 한 줄. id는 SD의 wav 경로(요청이 오면 실제 목록과 대조한다)
struct RecRow {
  std::string id, label;
  bool sent, conflict;
};
// 페이지 맨 위 "지금 상태"(앱이 보기 좋게 만든 문자열). 읽기 전용
struct SetupStatus {
  std::string fw, deviceId, battery, sd, pending, cfgErr, nowText;
};
// 설정 모드를 켤 때 한 번 훑은 주변 Wi-Fi(2.4GHz). secured = 비밀번호가 있는 망
struct WifiScanEntry {
  std::string ssid;
  int rssi;
  bool secured;
};
// 이름 없는(숨김) 것을 빼고, 같은 이름은 가장 센 것 하나만, 센 순서로 최대 max개
std::vector<WifiScanEntry> wifi_scan_top(const std::vector<WifiScanEntry>& raw, size_t max = 12);
std::string url_encode(const std::string& s);  // 쿼리 값용 퍼센트 인코딩(영숫자 -_.~ 만 그대로)
// 웹으로 올린 펌웨어 확인: 사용자가 적은 sha256(64자리 16진수)과 실제 계산값이 같고 크기가 알맞으면 "", 아니면 사유(한국어)
std::string fw_upload_check(const std::string& declaredSha, const std::string& computedSha, size_t size);
// sha256 파일·입력값을 정리: 앞뒤 공백·BOM·"해시  파일이름" 형식·대문자를 받아 소문자 16진수 64자리로. 형식이 틀리면 ""
std::string normalize_sha256(const std::string& s);
// 폰이 보낸 UTC 초를 한국 시각(Tm)으로 바꾼다. 2025년 이전·범위 밖이면 false
bool phone_time_ok(int64_t utcEpoch, Tm& kst);
// message는 이스케이프해 맨 위에 표시(빈 문자열이면 생략). recs가 비어 있으면 녹음 관리 칸을 그리지 않는다
std::string setup_page_html(const Config& cfg, const std::string& message, const std::vector<RecRow>& recs = {}, const SetupStatus* status = nullptr,
                           const std::string& csrfToken = "",  // 토큰이 있으면 모든 POST 폼(과 시각 맞추기)에 넣는다
                           const std::vector<WifiScanEntry>& scan = {});  // 비어 있으면 '찾지 못했어요' + 직접 입력
// 삭제 요청 중 실제 목록(known)에 있는 것만, 중복 없이 돌려준다
std::vector<std::string> validate_delete_ids(const std::vector<std::string>& requested, const std::vector<std::string>& known);  // message는 이스케이프해 맨 위에 표시(빈 문자열이면 생략)
std::string setup_done_html();
std::string setup_ssid(uint32_t macTail);    // "EARDROP-ABCD"
std::string setup_password(uint32_t a, uint32_t b);  // 8자리 숫자(QR로 입력하므로 외울 필요가 없고, 손으로 칠 때도 쉽다)

// Read-only machine status: no config object, passwords or server tokens can enter this response.
std::string setup_status_json(const std::string& deviceId, const std::string& firmware, uint32_t batteryMv, const std::string& csrf);
// Unknown (0) or low battery is unsafe for both web and SD firmware updates.
bool fw_update_battery_ok(uint32_t batteryMv);
