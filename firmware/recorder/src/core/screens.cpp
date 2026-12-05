#include "screens.h"

#include "qr.h"
#include "setup_page.h"
#include "texts.h"

#include <cstdio>
#include <cstring>
#include <string>

static void battery_icon(Frame4& f, int x, int y, int pct, Color c) {
  f.drawRect(x, y, 22, 11, c);
  f.fillRect(x + 22, y + 3, 3, 5, c);
  const int w = 16 * pct / 100;
  if (w > 0) f.fillRect(x + 3, y + 3, w, 5, c);
}

// Wi-Fi 아이콘(14x10): 오름차순 막대 3개. Unknown은 윤곽선만(아직 시도 없음), Ok는 채움, Failed는 채움+빨간 사선.
static void wifi_icon(Frame4& f, int x, int y, WifiState s) {
  if (s == WifiState::Unknown) {
    f.drawRect(x, y + 6, 4, 4, Black);
    f.drawRect(x + 5, y + 3, 4, 7, Black);
    f.drawRect(x + 10, y, 4, 10, Black);
    return;
  }
  f.fillRect(x, y + 6, 4, 4, Black);
  f.fillRect(x + 5, y + 3, 4, 7, Black);
  f.fillRect(x + 10, y, 4, 10, Black);
  if (s == WifiState::Failed) f.drawLine(x - 1, y + 11, x + 14, y - 1, Red, 2);
}

static void status_bar(Frame4& f, const char* left, int pct) {
  f.drawText(6, 10, left, 12, Black);
  char b[8];
  std::snprintf(b, sizeof(b), "%d%%", pct);
  f.drawText(170, 10, b, 12, Black, Align::Right);
  battery_icon(f, 174, 5, pct, Black);
}

// 글자가 들어간 사각 칩. 오른쪽 끝 x를 돌려준다.
static int chip(Frame4& f, int x, int y, const char* s, Color bg, Color fg, int px, bool outline = false) {
  const int w = f.textWidth(s, px) + 8;
  f.fillRect(x, y, w, 17, bg);
  if (outline) f.drawRect(x, y, w, 17, Black);
  f.drawText(x + 4, y + 8, s, px, fg);
  return x + w;
}

// 한 줄이 196px 안에 들어가는 가장 큰 글자 크기
static int fit_px(Frame4& f, const char* s, int maxPx) {
  const int sizes[] = {16, 14, 12};
  for (int px : sizes)
    if (px <= maxPx && f.textWidth(s, px) <= 196) return px;
  return 12;
}

// 노란 경고 삼각형과 안쪽 가운데의 느낌표(글자가 아니라 막대와 점으로 그려 위치가 흔들리지 않는다)
static void warning_triangle(Frame4& f, int cx, int topY, int baseY, int halfW, bool outline) {
  f.fillTriangle(cx, topY, cx + halfW, baseY, cx - halfW, baseY, Yellow);
  if (outline) {
    f.drawLine(cx, topY, cx + halfW, baseY, Black, 2);
    f.drawLine(cx + halfW, baseY, cx - halfW, baseY, Black, 2);
    f.drawLine(cx - halfW, baseY, cx, topY, Black, 2);
  }
  const int h = baseY - topY;
  const int barW = h >= 70 ? 8 : 6;
  f.fillRect(cx - barW / 2, topY + h * 40 / 100, barW, h * 34 / 100, Black);
  f.fillCircle(cx, topY + h * 80 / 100, h >= 70 ? 4 : 3, Black);
}

void draw_idle(Frame4& f, const IdleInfo& in) {
  f.clear(White);
  status_bar(f, (std::string(in.timeText) + " 기준").c_str(), in.batteryPct);
  wifi_icon(f, 118, 3, in.wifi);  // 시각 글자(6~63)와 배터리 % 글자(최대 137~170) 사이
  const int dw = f.textWidth(in.dateText, 48), ww = f.textWidth(in.weekText, 24);
  const int x0 = (200 - (dw + 6 + ww)) / 2;
  f.drawText(x0, 50, in.dateText, 48, Black);
  f.drawText(x0 + dw + 6, 60, in.weekText, 24, Black);
  const char* labels[2] = {in.dualServerButtons ? "음성 메모" : "녹음 시작", in.dualServerButtons ? "회의 녹음" : "녹음 목록"};
  const char* keys[2] = {"BOOT", "PWR"};
  for (int i = 0; i < 2; i++) {
    const int y = 84 + i * 28;
    f.drawRect(10, y, 181, 25, Black);
    if (i == 1 && !in.dualServerButtons) f.drawRect(18, y + 6, 12, 12, Black);
    else f.fillCircle(24, y + 12, 6, Red);
    f.drawText(40, y + 13, labels[i], 16, Black);
    const int w = f.textWidth(keys[i], 12) + 8;
    chip(f, 188 - 8 - w, y + 4, keys[i], Black, White, 12);
  }
  if (in.sdWarn) f.fillRect(0, 144, 200, 17, Yellow);
  f.drawText(100, 152, in.sdText, 12, Black, Align::Center);  // SD 남은 용량과 녹음 가능 시간
  char b[40];
  if (in.pendingCount > 0) {
    f.fillRect(0, 172, 200, 28, Yellow);
    std::snprintf(b, sizeof(b), "전송 대기 %d건", in.pendingCount);
  } else {
    std::snprintf(b, sizeof(b), "모두 전송됨");
  }
  f.drawText(10, 186, b, 14, Black);
  f.drawText(190, 186, in.lastText, 12, Black, Align::Right);
}

void draw_recording(Frame4& f, const RecordingView& v) {
  f.clear(White);
  f.fillRect(0, 0, 200, 63, Red);
  f.fillCircle(23, 31, 11, White);
  f.drawText(44, 31, "녹음 중", 24, White);
  if (v.dualServerButtons) f.drawText(188, 31, v.mode == Mode::Personal ? "개인" : "회의", 20, White, Align::Right);
  f.drawText(10, 78, "경과", 12, Black);
  f.drawText(10, 102, v.elapsedText, 48, Black);
  f.drawText(190, 90, "마커", 12, Black, Align::Right);
  char b[12];
  std::snprintf(b, sizeof(b), "%d", v.markerCount);
  f.drawText(190, 112, b, 24, Black, Align::Right);
  if (v.infoText && v.infoText[0]) f.drawText(10, 134, v.infoText, 12, Black);
  if (v.warnTitle && v.warnTitle[0]) {  // 배터리 경고: 버튼 안내 자리에 노란 띠
    f.fillRect(0, 148, 200, 52, Yellow);
    f.drawText(100, 162, v.warnTitle, 20, Black, Align::Center);
    if (v.warnLine && v.warnLine[0]) f.drawText(100, 185, v.warnLine, fit_px(f, v.warnLine, 16), Black, Align::Center);
    return;
  }
  f.drawLine(10, 146, 190, 146, Black);
  // 녹음 중 버튼은 개인·회의가 같다: BOOT 짧게 = 정지, PWR 짧게 = 마커
  const int x1 = chip(f, 10, 152, "BOOT", Black, White, 14);
  f.drawText(x1 + 8, 160, "눌러서 정지", 14, Black);
  const int x2 = chip(f, 10, 176, "PWR", White, Black, 14, true);
  f.drawText(x2 + 8, 184, "눌러서 중요 표시", 14, Black);
}

void draw_uploading(Frame4& f, const char* title, const UploadView& v) {
  f.clear(White);
  f.fillRect(0, 0, 200, 56, Yellow);
  f.drawText(12, 28, title, 24, Black);
  f.drawText(188, 28, v.fileText, 20, Black, Align::Right);  // 몇 번째 녹음 ("2 / 3")
  f.drawText(10, 74, v.lineText, 16, Black);
  if (v.pct >= 0) {
    const int pct = v.pct > 100 ? 100 : v.pct;
    f.drawRect(10, 98, 180, 17, Black, 2);
    f.fillRect(13, 101, 174 * pct / 100, 11, Black);
    char b[16];
    std::snprintf(b, sizeof(b), "%d%%", pct);
    f.drawText(190, 132, b, 20, Black, Align::Right);
    f.drawText(10, 132, v.sizeText, 12, Black);
    f.drawText(10, 154, v.etaText, 14, Black);
    f.drawText(190, 154, v.rateText, 12, Black, Align::Right);
  } else {  // 아직 크기·속도를 모름(해시 계산·연결 중)
    f.drawText(100, 120, texts::Preparing, 20, Black, Align::Center);
    f.drawText(100, 150, "끊겨도 이어서 올려요", 12, Black, Align::Center);
  }
  f.fillRect(0, 176, 200, 24, Black);
  if (v.timeText && v.timeText[0]) f.drawText(100, 188, (std::string(v.timeText) + texts::AsOf).c_str(), 12, White, Align::Center);  // 갱신한 시각
  else f.drawText(100, 188, "끝나면 자동으로 꺼져요", 12, White, Align::Center);
}

void draw_uploaded(Frame4& f, int count) {
  f.clear(White);
  f.drawCircle(100, 66, 40, Black, 4);
  f.drawLine(78, 66, 93, 81, Black, 7);
  f.drawLine(93, 81, 122, 51, Black, 7);
  f.drawText(100, 130, "전송 완료", 24, Black, Align::Center);
  char b[24];
  std::snprintf(b, sizeof(b), "%d건 전송됨", count);
  f.drawText(100, 158, b, 14, Black, Align::Center);
  f.drawText(100, 180, "서버가 받았어요", 12, Black, Align::Center);
}

void draw_pending(Frame4& f, int count, bool dualServerButtons) {
  f.clear(White);
  warning_triangle(f, 100, 28, 106, 50, true);
  char b[32];
  std::snprintf(b, sizeof(b), "전송 대기 %d건", count);
  f.drawText(100, 130, b, 20, Black, Align::Center);
  f.drawText(100, 154, "Wi-Fi를 찾지 못했어요", 14, Black, Align::Center);
  f.fillRect(0, 172, 200, 28, Black);
  f.drawText(100, 186, dualServerButtons ? "핫스팟을 켜고 목록에서 PWR 길게" : "핫스팟을 켜고 목록에서 BOOT 길게", 12, White, Align::Center);
}

int list_time_px(const Frame4& f, const char* time, const char* dur) {
  const int avail = 148 - f.textWidth(dur, 12) - 46 - 3;
  return f.textWidth(time, 14) <= avail ? 14 : 12;
}

void draw_list(Frame4& f, const ListRow* rows, int n, int total, const char* timeText, int page, int pages, bool dualServerButtons) {
  f.clear(White);
  f.fillRect(0, 0, 200, 22, Black);
  f.drawText(8, 12, "녹음 목록", 14, White);
  (void)total;
  char b[24];
  std::snprintf(b, sizeof(b), "%d/%d쪽", page + 1, pages);
  std::string head = b;
  if (timeText && timeText[0]) head = std::string(timeText) + texts::AsOf + texts::Separator + b;  // "09:35 기준 · 137건"
  f.drawText(192, 12, head.c_str(), 12, White, Align::Right);
  if (n > 6) n = 6;
  if (n <= 0) f.drawText(100, 100, "아직 녹음이 없어요", 16, Black, Align::Center);
  for (int i = 0; i < n; i++) {
    const int y = 24 + i * 26;
    f.drawRect(4, y, 192, 24, Black);
    f.fillRect(6, y + 3, 18, 18, Black);
    char num[4];
    std::snprintf(num, sizeof(num), "%d", i + 1);
    f.drawText(15, y + 12, num, 14, White, Align::Center);
    if (rows[i].mode == 'm') f.fillRect(28, y + 6, 12, 12, Black);
    else f.fillCircle(34, y + 12, 6, Red);
    f.drawText(46, y + 12, rows[i].time, list_time_px(f, rows[i].time, rows[i].dur), Black);
    f.drawText(148, y + 12, rows[i].dur, 12, Black, Align::Right);
    const int stt = rows[i].state;
    const char* st = rows[i].playing ? "재생 중" : stt == 1 ? "대기" : stt == 2 ? "전송 중" : stt == 3 ? "충돌" : "완료";
    if (rows[i].playing) f.fillRect(152, y + 3, 40, 18, Black);
    else if (stt == 1 || stt == 2) f.fillRect(152, y + 3, 40, 18, Yellow);
    else if (stt == 3) f.fillRect(152, y + 3, 40, 18, Red);
    f.drawText(172, y + 12, st, 12, rows[i].playing || stt == 3 ? White : Black, Align::Center);
  }
  f.drawLine(0, 182, 199, 182, Black);
  f.drawText(100, 191, dualServerButtons ? texts::ListHint : "PWR n번 재생 · BOOT 다음·2번 이전", 12, Black, Align::Center);
}

void draw_error(Frame4& f, const char* title, const char* line, ErrorIcon icon) {
  f.clear(White);
  f.fillRect(0, 0, 200, 70, Red);
  f.drawText(100, 35, title, fit_px(f, title, 24) == 16 ? 20 : 24, White, Align::Center);
  if (icon == ErrorIcon::Sd) {
    f.drawRect(76, 88, 48, 56, Black, 3);
    f.fillTriangle(76, 88, 92, 88, 76, 104, White);
    f.drawLine(76, 104, 92, 88, Black, 3);
    f.drawText(100, 120, "SD", 20, Black, Align::Center);
  } else if (icon == ErrorIcon::Battery) {
    f.drawRect(60, 88, 76, 46, Black, 4);
    f.fillRect(138, 102, 8, 18, Black);
    f.fillRect(66, 94, 14, 34, Red);
  } else {
    warning_triangle(f, 100, 84, 142, 38, false);
  }
  const char* nl = std::strchr(line, '\n');
  if (nl) {
    const std::string a(line, nl - line);
    f.drawText(100, 166, a.c_str(), fit_px(f, a.c_str(), 16), Black, Align::Center);
    f.drawText(100, 186, nl + 1, fit_px(f, nl + 1, 14), Black, Align::Center);
  } else {
    f.drawText(100, 176, line, fit_px(f, line, 16), Black, Align::Center);
  }
}

void draw_setup(Frame4& f, const char* ssid, const char* pass, const char* url) {
  f.clear(White);
  f.fillRect(0, 0, 200, 32, Yellow);
  f.drawText(100, 16, "설정 모드", 20, Black, Align::Center);
  QrCode q;
  if (qr_encode(wifi_qr_payload(ssid, pass), q)) {  // 폰 카메라로 찍으면 이 기기의 임시 Wi-Fi에 접속한다
    for (int y = 0; y < q.size; y++)
      for (int x = 0; x < q.size; x++)
        if (q.get(x, y)) f.fillRect(kSetupQrX + x * kSetupQrScale, kSetupQrY + y * kSetupQrScale, kSetupQrScale, kSetupQrScale, Black);
  }
  f.drawText(112, 48, texts::SetupScan1, 12, Black);
  f.drawText(112, 64, texts::SetupScan2, 12, Black);
  f.drawText(112, 80, texts::SetupScan3, 12, Black);
  f.drawText(112, 100, texts::SetupBrowse1, 12, Black);
  f.drawText(112, 114, texts::SetupBrowse2, 12, Black);
  f.drawText(112, 128, url, 12, Black);
  f.drawLine(10, 138, 190, 138, Black);  // 아래는 QR이 안 될 때 손으로 입력하는 값
  f.drawText(10, 150, "이름", 12, Black);
  f.drawText(44, 150, ssid, 14, Black);
  f.drawText(10, 168, "암호", 12, Black);
  f.drawText(44, 168, pass, 14, Black);
  f.fillRect(0, 184, 200, 16, Black);
  f.drawText(100, 192, texts::SetupEnd, 12, White, Align::Center);
}
