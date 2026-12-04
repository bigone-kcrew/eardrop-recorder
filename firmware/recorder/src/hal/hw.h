// 보드 핀 (Waveshare ESP32-S3-ePaper-1.54G, 공식 예제 기준)
#pragma once
namespace hw {
constexpr int kBtnBoot = 0;
constexpr int kBtnPwr = 18;
constexpr int kLed = 3;        // LOW=초록(켜짐), HIGH/입력=꺼짐; 빨강 없음 — USB의 빨간 불은 충전 표시등
constexpr int kEpdPwr = 6;     // LOW=켬
constexpr int kAudioPwr = 42;  // LOW=켬
constexpr int kVbatHold = 17;  // HIGH=배터리로 켜진 상태 유지
constexpr int kSpkAmp = 46;
constexpr int kSda = 47, kScl = 48;
constexpr int kI2sMclk = 14, kI2sBclk = 15, kI2sWs = 38, kI2sDout = 45, kI2sDin = 16;
constexpr int kSdClk = 39, kSdCmd = 41, kSdD0 = 40;
constexpr int kVbatAdc = 4;    // 배터리 전압 = ADC mV x 2
}  // namespace hw
