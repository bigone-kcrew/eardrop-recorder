// 즉각 피드백: LED(GPIO3)와 비프음. 비프는 코덱을 쓰므로 녹음·재생 중에는 호출하지 않는다.
#pragma once
namespace feedback {
void led_green();
void led_off();          // 핀을 입력(떠 있음)으로 두어 꺼진다. 딥슬립 중 전류도 줄인다.
void led_flash_green();  // 초록 빠른 3번 번쩍(80ms 켬/80ms 끔). 마커 확인·오류 표시용. 점멸 중이면 원래 점멸로 돌아간다
void led_blink(bool on); // 녹음 중 초록 1초 점멸(500ms 켬/500ms 끔)
void led_blink_period(unsigned ms);  // 점멸 반주기 변경(배터리 경고는 200ms로 빠르게)
void beep(int count);    // 낮고 부드러운 180ms 안내음을 count번
void recording_start_sound();  // 코덱을 쓰므로 녹음 시작 전에만 호출한다
void recording_stop_sound(bool dropped);
void open_list_sound();
}  // namespace feedback
