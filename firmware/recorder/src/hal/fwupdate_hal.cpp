#include "fwupdate_hal.h"

#include <Arduino.h>
#include <SD_MMC.h>
#include <Update.h>

#include <string>

#include "../core/setup_page.h"
#include "power_hal.h"
#include "storage_hal.h"

namespace fwupdate_hal {
static void retire(const char* path, const char* ext) {
  const std::string to = std::string(path) + ext;
  if (SD_MMC.exists(to.c_str())) SD_MMC.remove(to.c_str());
  SD_MMC.rename(path, to.c_str());
}

bool try_sd_update(unsigned batteryMv) {
  if (!storage_hal::exists("/firmware.bin") || !storage_hal::exists("/firmware.sha256")) return false;
  if (!fw_update_battery_ok(batteryMv)) {  // 갱신 도중 꺼지면 위험하다: 충전 후 다시
    storage_hal::log_append("fw update skipped: battery low or unknown");
    return false;
  }
  std::string want;
  storage_hal::read_text("/firmware.sha256", want);
  want = normalize_sha256(want);  // 공백·BOM·대문자·"해시  파일이름" 형식을 웹 경로와 똑같이 받는다
  SD_MMC.remove("/firmware.bin.sha");  // 이전 갱신 때 남은 해시 캐시를 쓰지 않는다
  const std::string got = storage_hal::compute_sha256("/firmware.bin");
  SD_MMC.remove("/firmware.bin.sha");
  if (want.size() != 64 || got != want) {
    storage_hal::log_append("fw update rejected: sha256 mismatch");
    retire("/firmware.bin", ".bad");
    return false;
  }
  File f = SD_MMC.open("/firmware.bin", FILE_READ);
  if (!f) return false;
  const size_t size = f.size();
  bool ok = Update.begin(size);
  if (ok) ok = Update.writeStream(f) == size && Update.end(true);
  f.close();
  if (!ok) {
    Update.abort();  // 같은 부팅의 다른 갱신(웹)이 "이미 진행 중"으로 막히지 않게
    storage_hal::log_append(std::string("fw update failed: ") + Update.errorString());
    retire("/firmware.bin", ".bad");
    return false;
  }
  retire("/firmware.bin", ".done");
  retire("/firmware.sha256", ".done");
  // 이름 바꾸기가 실패해 파일이 남아 있으면 다음 부팅에도 다시 굽는 반복이 되므로 지운다
  if (SD_MMC.exists("/firmware.bin")) SD_MMC.remove("/firmware.bin");
  if (SD_MMC.exists("/firmware.sha256")) SD_MMC.remove("/firmware.sha256");
  storage_hal::log_append("fw update ok, restarting");
  delay(200);
  power_hal::restart();
  return true;
}
}  // namespace fwupdate_hal
