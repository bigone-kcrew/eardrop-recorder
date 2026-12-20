// 자동 음량 조절(AGC). 16 kHz 모노 int16 블록 단위로 처리한다(녹음 루프는 512샘플 = 32 ms씩 부른다).
//
// 설계 (eardrop 자체 설계):
//  1. 블록마다 RMS와 피크를 float로 잰다.
//  2. 노이즈 게이트: RMS < -55 dBFS(약 58)이면 게인을 바꾸지 않는다(무음·잡음을 키우지 않음).
//  3. 목표 RMS -20 dBFS(약 3277). 원하는 게인 = 목표/RMS, [1.0, 10.0]로 제한(줄이지 않음, 최대 +20 dB).
//  4. dB 기준 비대칭 평활: 내릴 때는 즉시, 올릴 때는 오디오 100 ms당 최대 +0.5 dB(블록 길이 n/16000 s 비례).
//  5. 피크 리미터: 피크×게인이 -1 dBFS(29205)를 넘으면 그 블록의 게인을 맞춰 줄이고 다음 블록에도 이어 쓴다.
//     단 AGC가 입력을 깎지는 않으므로 1.0 아래로는 내리지 않는다(이미 -1 dBFS를 넘는 입력은 그대로 통과).
//  6. 블록 안에서는 이전 게인→새 게인으로 선형 램프(경계의 딸깍 소리 방지). 램프 시작값도 리미터 상한을 지킨다.
//     반올림 후 int16 범위로 포화.
// apply()는 동적 할당이 없고 결정적이다. meanGain()은 블록별 적용 게인(블록 끝 값)의 평균.
#pragma once
#include <cstddef>
#include <cstdint>

class Agc {
 public:
  void apply(int16_t* s, size_t n);
  float gain() const { return gain_; }
  float meanGain() const;  // 처리한 블록이 없으면 1.0
  void reset();

 private:
  float gain_ = 1.0f;
  double gainSum_ = 0;
  uint32_t count_ = 0;
};
