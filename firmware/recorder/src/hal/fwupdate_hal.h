// SD 카드로 펌웨어 갱신: /firmware.bin 과 /firmware.sha256(64자리 16진수)이 둘 다 있고 해시가 맞을 때만 쓴다.
#pragma once
namespace fwupdate_hal {
// 갱신하고 재시작하면 돌아오지 않는다. 파일이 없거나 조건이 안 맞으면 false(해시가 틀리면 .bad로 이름을 바꿔 다시 시도하지 않는다).
bool try_sd_update(unsigned batteryMv);
}  // namespace fwupdate_hal
