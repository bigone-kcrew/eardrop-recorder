// 설정 모드(스펙 5.8): 임시 Wi-Fi(WPA2) + 웹페이지로 config.json을 고친다. 끝날 때까지 돌아오지 않는다.
#pragma once
#include <functional>

#include "../core/config.h"
#include "../core/setup_page.h"

namespace setup_hal {
enum class Result { Saved, Cancelled, Timeout };

// showScreen(ssid, password, url): 안내 화면을 그리는 함수. cancelRequested(): 아무 버튼이 눌렸는가.
// 녹음 관리(웹페이지에서 목록 보기·삭제): rows()가 최근 녹음 목록을, remove(ids)가 지운 개수를 돌려준다
struct RecHooks {
  std::function<std::vector<RecRow>()> rows;
  std::function<int(const std::vector<std::string>&)> remove;
  std::function<SetupStatus()> status;                    // "지금 상태" 칸
  std::function<std::string()> log;                       // /log 로 보여 줄 기록(끝부분)
  std::function<std::string(const std::string&)> resolve;  // 받기 요청의 id → 실제 wav 경로(목록에 없으면 "")
  std::function<bool(const Tm&)> setClock;                // 폰 시각(KST)으로 시계 맞추기
};
Result run(Config& cfg, bool devHttp, const std::function<void(const char*, const char*, const char*)>& showScreen,
           const std::function<bool()>& cancelRequested, const RecHooks* hooks = nullptr);
}  // namespace setup_hal
