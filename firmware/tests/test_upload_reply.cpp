#include <string>
#include "check.h"
#include "upload_reply.h"

static const uint64_t MB4 = 4ull * 1024 * 1024;

static void test_json_u64() {
  uint64_t v = 0;
  CHECK(json_u64("{\"offset\": 123, \"x\":1}", "offset", v));
  CHECK_EQ(v, 123ull);
  CHECK(json_u64("{\"received\":4194304}", "received", v));
  CHECK_EQ(v, MB4);
  CHECK(!json_u64("{\"x\":1}", "offset", v));
  CHECK(!json_u64("{\"offset\":\"abc\"}", "offset", v));
  CHECK(!json_u64("<html>", "offset", v));
}
static void test_json_bool_and_str() {
  bool b = false;
  CHECK(json_bool("{\"ok\":true}", "ok", b) && b);
  CHECK(json_bool("{\"ok\": false}", "ok", b) && !b);
  CHECK(!json_bool("{\"ok\":\"true\"}", "ok", b));  // 문자열 "true"는 불리언이 아니다
  std::string s;
  CHECK(json_str("{\"upload_id\":\"abc123\"}", "upload_id", s) && s == "abc123");
  CHECK(json_str("{\"error\":\"a\\\"b\"}", "error", s) && s == "a\"b");
  CHECK(!json_str("{\"error\":5}", "error", s));
}

// ---- 조각 전송 응답 ----
static void test_put_200_without_json_is_not_advance() {  // C1: HTML 같은 200을 받은 것으로 치면 안 된다
  Decision d = decide_put(200, "<html>ok</html>", 0, 1000);
  CHECK(d.step == Step::Fail);
  CHECK(decide_put(200, "", 0, 1000).step == Step::Fail);
  CHECK(decide_put(200, "{\"x\":1}", 0, 1000).step == Step::Fail);
}
static void test_put_200_received_advances() {
  Decision d = decide_put(200, "{\"received\":4194304}", 0, MB4);
  CHECK(d.step == Step::Advance);
  CHECK_EQ(d.offset, MB4);
  d = decide_put(200, "{\"received\":1000}", 0, MB4);  // 서버가 일부만 받음
  CHECK(d.step == Step::Advance);
  CHECK_EQ(d.offset, 1000ull);
}
static void test_put_200_no_progress_fails() {
  CHECK(decide_put(200, "{\"received\":0}", 0, 1000).step == Step::Fail);
  Decision d = decide_put(200, "{\"received\":50}", 100, 1000);  // 서버가 더 적게 가졌다 → 그 위치부터 다시
  CHECK(d.step == Step::Resync);
  CHECK_EQ(d.offset, 50ull);
}
static void test_put_409_resync_and_no_infinite_loop() {  // I1
  Decision d = decide_put(409, "{\"offset\":4194304}", 8 * 1024 * 1024, MB4);
  CHECK(d.step == Step::Resync);
  CHECK_EQ(d.offset, MB4);
  CHECK(decide_put(409, "{\"error\":\"id_conflict\"}", 0, 1000).step == Step::Conflict);
  CHECK(decide_put(409, "", 0, 1000).step == Step::Fail);                    // offset 없음
  CHECK(decide_put(409, "{\"offset\":100}", 100, 1000).step == Step::Fail);  // 보낸 위치와 같으면 제자리 반복
}
static void test_put_other_codes() {
  CHECK(decide_put(410, "{}", 0, 1).step == Step::Restart);
  CHECK(decide_put(401, "{}", 0, 1).step == Step::Auth);
  CHECK(decide_put(403, "{}", 0, 1).step == Step::Auth);
  CHECK(decide_put(503, "", 0, 1).step == Step::Retry);
  CHECK(decide_put(-1, "", 0, 1).step == Step::Retry);
  CHECK(decide_put(413, "{}", 0, 1).step == Step::Fail);
}

// ---- 완료(finish) 응답 ----
static void test_finish_requires_ok_true() {  // C1
  CHECK(decide_finish(200, "{\"ok\":true}", 1000).step == Step::Done);
  CHECK(decide_finish(200, "{}", 1000).step == Step::Fail);
  CHECK(decide_finish(200, "{\"ok\":false}", 1000).step == Step::Fail);
  CHECK(decide_finish(200, "<html>placeholder</html>", 1000).step == Step::Fail);
}
static void test_finish_409_cases() {
  Decision d = decide_finish(409, "{\"offset\":500}", 1000);
  CHECK(d.step == Step::Resync);
  CHECK_EQ(d.offset, 500ull);
  CHECK(decide_finish(409, "{\"offset\":1000}", 1000).step == Step::Fail);  // 이미 끝까지인데 409 → 반복 방지
  CHECK(decide_finish(409, "{\"error\":\"id_conflict\"}", 1000).step == Step::Conflict);
  CHECK(decide_finish(409, "", 1000).step == Step::Fail);
}
static void test_finish_other_codes() {
  CHECK(decide_finish(410, "{}", 1).step == Step::Restart);
  CHECK(decide_finish(422, "{\"error\":\"sha256_mismatch\"}", 1).step == Step::Fail);
  CHECK(decide_finish(502, "", 1).step == Step::Retry);
  CHECK(decide_finish(401, "", 1).step == Step::Auth);
}

// ---- 시작(start) 응답 ----
static void test_start_replies() {
  StartReply r = decide_start(200, "{\"upload_id\":\"u1\",\"offset\":8388608,\"done\":false}", 100 * 1024 * 1024);
  CHECK(r.step == Step::Advance);
  CHECK_EQ(r.uploadId, std::string("u1"));
  CHECK_EQ(r.offset, 8388608ull);
  CHECK(!r.done);
  r = decide_start(200, "{\"upload_id\":\"u1\",\"offset\":5,\"done\":true}", 1000);
  CHECK(r.done);
  CHECK_EQ(r.offset, 1000ull);                                  // 이미 끝난 업로드는 offset = 전체
  CHECK(decide_start(200, "{\"offset\":0}", 1000).step == Step::Fail);  // upload_id 없음
  CHECK(decide_start(200, "<html>", 1000).step == Step::Fail);
  CHECK(decide_start(409, "{\"error\":\"id_conflict\"}", 1000).step == Step::Conflict);
  CHECK(decide_start(409, "{}", 1000).step == Step::Fail);
  CHECK(decide_start(401, "{}", 1000).step == Step::Auth);
  CHECK(decide_start(-1, "", 1000).step == Step::Retry);
}

int main() {
  test_json_u64();
  test_json_bool_and_str();
  test_put_200_without_json_is_not_advance();
  test_put_200_received_advances();
  test_put_200_no_progress_fails();
  test_put_409_resync_and_no_infinite_loop();
  test_put_other_codes();
  test_finish_requires_ok_true();
  test_finish_409_cases();
  test_finish_other_codes();
  test_start_replies();
  return g_failures ? 1 : 0;
}
