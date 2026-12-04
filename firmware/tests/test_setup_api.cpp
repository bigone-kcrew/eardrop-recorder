#include "check.h"
#include "config.h"
#include "setup_page.h"

static Config current() {
  Config c;
  c.deviceId = "keep-device";
  c.wifi = {{"wifi-1", "password-one"}, {"wifi-2", "password-two"}};
  c.personal = {"https://personal/rec", "personal-secret", std::string(64, 'a')};
  c.meeting = {"https://meeting/rec", "meeting-secret", std::string(64, 'B')};
  c.sampleRate = 48000; c.micGainDb = 24; c.agc = false;
  c.keepDays = 6; c.keepDaysMeeting = 12; c.playVolume = 80;
  c.uploadEnabled = true;
  return c;
}
int main() {
  const Config c = current();
  const std::string original = config_to_json(c);
  const ServerCfg pairing{"https://192.168.1.2:8443", "new-secret", std::string(64, 'C')};
  Config out = c;
  std::string err;
  CHECK(apply_server_pairing(c, "personal", pairing, out, err));
  Config expected = c;
  expected.personal = pairing;
  expected.personal.pin = std::string(64, 'c');
  CHECK_EQ(config_to_json(out), config_to_json(expected));
  CHECK(out.uploadEnabled);
  CHECK_EQ(config_to_json(c), original);
  CHECK(apply_server_pairing(c, "meeting", pairing, out, err));
  expected = c; expected.meeting = pairing; expected.meeting.pin = std::string(64, 'c');
  CHECK_EQ(config_to_json(out), config_to_json(expected));
  for (const std::string mode : {"", "all", "PERSONAL"}) {
    out = c;
    CHECK(!apply_server_pairing(c, mode, pairing, out, err));
    CHECK(!err.empty());
    CHECK_EQ(config_to_json(out), original);
  }
  for (const std::string url : {"", "http://pc:8443", "https:///", "https://", "https://user@pc", "https://pc:0", "https://pc:65536", "https://pc:abc", "https://pc#frag", "https://pc?q=x", "https://pc/", "https://pc\r\nX:1"}) {
    ServerCfg bad = pairing; bad.url = url; out = c;
    CHECK(!apply_server_pairing(c, "personal", bad, out, err));
    CHECK_EQ(config_to_json(out), original);
  }
  for (const std::string token : {"", "\r\nheader", "has space"}) {
    ServerCfg bad = pairing; bad.token = token; out = c;
    CHECK(!apply_server_pairing(c, "personal", bad, out, err));
    CHECK_EQ(config_to_json(out), original);
  }
  for (const std::string pin : {"", "broken", " : "}) {
    ServerCfg bad = pairing; bad.pin = pin; out = c;
    CHECK(!apply_server_pairing(c, "personal", bad, out, err));
    CHECK_EQ(config_to_json(out), original);
  }
  Config invalid = c; invalid.micGainDb = 25; out = c;
  CHECK(!apply_server_pairing(invalid, "personal", pairing, out, err));
  CHECK_EQ(config_to_json(out), original);
  CHECK_EQ(setup_status_json("device\"\\\n", "0.3.0", 3950, "csrf"),
           "{\"device_id\":\"device\\\"\\\\\\u000a\",\"firmware\":\"0.3.0\",\"battery_mv\":3950,\"csrf\":\"csrf\"}");
  CHECK(!fw_update_battery_ok(0));
  CHECK(!fw_update_battery_ok(3799));
  CHECK(fw_update_battery_ok(3800));
  CHECK(fw_update_battery_ok(4200));
  return g_failures ? 1 : 0;
}
