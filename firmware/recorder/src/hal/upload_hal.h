// 녹음 하나를 서버로 조각 이어올리기(서버 규격 초안 1절). 서버 응답은 core/upload_reply의 규칙으로만 해석한다.
// "전송됨"(.sent)은 finish가 {"ok":true}를 돌려줬을 때만 표시한다.
#pragma once
#include <functional>
#include <string>

#include "../core/config.h"

enum class UpResult { Ok, NoNet, TlsFail, AuthFail, ServerFail, Aborted, Conflict, PinMismatch, PinInvalid, PinMissing };

// mode: "personal" | "meeting". wavPath: 녹음 파일(같은 이름의 .json 메타가 있어야 함).
// abortFlag가 true가 되면 가능한 한 빨리 Aborted로 끝난다(해시 계산·재시도 대기 중에도 확인).
UpResult upload_recording(const ServerCfg& srv, const char* mode, const std::string& wavPath, bool devHttp, const volatile bool* abortFlag,
                          const std::function<void(uint64_t done, uint64_t total)>& progress);
