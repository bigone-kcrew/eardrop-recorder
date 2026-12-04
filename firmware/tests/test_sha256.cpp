#include <string>
#include <vector>
#include "check.h"
#include "sha256.h"

static void test_abc() {
  Sha256 s;
  s.update(reinterpret_cast<const uint8_t*>("abc"), 3);
  CHECK_EQ(s.hexFinal(), std::string("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"));
}

static void test_empty() {
  Sha256 s;
  CHECK_EQ(s.hexFinal(), std::string("e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"));
}

static void test_million_a_in_chunks() {
  Sha256 s;
  std::vector<uint8_t> chunk(4096, 'a');
  size_t left = 1000000;
  while (left) {
    size_t n = left < chunk.size() ? left : chunk.size();
    s.update(chunk.data(), n);
    left -= n;
  }
  CHECK_EQ(s.hexFinal(), std::string("cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0"));
}

static void test_chunked_equals_whole() {
  std::vector<uint8_t> data(1 << 20);
  for (size_t i = 0; i < data.size(); i++) data[i] = (uint8_t)(i * 31 + 7);
  Sha256 a, b;
  a.update(data.data(), data.size());
  for (size_t i = 0; i < data.size(); i += 1000) b.update(data.data() + i, std::min<size_t>(1000, data.size() - i));
  CHECK_EQ(a.hexFinal(), b.hexFinal());
}

int main() {
  test_abc();
  test_empty();
  test_million_a_in_chunks();
  test_chunked_equals_whole();
  return g_failures ? 1 : 0;
}
