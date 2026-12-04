// AGC 명세 테스트(agc.h 설계 기준): 게이트, 목표·최대 게인, 상승 속도, 즉시 하강·리미터, 램프 연속성, 통계, 블록 크기.
#include <cmath>
#include <cstdint>
#include <cstdlib>
#include <vector>
#include "agc.h"
#include "check.h"

static const size_t kBlock = 512;  // 녹음 루프 블록 = 32 ms @ 16 kHz
static const double kPi = 3.14159265358979323846;

static double dbfsToLin(double db) { return 32768.0 * std::pow(10.0, db / 20.0); }

// 연속 위상 사인파(1 kHz). 진폭은 RMS 기준 dBFS로 지정.
struct Tone {
  double phase = 0;
  void fill(int16_t* s, size_t n, double rmsDbfs) {
    const double amp = dbfsToLin(rmsDbfs) * std::sqrt(2.0);
    for (size_t i = 0; i < n; i++) {
      s[i] = (int16_t)std::lround(amp * std::sin(phase));
      phase += 2 * kPi * 1000.0 / 16000.0;
    }
  }
};

static int peakOf(const int16_t* s, size_t n) {
  int p = 0;
  for (size_t i = 0; i < n; i++) p = std::max(p, std::abs((int)s[i]));
  return p;
}

static void testGateKeepsSilenceAndHiss() {
  Agc a;
  int16_t buf[kBlock];
  for (int b = 0; b < 100; b++) {
    for (size_t i = 0; i < kBlock; i++) buf[i] = 0;
    a.apply(buf, kBlock);
    for (size_t i = 0; i < kBlock; i++) CHECK_EQ(buf[i], (int16_t)0);
  }
  CHECK_NEAR(a.gain(), 1.0, 1e-6);
  // -60 dBFS RMS 잡음(게이트 아래): 게인 1.0 유지, 출력 그대로
  std::srand(7);
  const int amp = (int)(dbfsToLin(-60) * std::sqrt(3.0));  // 균등분포 RMS = amp/sqrt(3)
  for (int b = 0; b < 100; b++) {
    int16_t orig[kBlock];
    for (size_t i = 0; i < kBlock; i++) orig[i] = buf[i] = (int16_t)(std::rand() % (2 * amp + 1) - amp);
    a.apply(buf, kBlock);
    for (size_t i = 0; i < kBlock; i++) CHECK_EQ(buf[i], orig[i]);
  }
  CHECK_NEAR(a.gain(), 1.0, 1e-6);
  CHECK_NEAR(a.meanGain(), 1.0, 1e-6);
}

static void testQuietToneBoostedGraduallyCapped() {
  Agc a;
  Tone t;
  int16_t buf[kBlock];
  float last = 1.0f;
  // -40 dBFS 톤: 원하는 게인 100배 → 10배에서 멈춰야 한다. 20 dB / 5 dB/s = 4 s.
  for (int b = 0; b < 500; b++) {  // 16 s
    t.fill(buf, kBlock, -40);
    a.apply(buf, kBlock);
    CHECK(a.gain() >= last - 1e-6f);
    CHECK(a.gain() <= 10.0f + 1e-4f);
    last = a.gain();
    if (b == 30) CHECK(a.gain() < 5.0f);  // ~1 s 후엔 아직 한참 아래(+5 dB ≈ 1.78배)
  }
  CHECK_NEAR(a.gain(), 10.0, 1e-3);
  // 출력 RMS ≈ -40 + 20 = -20 dBFS
  double ss = 0;
  for (size_t i = 0; i < kBlock; i++) ss += (double)buf[i] * buf[i];
  CHECK_NEAR(20 * std::log10(std::sqrt(ss / kBlock) / 32768.0), -20.0, 0.5);
}

static void testReleaseRateBound() {
  const size_t sizes[] = {512, 160, 1600, 37};
  for (size_t n : sizes) {
    Agc a;
    Tone t;
    std::vector<int16_t> buf(n);
    for (int b = 0; b < 200; b++) {
      const float before = a.gain();
      t.fill(buf.data(), n, -45);
      a.apply(buf.data(), n);
      const double riseDb = 20 * std::log10(a.gain() / before);
      const double maxDb = 0.5 * ((double)n / 16000.0) / 0.1;
      CHECK(riseDb <= maxDb + 1e-4);
      if (b == 0) CHECK_NEAR(riseDb, maxDb, 1e-3);  // 처음엔 최대 속도로 오른다
    }
  }
}

static void testLoudBlockDropsImmediatelyNoClip() {
  Agc a;
  Tone t;
  int16_t buf[kBlock];
  for (int b = 0; b < 300; b++) { t.fill(buf, kBlock, -40); a.apply(buf, kBlock); }
  CHECK_NEAR(a.gain(), 10.0, 1e-3);
  // 갑자기 -6 dBFS RMS(피크 약 -3 dBFS) 블록: 첫 블록에서 바로 게인이 내려가고 클리핑 없음
  t.fill(buf, kBlock, -6);
  int16_t in[kBlock];
  for (size_t i = 0; i < kBlock; i++) in[i] = buf[i];
  a.apply(buf, kBlock);
  CHECK(a.gain() <= 1.0f + 1e-4f);
  CHECK(peakOf(buf, kBlock) <= 29205);
  for (size_t i = 0; i < kBlock; i++) CHECK(std::abs((int)buf[i]) <= std::abs((int)in[i]) * 10 + 1);
  // 리미터: 피크가 큰 짧은 펄스(RMS는 낮음)도 -1 dBFS를 넘지 않는다
  Agc b;
  for (int k = 0; k < 300; k++) { t.fill(buf, kBlock, -40); b.apply(buf, kBlock); }
  for (size_t i = 0; i < kBlock; i++) buf[i] = 0;
  buf[0] = 20000; buf[1] = -20000;
  b.apply(buf, kBlock);
  CHECK(peakOf(buf, kBlock) <= 29205);
  CHECK(b.gain() <= 29205.0f / 20000.0f + 1e-4f);
  // 입력이 이미 꽉 찬 경우: 게인 1.0, int16 그대로(오버플로 없음)
  Agc c;
  for (size_t i = 0; i < kBlock; i++) buf[i] = (i % 2) ? 32767 : -32768;
  c.apply(buf, kBlock);
  CHECK_EQ(buf[0], (int16_t)-32768);
  CHECK_EQ(buf[1], (int16_t)32767);
  CHECK_NEAR(c.gain(), 1.0, 1e-6);
}

static void testRampContinuity() {
  // DC 대신 일정 진폭 구형파(±A)를 써서 블록 경계에서 출력 크기가 튀지 않는지 본다.
  Agc a;
  int16_t buf[kBlock];
  const int A = (int)dbfsToLin(-35);
  int prevLast = -1;
  for (int b = 0; b < 200; b++) {
    for (size_t i = 0; i < kBlock; i++) buf[i] = (int16_t)((i % 2) ? A : -A);
    a.apply(buf, kBlock);
    // 블록 안 인접 샘플의 크기 차이와 경계의 크기 차이가 모두 작아야 한다
    for (size_t i = 1; i < kBlock; i++) CHECK(std::abs(std::abs((int)buf[i]) - std::abs((int)buf[i - 1])) <= 2);
    if (prevLast >= 0) {
      const int jump = std::abs(std::abs((int)buf[0]) - prevLast);
      CHECK(jump <= 2);
    }
    prevLast = std::abs((int)buf[kBlock - 1]);
  }
  CHECK(a.gain() > 5.0f);  // 실제로 게인이 움직인 상태에서 검사했는지
}

static void testMeanGainAndReset() {
  Agc a;
  CHECK_NEAR(a.meanGain(), 1.0, 1e-6);
  Tone t;
  int16_t buf[kBlock];
  double sum = 0;
  for (int b = 0; b < 50; b++) {
    t.fill(buf, kBlock, -40);
    a.apply(buf, kBlock);
    sum += a.gain();
  }
  CHECK_NEAR(a.meanGain(), sum / 50, 1e-4);
  CHECK(a.meanGain() > 1.0f);
  a.reset();
  CHECK_NEAR(a.gain(), 1.0, 1e-6);
  CHECK_NEAR(a.meanGain(), 1.0, 1e-6);
  // reset 후엔 처음 상태와 똑같이 동작(결정적)
  Agc fresh;
  int16_t x[kBlock], y[kBlock];
  Tone t1, t2;
  t1.fill(x, kBlock, -30);
  t2.fill(y, kBlock, -30);
  a.apply(x, kBlock);
  fresh.apply(y, kBlock);
  for (size_t i = 0; i < kBlock; i++) CHECK_EQ(x[i], y[i]);
}

static void testOddBlockSizes() {
  Agc a;
  a.apply(nullptr, 0);  // 아무것도 하지 않고 통계에도 들어가지 않는다
  CHECK_NEAR(a.gain(), 1.0, 1e-6);
  CHECK_NEAR(a.meanGain(), 1.0, 1e-6);
  int16_t one = 1000;  // -30 dBFS 단일 샘플: 게이트 위, 아주 조금만 오른다
  a.apply(&one, 1);
  CHECK(a.gain() > 1.0f && a.gain() < 1.001f);
  CHECK_EQ(one, (int16_t)1000);
  int16_t big = -32768;
  a.apply(&big, 1);
  CHECK_EQ(big, (int16_t)-32768);
  CHECK(a.gain() >= 1.0f);
  Tone t;
  std::vector<int16_t> buf(333);
  for (int b = 0; b < 400; b++) {
    t.fill(buf.data(), buf.size(), -40);
    a.apply(buf.data(), buf.size());
    CHECK(peakOf(buf.data(), buf.size()) <= 29205);
  }
  CHECK(a.gain() <= 10.0f + 1e-4f);
  CHECK(a.gain() > 9.9f);
}

int main() {
  testGateKeepsSilenceAndHiss();
  testQuietToneBoostedGraduallyCapped();
  testReleaseRateBound();
  testLoudBlockDropsImmediatelyNoClip();
  testRampContinuity();
  testMeanGainAndReset();
  testOddBlockSizes();
  return g_failures ? 1 : 0;
}
