// Wi-Fi 연결, 인터넷 확인(공용 Wi-Fi 로그인 화면 감지), 시각 보정.
#pragma once
#include <stdint.h>

#include <string>

#include "../core/config.h"
#include "../core/pin.h"

namespace net_hal {
// 우선순위 순, 네트워크당 perNetMs. shouldAbort가 true를 돌려주면 바로 멈춘다(새 녹음 시작 등)
bool connect(const Config& cfg, uint32_t perNetMs, bool (*shouldAbort)() = nullptr);
bool connected();
bool internet_ok(const ServerCfg& server, bool devHttp, PinFailure* failure = nullptr);        // 서버 호스트에 TLS(또는 개발용 TCP) 연결이 되는가
bool sync_time(const ServerCfg& server, bool devHttp, std::string& source, bool (*shouldAbort)() = nullptr);  // NTP → 실패 시 서버 HTTP Date
void off();
}  // namespace net_hal
