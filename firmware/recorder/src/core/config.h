// /config.json의 값과 검증(스펙 5.3). 잘못된 값은 기본값으로 바꾸고 사유를 err에 쌓는다.
#pragma once
#include <cstdint>
#include <string>
#include <vector>

struct WifiNet {
  std::string ssid, pass;
};
struct ServerCfg {
  std::string url, token;
  std::string pin;  // 서버 인증서 SHA-256 지문: 소문자 16진수 64자 또는 빈 값(CA bundle 검증)
};

struct Config {
  std::vector<WifiNet> wifi;  // 우선순위 순(집 → 폰 핫스팟 → 공용)
  ServerCfg personal, meeting;
  uint32_t sampleRate = 16000;
  int micGainDb = 36;
  bool agc = true;
  bool dualServerButtons = true;
  int keepDays = 0, keepDaysMeeting = 0;  // 전송 완료본 보존 일수(0=끔, 개인/회의 따로)
  int playVolume = 70;  // 기기 재생 음량(10~100)
  std::string deviceId;
  bool uploadEnabled = false;  // config_validate가 채운다
};

// 설정 모드 웹페이지의 입력값(스펙 5.8). 비밀번호·토큰이 비면 기존 값을 유지한다.
struct SetupForm {
  std::vector<WifiNet> wifi;  // 최대 5칸, 이름이 빈 칸은 삭제
  std::string personalUrl, personalToken, personalPin, meetingUrl, meetingToken, meetingPin, deviceId;
  int micGainDb = 36;
  bool agc = true;
  bool dualServerButtons = true;
  uint32_t sampleRate = 16000;
  int keepDays = 0, keepDaysMeeting = 0;
};
Config apply_form(const Config& current, const SetupForm& f);
// 설정 페이지의 Wi-Fi 칸(저장 목록 + 하나 추가)을 SetupForm.wifi로 바꾼다. 남는 저장분은 비밀번호를 비워 넘겨 apply_form이 기존 값을 쓰게 한다.
// typed(직접 입력)가 비어 있지 않으면 picked(목록 선택)보다 우선. 이미 있는 이름이면 그 자리에서 비밀번호만 바꾼다(비면 유지). 최대 5개
std::vector<WifiNet> wifi_from_form(const Config& current, const std::vector<std::string>& removed, const std::string& picked, const std::string& typed,
                                    const std::string& pass);
std::string config_to_json(const Config& c);  // /config.json 형식(config.example.json과 같은 키)
std::string json_escape(const std::string& s);
// 공백·콜론을 빼고 소문자로 만든 지문. 16진수 64자가 아니면 ""
std::string pin_normalize(const std::string& s);
bool pin_valid(const std::string& s);  // pin_normalize가 64자 지문을 돌려주면 true

// url이 허용되지 않거나 토큰이 비면 그 서버만 비운다. Wi-Fi가 없거나 두 서버가 모두 비면 uploadEnabled=false.
void config_validate(Config& c, bool devHttp, std::string& err);

// PC pairing: require explicit token + valid pin + HTTPS; replace only the selected mode.
// Failure leaves out unchanged. Does not write SD; caller commits only after persistence succeeds.
bool apply_server_pairing(const Config& current, const std::string& mode, const ServerCfg& server, Config& out, std::string& err);
