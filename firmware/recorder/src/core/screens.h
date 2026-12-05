// 화면 그리기(시안: design/screens_sheet.png). 모든 함수는 프레임을 새로 채운다.
#pragma once
#include "framebuffer.h"
#include "ui_state.h"

// 마지막 Wi-Fi 연결 시도의 결과(실시간 상태가 아님: 대기 중 Wi-Fi는 꺼져 있고 화면은 사건 때만 다시 그린다)
enum class WifiState { Unknown, Ok, Failed };

struct IdleInfo {
  int pendingCount;
  int batteryPct;
  const char* dateText;  // 큰 글씨, 예: "12/04"
  const char* weekText;  // 날짜 옆 요일, 예: "(금)"
  const char* timeText;  // 상단에 작게 "09:10 기준"으로만 표시(e-paper는 저절로 갱신되지 않아 큰 시계는 틀린 시각을 보여 준다)
  const char* lastText;  // 예: "마지막 08:52"
  const char* sdText;    // 예: "SD 14.7GB · 약 137시간" (format_capacity)
  bool sdWarn = false;   // 남은 공간 300MB 미만: 용량 줄을 노란 띠로
  bool dualServerButtons = true;
  WifiState wifi = WifiState::Unknown;  // 상단 Wi-Fi 아이콘: Unknown=막대 3개 윤곽선, Ok=막대 3개(채움), Failed=막대 3개+빨간 사선
};
// 전송 중 화면에 보여 줄 값(약 1분마다 갱신). pct<0이면 아직 진행 정도를 모름(준비 중).
struct UploadView {
  int pct;
  const char* sizeText;  // "49.0 / 79MB"
  const char* rateText;  // "41KB/s"
  const char* etaText;   // "약 12분 남음"
  const char* fileText;  // "2 / 3" (몇 번째 녹음)
  const char* lineText;  // "회의 · 41:08"
  const char* timeText;  // 갱신한 시각 "09:35"(아래 띠에 "09:35 기준"). 비면 안내 문구
};
struct ListRow {
  char mode;  // 'p' 개인, 'm' 회의
  const char* time;
  const char* dur;
  int state;  // 0 완료, 1 대기, 2 전송중, 3 충돌(서버와 recording_id 충돌, SD에 보관)
  bool playing = false;
};
enum class ErrorIcon { Sd, Battery, Warning };

void draw_idle(Frame4&, const IdleInfo&);
// 녹음 중 화면: 큰 글씨는 경과 시간, 작은 줄은 "시작 09:10 · 09:35 기준"(갱신한 시각). warnTitle이 있으면 아래쪽 버튼 안내 대신 노란 배터리 경고 띠.
struct RecordingView {
  Mode mode;
  const char* elapsedText;  // format_elapsed
  const char* infoText;
  int markerCount;
  const char* warnTitle;
  const char* warnLine;
  bool dualServerButtons = true;
};
void draw_recording(Frame4&, const RecordingView& v);
void draw_uploading(Frame4&, const char* title, const UploadView& v);
void draw_uploaded(Frame4&, int count);
void draw_pending(Frame4&, int count, bool dualServerButtons = true);
// 목록 줄의 시각 글자 크기(14 또는 12): 길이 글자(12px, 오른쪽 148 정렬)와 겹치지 않는 가장 큰 크기
int list_time_px(const Frame4& f, const char* time, const char* dur);
void draw_list(Frame4&, const ListRow* rows, int n, int total, const char* timeText = "", int page = 0, int pages = 1, bool dualServerButtons = true);  // 머리에 "09:35 기준 · 3/23쪽"  // 한 화면 최대 6줄
constexpr int kSetupQrX = 12, kSetupQrY = 36, kSetupQrScale = 3;  // QR 위치·확대(모듈 1개 = 3픽셀)
void draw_setup(Frame4&, const char* ssid, const char* pass, const char* url);  // 설정 모드 안내
void draw_error(Frame4&, const char* title, const char* line, ErrorIcon icon);  // line의 '\n'은 두 줄
