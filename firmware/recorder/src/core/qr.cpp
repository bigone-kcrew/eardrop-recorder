#include <algorithm>
#include "qr.h"

uint8_t qr_gf_mul(uint8_t a, uint8_t b) {
  int r = 0;
  for (int i = 7; i >= 0; i--) {
    r = (r << 1) ^ ((r >> 7) * 0x11D);
    r ^= ((b >> i) & 1) * a;
  }
  return (uint8_t)r;
}

std::vector<uint8_t> qr_rs_remainder(const std::vector<uint8_t>& data, int ecLen) {
  std::vector<uint8_t> gen(ecLen, 0);
  gen[ecLen - 1] = 1;
  uint8_t root = 1;
  for (int i = 0; i < ecLen; i++) {
    for (int j = 0; j < ecLen; j++) {
      gen[j] = qr_gf_mul(gen[j], root);
      if (j + 1 < ecLen) gen[j] ^= gen[j + 1];
    }
    root = qr_gf_mul(root, 2);
  }
  std::vector<uint8_t> rem(ecLen, 0);
  for (uint8_t b : data) {
    const uint8_t factor = b ^ rem[0];
    rem.erase(rem.begin());
    rem.push_back(0);
    for (int i = 0; i < ecLen; i++) rem[i] ^= qr_gf_mul(gen[i], factor);
  }
  return rem;
}

int qr_format_bits(int eccBits, int mask) {
  const int data = (eccBits << 3) | mask;
  int rem = data;
  for (int i = 0; i < 10; i++) rem = (rem << 1) ^ ((rem >> 9) * 0x537);
  return ((data << 10) | rem) ^ 0x5412;
}

namespace {
struct Spec { int dataCw, ecPerBlock, blocks; };
// [버전-1][0=M,1=L]
const Spec kSpec[6][2] = {
    {{16, 10, 1}, {19, 7, 1}},  {{28, 16, 1}, {34, 10, 1}}, {{44, 26, 1}, {55, 15, 1}},
    {{64, 18, 2}, {80, 20, 1}}, {{86, 24, 2}, {108, 26, 1}}, {{108, 16, 4}, {136, 18, 2}},
};
const int kEccBits[2] = {0, 1};  // M=00, L=01

struct Grid {
  int n;
  std::vector<uint8_t> mod, fn;
  explicit Grid(int size) : n(size), mod((size_t)size * size, 0), fn((size_t)size * size, 0) {}
  void set(int x, int y, bool dark) { mod[(size_t)y * n + x] = dark; fn[(size_t)y * n + x] = 1; }
  bool dark(int x, int y) const { return mod[(size_t)y * n + x]; }
};

void draw_finder(Grid& g, int cx, int cy) {
  for (int dy = -4; dy <= 4; dy++)
    for (int dx = -4; dx <= 4; dx++) {
      const int x = cx + dx, y = cy + dy;
      if (x < 0 || y < 0 || x >= g.n || y >= g.n) continue;
      const int d = std::max(dx < 0 ? -dx : dx, dy < 0 ? -dy : dy);
      g.set(x, y, d != 2 && d != 4);
    }
}
void draw_format(Grid& g, int eccBits, int mask) {
  const int bits = qr_format_bits(eccBits, mask);
  auto b = [&](int i) { return ((bits >> i) & 1) != 0; };
  for (int i = 0; i <= 5; i++) g.set(8, i, b(i));
  g.set(8, 7, b(6));
  g.set(8, 8, b(7));
  g.set(7, 8, b(8));
  for (int i = 9; i < 15; i++) g.set(14 - i, 8, b(i));
  for (int i = 0; i < 8; i++) g.set(g.n - 1 - i, 8, b(i));
  for (int i = 8; i < 15; i++) g.set(8, g.n - 15 + i, b(i));
  g.set(8, g.n - 8, true);  // 항상 검은 모듈
}
void draw_function(Grid& g, int version) {
  for (int i = 0; i < g.n; i++) {
    g.set(6, i, i % 2 == 0);
    g.set(i, 6, i % 2 == 0);
  }
  draw_finder(g, 3, 3);
  draw_finder(g, g.n - 4, 3);
  draw_finder(g, 3, g.n - 4);
  if (version >= 2) {
    const int c = g.n - 7;
    for (int dy = -2; dy <= 2; dy++)
      for (int dx = -2; dx <= 2; dx++) {
        const int d = std::max(dx < 0 ? -dx : dx, dy < 0 ? -dy : dy);
        g.set(c + dx, c + dy, d != 1);
      }
  }
  draw_format(g, 0, 0);  // 자리만 잡는다(나중에 실제 값으로 다시 쓴다)
}

void place_data(Grid& g, const std::vector<uint8_t>& cw, int remainder) {
  size_t i = 0;
  const size_t total = cw.size() * 8 + remainder;
  for (int right = g.n - 1; right >= 1; right -= 2) {
    if (right == 6) right = 5;
    for (int vert = 0; vert < g.n; vert++)
      for (int j = 0; j < 2; j++) {
        const int x = right - j;
        const bool up = ((right + 1) & 2) == 0;
        const int y = up ? g.n - 1 - vert : vert;
        if (g.fn[(size_t)y * g.n + x] || i >= total) continue;
        g.mod[(size_t)y * g.n + x] = i < cw.size() * 8 ? ((cw[i >> 3] >> (7 - (i & 7))) & 1) : 0;
        i++;
      }
  }
}
bool mask_bit(int mask, int x, int y) {
  switch (mask) {
    case 0: return (x + y) % 2 == 0;
    case 1: return y % 2 == 0;
    case 2: return x % 3 == 0;
    case 3: return (x + y) % 3 == 0;
    case 4: return (x / 3 + y / 2) % 2 == 0;
    case 5: return x * y % 2 + x * y % 3 == 0;
    case 6: return (x * y % 2 + x * y % 3) % 2 == 0;
    default: return ((x + y) % 2 + x * y % 3) % 2 == 0;
  }
}
void apply_mask(Grid& g, int mask) {
  for (int y = 0; y < g.n; y++)
    for (int x = 0; x < g.n; x++)
      if (!g.fn[(size_t)y * g.n + x] && mask_bit(mask, x, y)) g.mod[(size_t)y * g.n + x] ^= 1;
}

int run_penalty(const std::vector<int>& line) {  // 같은 색 연속 5개 이상 + 찾기 무늬 닮은 꼴
  int p = 0, run = 1;
  for (size_t i = 1; i <= line.size(); i++) {
    if (i < line.size() && line[i] == line[i - 1]) run++;
    else { if (run >= 5) p += 3 + (run - 5); run = 1; }
  }
  static const int pat[7] = {1, 0, 1, 1, 1, 0, 1};
  for (size_t i = 0; i + 7 <= line.size(); i++) {
    bool m = true;
    for (int k = 0; k < 7; k++) if (line[i + k] != pat[k]) { m = false; break; }
    if (!m) continue;
    bool l = i >= 4, r = i + 7 + 4 <= line.size();
    for (size_t k = 1; l && k <= 4; k++) if (line[i - k]) l = false;
    for (size_t k = 0; r && k < 4; k++) if (line[i + 7 + k]) r = false;
    if (l || r) p += 40;
  }
  return p;
}
int penalty(const Grid& g) {
  int p = 0, dark = 0;
  std::vector<int> line(g.n);
  for (int y = 0; y < g.n; y++) {
    for (int x = 0; x < g.n; x++) { line[x] = g.dark(x, y); dark += line[x]; }
    p += run_penalty(line);
  }
  for (int x = 0; x < g.n; x++) {
    for (int y = 0; y < g.n; y++) line[y] = g.dark(x, y);
    p += run_penalty(line);
  }
  for (int y = 0; y + 1 < g.n; y++)
    for (int x = 0; x + 1 < g.n; x++) {
      const bool c = g.dark(x, y);
      if (c == g.dark(x + 1, y) && c == g.dark(x, y + 1) && c == g.dark(x + 1, y + 1)) p += 3;
    }
  const int total = g.n * g.n;
  int k = 0, diff = dark * 20 - total * 10;
  if (diff < 0) diff = -diff;
  while (diff > total) { diff -= total; k++; }  // 50%에서 5%p 벗어날 때마다 +10
  return p + k * 10;
}
}  // namespace

bool qr_encode(const std::string& text, QrCode& out) {
  const size_t len = text.size();
  int ver = 0, ecc = 0;
  for (int e = 0; e < 2 && !ver; e++)
    for (int v = 1; v <= 6; v++) {
      if ((kSpec[v - 1][e].dataCw * 8 - 12) / 8 >= (int)len) { ver = v; ecc = e; break; }
    }
  if (!ver || len > 255) return false;
  const Spec& s = kSpec[ver - 1][ecc];

  std::vector<uint8_t> data;  // 모드 0100 + 길이 8비트 + 바이트들 + 끝 + 채우기
  {
    std::vector<int> bits;
    auto put = [&](unsigned v, int n) { for (int i = n - 1; i >= 0; i--) bits.push_back((v >> i) & 1); };
    put(4, 4);
    put((unsigned)len, 8);
    for (unsigned char c : text) put(c, 8);
    const size_t cap = (size_t)s.dataCw * 8;
    for (int i = 0; i < 4 && bits.size() < cap; i++) bits.push_back(0);
    while (bits.size() % 8) bits.push_back(0);
    data.assign(bits.size() / 8, 0);
    for (size_t i = 0; i < bits.size(); i++) data[i / 8] |= bits[i] << (7 - i % 8);
    for (uint8_t pad = 0xEC; data.size() < (size_t)s.dataCw; pad ^= 0xEC ^ 0x11) data.push_back(pad);
  }
  const int per = s.dataCw / s.blocks;
  std::vector<std::vector<uint8_t>> blk, ec;
  for (int b = 0; b < s.blocks; b++) {
    blk.emplace_back(data.begin() + b * per, data.begin() + (b + 1) * per);
    ec.push_back(qr_rs_remainder(blk.back(), s.ecPerBlock));
  }
  std::vector<uint8_t> cw;
  for (int i = 0; i < per; i++) for (int b = 0; b < s.blocks; b++) cw.push_back(blk[b][i]);
  for (int i = 0; i < s.ecPerBlock; i++) for (int b = 0; b < s.blocks; b++) cw.push_back(ec[b][i]);

  Grid g(17 + 4 * ver);
  draw_function(g, ver);
  place_data(g, cw, ver >= 2 ? 7 : 0);
  int best = 0, bestP = 1 << 30;
  for (int m = 0; m < 8; m++) {
    apply_mask(g, m);
    draw_format(g, kEccBits[ecc], m);
    const int p = penalty(g);
    if (p < bestP) { bestP = p; best = m; }
    apply_mask(g, m);  // 되돌리기
  }
  apply_mask(g, best);
  draw_format(g, kEccBits[ecc], best);
  out.size = g.n;
  out.modules = g.mod;
  return true;
}

std::string wifi_qr_payload(const std::string& ssid, const std::string& password) {
  auto esc = [](const std::string& s) {
    std::string r;
    for (char c : s) {
      if (c == '\\' || c == ';' || c == ',' || c == '"' || c == ':') r += '\\';
      r += c;
    }
    return r;
  };
  return "WIFI:T:WPA;S:" + esc(ssid) + ";P:" + esc(password) + ";;";
}
