// 호스트에서 화면 전부를 그려 PPM(3배 확대, 종이 색)으로 저장한다. 사용: render_preview <출력폴더>
#include <cstdio>
#include <string>
#include "framebuffer.h"
#include "screens.h"
#include "texts.h"

static void save(const Frame4& f, const std::string& path) {
  static const unsigned char pal[4][3] = {{28, 28, 30}, {233, 231, 222}, {231, 196, 38}, {186, 44, 36}};
  FILE* fp = std::fopen(path.c_str(), "wb");
  std::fprintf(fp, "P6\n600 600\n255\n");
  for (int y = 0; y < 600; y++)
    for (int x = 0; x < 600; x++) std::fwrite(pal[f.get(x / 3, y / 3)], 1, 3, fp);
  std::fclose(fp);
}

int main(int argc, char** argv) {
  const std::string d = argc > 1 ? argv[1] : ".";
  Frame4 f;
  draw_idle(f, IdleInfo{2, 78, "12/04", "(금)", "09:10", "마지막 08:52", "SD 14.7GB · 약 137시간"});          save(f, d + "/01_idle_pending.ppm");
  { IdleInfo w{2, 78, "12/04", "(금)", "09:10", "마지막 08:52", "SD 250MB · 약 2시간"}; w.sdWarn = true; draw_idle(f, w); save(f, d + "/01b_idle_sd_warn.ppm"); }
  draw_idle(f, IdleInfo{0, 15, "12/04", "(금)", "09:10", "마지막 08:52", "SD 14.7GB · 약 137시간"});          save(f, d + "/02_idle_clear.ppm");
  { IdleInfo w{0, 78, "12/04", "(금)", "09:10", "마지막 08:52", "SD 14.7GB · 약 137시간"}; w.wifi = WifiState::Unknown; draw_idle(f, w); save(f, d + "/02a_idle_wifi_unknown.ppm"); w.wifi = WifiState::Ok; draw_idle(f, w); save(f, d + "/02b_idle_wifi_ok.ppm"); w.wifi = WifiState::Failed; draw_idle(f, w); save(f, d + "/02c_idle_wifi_failed.ppm"); }
  draw_recording(f, RecordingView{Mode::Personal, "0:25", "시작 09:10 · 09:35 기준", 2, nullptr, nullptr}); save(f, d + "/03_rec.ppm");
  draw_recording(f, RecordingView{Mode::Meeting, "1:25", "시작 --:-- · --:-- 기준", 12, nullptr, nullptr}); save(f, d + "/04_rec_meeting_notime.ppm");
  draw_uploading(f, texts::UploadingTitle, UploadView{62, "49MB / 79MB", "41KB/s", "약 12분 남음", "2 / 3", "회의 · 41:08", "09:35"}); save(f, d + "/05_uploading.ppm");
  draw_uploading(f, texts::UploadingTitle, UploadView{-1, "", "", "", "", "", ""});               save(f, d + "/05b_uploading_prep.ppm");
  draw_recording(f, RecordingView{Mode::Personal, "0:55", "시작 09:10 · 10:05 기준", 2, texts::BatteryWarnTitle, texts::BatteryWarnLow}); save(f, d + "/03b_rec_battery_low.ppm");
  draw_recording(f, RecordingView{Mode::Personal, "1:20", "시작 09:10 · 10:30 기준", 2, texts::BatteryWarnTitle, texts::BatteryWarnCritical}); save(f, d + "/03c_rec_battery_critical.ppm");
  draw_uploaded(f, 2);                                                            save(f, d + "/06_uploaded.ppm");
  draw_pending(f, 2);                                                             save(f, d + "/07_pending.ppm");
  ListRow rows[6] = {{'p', "09:10", "41:08", 2}, {'p', "08:52", "03:21", 1}, {'m', "어제 17:30", "1h52m", 0},
                     {'p', "어제 12:03", "00:48", 3}, {'m', "12/2 9:00", "10:00", 0}, {'p', "12/01 08:00", "01:05", 0}};
  draw_list(f, rows, 6, 137, "09:35", 2, 23);                                                     save(f, d + "/08_list.ppm");
  draw_list(f, nullptr, 0, 0);                                                       save(f, d + "/09_list_empty.ppm");
  draw_error(f, texts::SdMissing, texts::CannotRecord, ErrorIcon::Sd);          save(f, d + "/10_sd_missing.ppm");
  draw_error(f, texts::SdFull, texts::SdFullLine, ErrorIcon::Sd);               save(f, d + "/11_sd_full.ppm");
  draw_error(f, texts::BatteryLow, texts::BatteryLowLine, ErrorIcon::Battery);  save(f, d + "/12_battery.ppm");
  draw_error(f, texts::ConfigCheck, texts::ConfigCheckLine, ErrorIcon::Warning); save(f, d + "/13_config.ppm");
  draw_setup(f, "EARDROP-ABCD", "12345678", "192.168.4.1");                       save(f, d + "/14_setup.ppm");
  return 0;
}
