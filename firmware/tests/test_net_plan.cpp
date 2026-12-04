#include <string>
#include <vector>
#include "check.h"
#include "upload_plan.h"
#include <cstdint>

static void test_visible_networks_keep_priority_order() {
  const std::vector<std::string> cfg = {"home", "phone", "cafe"};
  const std::vector<std::string> seen = {"cafe", "neighbor", "home"};
  const auto v = visible_networks(cfg, seen);
  CHECK_EQ((int)v.size(), 2);
  CHECK_EQ(v[0], 0);  // 집이 먼저
  CHECK_EQ(v[1], 2);
}
static void test_no_visible_network_is_empty() {
  CHECK(visible_networks({"home"}, {"other"}).empty());
  CHECK(visible_networks({}, {"x"}).empty());
}
static void test_chunk_sizer_shrinks_on_failure_and_regrows() {  // 끊기는 망에서는 조각을 줄이고, 안정해지면 되돌린다
  ChunkSizer c;
  CHECK_EQ(c.bytes(), 4u * 1024 * 1024);
  c.onFailure();
  CHECK_EQ(c.bytes(), 2u * 1024 * 1024);
  c.onFailure();
  c.onFailure();
  c.onFailure();
  c.onFailure();
  CHECK_EQ(c.bytes(), 256u * 1024);  // 하한
  c.onFailure();
  CHECK_EQ(c.bytes(), 256u * 1024);
  c.onSuccess();
  c.onSuccess();
  CHECK_EQ(c.bytes(), 256u * 1024);  // 연속 3번 성공해야 키운다
  c.onSuccess();
  CHECK_EQ(c.bytes(), 512u * 1024);
  for (int i = 0; i < 40; i++) c.onSuccess();
  CHECK_EQ(c.bytes(), 4u * 1024 * 1024);  // 상한
  c.onSuccess();
  c.onFailure();
  c.onSuccess();
  c.onSuccess();
  CHECK_EQ(c.bytes(), 2u * 1024 * 1024);  // 실패가 끼면 연속 횟수는 다시 센다
}
int main() {
  test_chunk_sizer_shrinks_on_failure_and_regrows();
  test_visible_networks_keep_priority_order();
  test_no_visible_network_is_empty();
  return g_failures ? 1 : 0;
}
