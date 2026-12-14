#include "setup_page.h"

#include <algorithm>
#include <cstdio>

#include "timeutil.h"

std::string html_escape(const std::string& s) {
  std::string o;
  for (char c : s) {
    switch (c) {
      case '&': o += "&amp;"; break;
      case '"': o += "&quot;"; break;
      case '\'': o += "&#39;"; break;
      case '<': o += "&lt;"; break;
      case '>': o += "&gt;"; break;
      default: o += c;
    }
  }
  return o;
}

// 사용법(접이식). 버튼 규칙은 ui_state.cpp, 목록 안내는 texts.h와 같은 내용이어야 한다
static std::string setup_manual_html(bool dualServerButtons) {
  return "<details><summary>사용법 보기</summary>"
         "<h3>이 설정 페이지는?</h3><ul><li>설정 모드에서 <b>기기가 임시 Wi-Fi(EARDROP-XXXX)를 만들고, 폰이 그 Wi-Fi에 접속</b>해서 이 페이지를 연 것입니다. 이 Wi-Fi에는 인터넷이 없어요</li>"
         "<li>끝내려면 기기 버튼을 아무거나 누르세요. 5분 동안 아무것도 하지 않으면 저절로 끝납니다</li></ul>"
         "<h3>Wi‑Fi 넣기</h3><ul><li>① 칸에서 집·사무실 Wi‑Fi를 목록에서 고르고 비밀번호를 넣은 뒤 ③의 저장을 누르세요. 한 번에 하나씩 추가됩니다(최대 5개)</li>"
         "<li>목록은 설정 모드를 켤 때 한 번 찾은 것이에요. 방금 켠 핫스팟이 없으면 설정 모드를 다시 켜거나 '직접 입력'에 이름을 적으세요</li>"
         "<li>기기는 2.4GHz Wi‑Fi만 씁니다. 5GHz 전용 Wi‑Fi와, '호환성 극대화'를 끈 아이폰 핫스팟은 보이지 않아요</li>"
         "<li>지우려면 저장된 이름 옆 '삭제'에 체크하고 저장하세요</li></ul>"
         "<h3>버튼</h3><ul>" + std::string(dualServerButtons
         ? "<li><b>대기 중</b>: BOOT 짧게 = 음성 메모, PWR 짧게 = 회의 녹음, BOOT 길게 = 목록, PWR 길게 = 전원 끄기</li>"
         : "<li><b>대기 중</b>: BOOT 짧게 = 녹음, PWR 짧게 = 목록, PWR 길게 = 전원 끄기</li>") +
         "<li>BOOT와 PWR를 함께 3초 누르면 설정 모드</li>"
         "<li><b>녹음 중</b>(개인·회의 같음): BOOT 짧게 = 정지(시작 후 3초는 무시), PWR 짧게 = 마커(중요 표시). 길게 누르기는 무시합니다</li>"
         + std::string(dualServerButtons
         ? "<li><b>목록</b>: BOOT를 번호만큼 눌러 재생, PWR 한 번 = 다음 쪽, 두 번 = 이전 쪽, PWR 길게 = 지금 전송, BOOT 길게 = 돌아가기</li></ul>"
         : "<li><b>목록</b>: PWR을 번호만큼 눌러 재생, BOOT 한 번 = 다음 쪽, 두 번 = 이전 쪽, BOOT 길게 = 지금 전송, PWR 길게 = 돌아가기</li></ul>") +
         "<h3>LED와 소리</h3><ul><li>초록 느린 점멸(1초 주기) = 녹음 중, 빠른 점멸 = 배터리 부족 경고, 초록이 빠르게 3번 번쩍 = 마커가 찍힘(또는 오류), 초록 계속 켜짐 = 재생 중. USB를 꽂았을 때 보이는 빨간 불은 충전 표시등입니다</li>"
         "<li>녹음 시작은 낮은 음 다음 높은 음, 종료는 높은 음 다음 낮은 음으로 알려줍니다. 종료 후 추가 소리가 나면 녹음 중 빠진 소리가 있었던 것입니다</li></ul>"
         "<h3>화면</h3><ul><li>화면은 저절로 갱신되지 않습니다. '기준' 시각은 마지막으로 화면을 그린 때입니다</li>"
         "<li>노란 띠 = 전송 대기 또는 SD 남은 공간 300MB 미만. 목록의 칩: 대기 / 전송중 / 충돌 / 완료</li>"
         "<li>화면을 한 번 그리는 데 약 20초 걸립니다</li>"
         "<li>대기 화면 위쪽의 Wi-Fi 아이콘은 마지막 연결 시도의 결과예요(실시간 아님): 윤곽선 = 아직 연결 시도 없음(또는 서버 설정 없음), 채움 = 마지막 시도 성공, 빨간 사선 = 실패</li></ul>"
         "<h3>저장과 전송</h3><ul>"
         "<li>녹음은 SD에 먼저 저장되고, 아는 Wi-Fi가 보일 때 서버로 자동 전송됩니다</li>"
         "<li>전송 완료된 녹음만 공간이 모자랄 때 오래된 것부터 지웁니다. 전송 안 된 녹음은 자동으로 지우지 않습니다</li>"
         "<li>SD 150MB 미만이면 새 녹음이 막히고, 20MB 미만이면 녹음이 멈춥니다. 한 번에 최대 4시간까지 녹음합니다</li>"
         "<li>5분 동안 입력이 없으면 절전, 7일 쓰지 않으면 완전히 꺼집니다. 배터리가 바닥나기 전에 파일을 마무리하고 끕니다</li></ul>"
         "<h3>문제가 생기면</h3><ul>"
         "<li><b>충돌</b> = 서버에 같은 녹음 ID로 다른 내용이 이미 있습니다. 파일은 SD에 보관됩니다</li>"
         "<li>전송이 안 되면 Wi-Fi 이름·비밀번호, 서버 주소(https), 토큰을 확인하고, 위 '지금 상태'의 설정 문제와 기기 기록(로그)을 보세요</li>"
         "<li>이 페이지에 저장된 비밀번호와 토큰은 다시 보이지 않습니다. 칸을 비워 두면 기존 값이 유지됩니다</li></ul></details>";
}

static std::string text_input(const char* name, const std::string& value, const char* placeholder) {
  return std::string("<input name=\"") + name + "\" value=\"" + html_escape(value) + "\" maxlength=\"96\" placeholder=\"" + placeholder + "\">";
}

static std::string secret_input(const char* name) {
  return std::string("<input name=\"") + name + "\" type=\"password\" maxlength=\"512\" placeholder=\"변경하지 않으려면 비워 두세요\">";
}

// 저장된 pin은 마지막 8자만 안내 문구로 보이고, 칸은 비워 둔다(비우면 유지)
static std::string pin_input(const char* name, const std::string& stored) {
  const std::string hint = stored.empty() ? "인증서 지문 SHA-256 (선택)" : "저장됨 …" + stored.substr(stored.size() > 8 ? stored.size() - 8 : 0) + " (변경하지 않으려면 비워 두세요)";
  return std::string("<input name=\"") + name + "\" maxlength=\"100\" placeholder=\"" + html_escape(hint) + "\">";
}

static std::string select(const char* name, const int* values, int n, int selected) {
  std::string o = std::string("<select name=\"") + name + "\">";
  for (int i = 0; i < n; i++) {
    o += "<option value=\"" + std::to_string(values[i]) + "\"" + (values[i] == selected ? " selected" : "") + ">" + std::to_string(values[i]) + "</option>";
  }
  return o + "</select>";
}

std::vector<WifiScanEntry> wifi_scan_top(const std::vector<WifiScanEntry>& raw, size_t max) {
  std::vector<WifiScanEntry> out;
  for (const auto& e : raw) {
    if (e.ssid.empty()) continue;  // 숨김 SSID
    bool dup = false;
    for (auto& o : out)
      if (o.ssid == e.ssid) {
        if (e.rssi > o.rssi) o = e;
        dup = true;
      }
    if (!dup) out.push_back(e);
  }
  std::stable_sort(out.begin(), out.end(), [](const WifiScanEntry& a, const WifiScanEntry& b) { return a.rssi > b.rssi; });
  if (out.size() > max) out.resize(max);
  return out;
}

std::string setup_page_html(const Config& c, const std::string& message, const std::vector<RecRow>& recs, const SetupStatus* status, const std::string& tok,
                            const std::vector<WifiScanEntry>& scan) {
  std::string h =
      "<!doctype html><html lang=ko><head><meta charset=utf-8><meta name=viewport content=\"width=device-width,initial-scale=1\">"
      "<title>녹음기 설정</title><style>"
      ":root{color-scheme:light dark}"
      "body{font:16px/1.55 -apple-system,'Apple SD Gothic Neo','Noto Sans KR','Noto Sans CJK KR','Malgun Gothic',sans-serif;margin:0 auto;max-width:560px;padding:0 12px 28px}"
      "h1{margin:0 -12px 12px;padding:14px 12px;background:#111;color:#f2c300;font-size:22px}"
      "h2{margin:22px 0 6px;padding-left:8px;border-left:6px solid #f2c300;font-size:18px}h3{margin:12px 0 4px;font-size:16px}"
      "input,select{width:100%;padding:10px;margin:2px 0 8px;box-sizing:border-box;font-size:16px;border:1px solid #888;border-radius:6px}"
      "td{padding:3px 12px 3px 0;vertical-align:top}table{border-collapse:collapse}"
      "details{margin:12px 0;border:2px solid #111;border-radius:8px;padding:6px 12px}summary{font-weight:bold;cursor:pointer}"
      ".msg{background:#fff3b0;color:#111;border:2px solid #111;border-radius:6px;padding:10px}small{opacity:.75}"
      ".card{border:2px solid #111;border-radius:10px;padding:2px 12px 10px;margin:18px 0}h2.step{border:0;padding:0;font-size:21px}"
      ".ap{font-weight:bold;font-size:17px;background:#f2c300;color:#111;border-radius:6px;padding:10px;margin:0 0 4px}ul.saved{padding-left:20px}"
      "button{padding:14px;width:100%;font-size:18px;font-weight:bold;background:#f2c300;color:#111;border:2px solid #111;border-radius:8px}"
      "</style></head><body>"
      "<h1>녹음기 설정</h1>"
      "<p class=\"ap\">지금 연결된 EARDROP-XXXX는 설정용 임시 Wi‑Fi예요. 아래에는 집·사무실 Wi‑Fi를 넣으세요.</p>"
      "<p><small>기기는 2.4GHz만 볼 수 있어요. 아이폰 핫스팟은 설정 → 개인용 핫스팟 → \"호환성 극대화\"를 켜야 보입니다.</small></p>";
  if (!message.empty()) h += "<p class=\"msg\">" + html_escape(message) + "</p>";
  h += "<p id=\"ts\"><small>폰 시각으로 기기 시계를 맞추는 중…</small></p>"
       "<script>fetch('/time" + (tok.empty() ? std::string() : "?t=" + url_encode(tok)) + "',{method:'POST',body:String(Math.floor(Date.now()/1000))}).then(function(r){return r.text()}).then(function(t){document.getElementById('ts').textContent=t}).catch(function(){})</script>";
  if (status) {
    auto row = [](const char* k, const std::string& v) { return "<tr><td>" + std::string(k) + "</td><td>" + html_escape(v) + "</td></tr>"; };
    h += "<h2>지금 상태</h2><table>";
    h += row("펌웨어", status->fw) + row("기기 이름", status->deviceId) + row("기기 시각", status->nowText) + row("배터리", status->battery);
    h += row("SD", status->sd) + row("전송 대기", status->pending);
    if (!status->cfgErr.empty()) h += row("설정 문제", status->cfgErr);
    h += "</table><p><a href=\"/log\">기기 기록(로그) 보기</a></p>";
  }
  h += setup_manual_html(c.dualServerButtons);
  const std::string hidden = tok.empty() ? std::string() : "<input type=\"hidden\" name=\"t\" value=\"" + html_escape(tok) + "\">";
  h += "<form method=\"post\" action=\"/save\">" + hidden;
  h += "<div class=\"card\"><h2 class=\"step\">① 이 기기가 쓸 Wi‑Fi</h2><small>녹음을 서버로 보낼 때 기기가 연결합니다. 위에 있는 것부터 먼저 연결해요.</small>";
  if (c.wifi.empty()) {
    h += "<p>아직 저장된 Wi‑Fi가 없어요.</p>";
  } else {
    h += "<ul class=\"saved\">";
    for (const auto& w : c.wifi)  // 이름만 보인다(비밀번호는 절대 다시 내보내지 않는다)
      h += "<li><b>" + html_escape(w.ssid) + "</b> <label><input type=\"checkbox\" name=\"wd\" value=\"" + html_escape(w.ssid) + "\" style=\"width:auto\"> 삭제</label></li>";
    h += "</ul>";
  }
  if (c.wifi.size() >= 5) {
    h += "<p class=\"msg\">최대 5개까지 저장돼요. 새로 넣으려면 하나를 삭제하고 저장한 뒤 설정 모드를 다시 켜세요.</p>";
  } else {
    h += "<h3>Wi‑Fi 추가</h3>";
    const std::vector<WifiScanEntry> top = wifi_scan_top(scan);
    if (top.empty()) h += "<p class=\"msg\">Wi‑Fi를 찾지 못했어요. 직접 입력해 주세요.</p>";
    h += "<label>이름 (신호 강함/보통/약함, 잠금)</label><select name=\"ns\"><option value=\"\">고르세요</option>";
    for (const auto& e : top) {
      const char* sig = e.rssi >= -60 ? "강함" : (e.rssi >= -75 ? "보통" : "약함");
      h += "<option value=\"" + html_escape(e.ssid) + "\">" + html_escape(e.ssid) + " (신호 " + sig + (e.secured ? ", 잠금" : "") + ")</option>";
    }
    h += "<option value=\"\">목록에 없음(직접 입력)</option></select>";
    h += "<label>직접 입력(목록에 없을 때)</label><input name=\"nm\" maxlength=\"32\" placeholder=\"Wi‑Fi 이름\">";
    h += "<label>비밀번호</label><input name=\"np\" type=\"password\" maxlength=\"63\" placeholder=\"비밀번호 없는 Wi‑Fi면 비워 두세요\">";
    h += "<small>이미 저장된 이름을 다시 고르면 비밀번호만 바뀝니다(비워 두면 그대로).</small>";
  }
  h += "</div><div class=\"card\"><h2 class=\"step\">② 버튼과 서버</h2>";
  h += "<label for=buttons>버튼 방식</label><select id=buttons name=buttons>";
  h += std::string("<option value=single") + (!c.dualServerButtons ? " selected" : "") + ">일반: BOOT 녹음 / PWR 목록</option>";
  h += std::string("<option value=dual") + (c.dualServerButtons ? " selected" : "") + ">두 서버: BOOT 음성 메모 / PWR 회의</option></select>";
  h += "<small>토큰은 다시 보이지 않아요. 칸을 비워 두면 기존 값이 유지됩니다.</small>";
  h += "<h3 id=personal-server-title>녹음 서버 (두 서버 방식에서는 음성 메모)</h3>" + text_input("pu", c.personal.url, "https://...") + secret_input("pt") + pin_input("pp", c.personal.pin);
  h += "<div id=meeting-server><h3>회의 서버 (두 서버 방식 전용)</h3>" + text_input("mu", c.meeting.url, "https://...") + secret_input("mt") + pin_input("mp", c.meeting.pin) + "</div>";
  h += "</div><div class=\"card\"><h2 class=\"step\">③ 저장</h2><details><summary>녹음·보관 기간·기기 이름 (보통은 그대로 두세요)</summary>";
  static const int gains[] = {0, 6, 12, 18, 24, 30, 36, 42};
  static const int rates[] = {16000, 32000, 48000};
  h += "<h3>녹음</h3><label>마이크 게인(dB)</label>" + select("gain", gains, 8, c.micGainDb);
  h += "<label>샘플레이트(Hz)</label>" + select("rate", rates, 3, (int)c.sampleRate);
  h += std::string("<label><input type=\"checkbox\" name=\"agc\" value=\"on\"") + (c.agc ? " checked" : "") + " style=\"width:auto\"> 자동 음량 조절(AGC)</label>";
  h += "<h3>전송 완료본 보관 기간(일)</h3><small>0이면 끔(공간이 모자랄 때만 오래된 것부터 삭제). 전송이 끝난 녹음만 지웁니다. 서버가 백업까지 마친 뒤에 켜세요.</small>"
       "<label>음성 메모</label><input name=\"kd\" type=\"number\" min=\"0\" max=\"3650\" value=\"" + std::to_string(c.keepDays) + "\">"
       "<label>회의</label><input name=\"kdm\" type=\"number\" min=\"0\" max=\"3650\" value=\"" + std::to_string(c.keepDaysMeeting) + "\">";
  h += "<h3>기기 이름</h3>" + text_input("id", c.deviceId, "rec-01") + "</details>";
  h += "<p><button type=\"submit\">저장</button></p></div></form>";
  h += "<script>(function(){var buttons=document.getElementById(\"buttons\"),meeting=document.getElementById(\"meeting-server\"),title=document.getElementById(\"personal-server-title\");"
       "function update(){meeting.hidden=buttons.value!==\"dual\";title.textContent=buttons.value===\"dual\"?\"음성 메모 서버\":\"녹음을 보낼 서버\";}"
       "buttons.addEventListener(\"change\",update);update();})()</script>";
  h += "<div id=\"recordings\"><h2>녹음 관리</h2>";
  if (!message.empty()) h += "<p class=\"msg\" role=\"status\">" + html_escape(message) + "</p>";
  if (!recs.empty()) {
    h += "<form method=\"post\" action=\"/delete\">" + hidden;
    h += "<small>최근 녹음입니다. 전송이 끝난 것은 기기가 공간이 모자랄 때 알아서 지웁니다. '전송 안 됨'을 지우면 어디에도 남지 않아요.</small>";
    for (const auto& r : recs) {
      const char* st = r.conflict ? "충돌" : (r.sent ? "전송 완료" : "전송 안 됨");
      h += "<label style=\"display:block;margin:6px 0\"><input type=\"checkbox\" name=\"d\" value=\"" + html_escape(r.id) + "\" style=\"width:auto\"> " + html_escape(r.label) + " · " + st +
           "</label> <a href=\"/rec?f=" + url_encode(r.id) + "\">받기</a>";
    }
    h += "<details><summary>선택한 녹음 지우기</summary><p>선택한 녹음을 지우면 되돌릴 수 없어요.</p>"
         "<p><button type=\"submit\">정말 지우기</button></p></details></form>";
  } else {
    h += "<p>저장된 녹음이 없어요.</p>";
  }
  h += "</div>";
  h += "<h2>펌웨어 올리기</h2><small>새 firmware.bin을 올려 기기를 갱신합니다. 잘못된 파일이면 기기가 안 켜질 수 있어 USB로 다시 굽어야 합니다. 배터리 3.8V 이상에서 하세요. "
       "PC에서 <code>sha256sum firmware.bin</code>(Windows: <code>certutil -hashfile firmware.bin SHA256</code>)으로 나온 64자리 값을 아래에 같이 적어야 올릴 수 있습니다.</small>"
       "<form method=\"post\" action=\"/fw" + (tok.empty() ? std::string() : "?t=" + url_encode(tok)) + "\" enctype=\"multipart/form-data\" onsubmit=\"return confirm('펌웨어를 갱신할까요?')\">"
       "<input name=\"sha\" maxlength=\"64\" placeholder=\"firmware.bin의 sha256 (64자리)\"><input type=\"file\" name=\"fw\" accept=\".bin\">"
       "<p><button type=\"submit\">올리고 갱신</button></p></form></body></html>";
  return h;
}

std::string url_encode(const std::string& s) {
  static const char* hex = "0123456789ABCDEF";
  std::string o;
  for (unsigned char c : s) {
    if ((c >= '0' && c <= '9') || (c >= 'A' && c <= 'Z') || (c >= 'a' && c <= 'z') || c == '-' || c == '_' || c == '.' || c == '~') o += (char)c;
    else {
      o += '%';
      o += hex[c >> 4];
      o += hex[c & 15];
    }
  }
  return o;
}

static std::string lower_hex64(const std::string& s) {  // 16진수 64자리가 아니면 ""
  if (s.size() != 64) return "";
  std::string o;
  for (char c : s) {
    if (c >= 'A' && c <= 'F') c = (char)(c - 'A' + 'a');
    if (!((c >= '0' && c <= '9') || (c >= 'a' && c <= 'f'))) return "";
    o += c;
  }
  return o;
}

std::string normalize_sha256(const std::string& s) {
  size_t a = 0;
  if (s.compare(0, 3, "\xEF\xBB\xBF") == 0) a = 3;  // BOM
  while (a < s.size() && (s[a] == ' ' || s[a] == '\t' || s[a] == '\r' || s[a] == '\n')) a++;
  size_t b = a;
  while (b < s.size() && s[b] != ' ' && s[b] != '\t' && s[b] != '\r' && s[b] != '\n') b++;  // 첫 낱말만(뒤의 파일 이름은 버린다)
  return lower_hex64(s.substr(a, b - a));
}

std::string fw_upload_check(const std::string& declaredSha, const std::string& computedSha, size_t size) {
  const std::string want = normalize_sha256(declaredSha);
  if (want.empty()) return "sha256은 16진수 64자리로 적어 주세요";
  if (size < 100000 || size > 0x330000) return "파일 크기가 펌웨어답지 않아요(100KB~3.2MB)";  // 앱 파티션(default_8MB) 크기
  if (want != lower_hex64(computedSha)) return "적어 준 sha256과 올린 파일이 달라요";
  return "";
}

bool phone_time_ok(int64_t utcEpoch, Tm& kst) {
  if (utcEpoch <= 0 || utcEpoch > 4102444800LL) return false;  // 2100년 이후는 잘못된 값
  kst = epoch_to_tm(utcEpoch + 9 * 3600);
  return tm_plausible(kst);
}

std::vector<std::string> validate_delete_ids(const std::vector<std::string>& requested, const std::vector<std::string>& known) {
  std::vector<std::string> out;
  for (const auto& r : requested) {
    bool dup = false;
    for (const auto& o : out) dup = dup || o == r;
    if (dup) continue;
    for (const auto& k : known)
      if (k == r) { out.push_back(r); break; }
  }
  return out;
}

std::string setup_done_html() {
  return "<!doctype html><html lang=ko><head><meta charset=utf-8><meta name=viewport content=\"width=device-width,initial-scale=1\"><title>저장됨</title></head>"
         "<body style=\"font:18px sans-serif;margin:16px\"><h1>저장했어요</h1><p>기기 화면이 대기 화면으로 돌아갑니다. 이 화면은 닫아도 됩니다.</p></body></html>";
}

std::string setup_ssid(uint32_t macTail) {
  char b[24];
  std::snprintf(b, sizeof(b), "EARDROP-%04X", (unsigned)(macTail & 0xFFFF));
  return b;
}

std::string setup_password(uint32_t a, uint32_t b) {
  uint64_t v = ((uint64_t)a << 32) | b;
  std::string s;
  for (int i = 0; i < 8; i++) {
    s += (char)('0' + v % 10);
    v /= 10;
  }
  return s;
}

std::string setup_status_json(const std::string& deviceId, const std::string& firmware, uint32_t batteryMv, const std::string& csrf) {
  return "{\"device_id\":\"" + json_escape(deviceId) + "\",\"firmware\":\"" + json_escape(firmware) +
         "\",\"battery_mv\":" + std::to_string(batteryMv) + ",\"csrf\":\"" + json_escape(csrf) + "\"}";
}

bool fw_update_battery_ok(uint32_t batteryMv) { return batteryMv >= 3800; }
