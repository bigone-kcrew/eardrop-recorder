use eardrop_firmware_core::{Button, Gesture};
use eardrop_firmware_core::ui_state::{ActType, Mode, PressCounter, UiMachine, UiState};

#[test]
fn dual_server_idle_and_list() {
    let mut ui = UiMachine::default();
    let a = ui.on_gesture(0, Button::Boot, Gesture::Short);
    assert_eq!((a.kind, a.mode, a.n), (ActType::StartRecording, Mode::Personal, 0));
    assert_eq!(ui.on_gesture(0, Button::Pwr, Gesture::Short).mode, Mode::Meeting);
    assert_eq!(ui.state(), UiState::Idle);
    assert_eq!(ui.on_gesture(0, Button::Pwr, Gesture::Long).kind, ActType::PowerOff);
    assert_eq!(ui.on_gesture(0, Button::Boot, Gesture::Long).kind, ActType::OpenList);
    assert_eq!(ui.state(), UiState::List);
    assert_eq!(ui.on_gesture(0, Button::Boot, Gesture::Short).kind, ActType::SelectItem);
    assert_eq!(ui.on_gesture(0, Button::Pwr, Gesture::Short).kind, ActType::PageKey);
    assert_eq!(ui.on_gesture(0, Button::Pwr, Gesture::Long).kind, ActType::SendNow);
    assert_eq!(ui.on_gesture(0, Button::Boot, Gesture::Long).kind, ActType::CloseList);
    assert_eq!(ui.state(), UiState::Idle);
}

#[test]
fn single_server_swaps_list_controls() {
    let mut ui = UiMachine::default();
    ui.set_dual_server_buttons(false);
    assert_eq!(ui.on_gesture(0, Button::Boot, Gesture::Long).kind, ActType::None);
    assert_eq!(ui.on_gesture(0, Button::Pwr, Gesture::Short).kind, ActType::OpenList);
    assert_eq!(ui.on_gesture(0, Button::Pwr, Gesture::Short).kind, ActType::SelectItem);
    assert_eq!(ui.on_gesture(0, Button::Boot, Gesture::Short).kind, ActType::PageKey);
    assert_eq!(ui.on_gesture(0, Button::Boot, Gesture::Long).kind, ActType::SendNow);
    assert_eq!(ui.on_gesture(0, Button::Pwr, Gesture::Long).kind, ActType::CloseList);
    assert_eq!(ui.on_gesture(0, Button::Pwr, Gesture::Long).kind, ActType::PowerOff);
}

#[test]
fn recording_stop_guard_marker_and_force_idle() {
    let mut ui = UiMachine::default();
    ui.on_recording_started(u32::MAX - 999);
    assert_eq!(ui.on_gesture(1999, Button::Boot, Gesture::Short).kind, ActType::None);
    assert_eq!(ui.on_gesture(2000, Button::Boot, Gesture::Short).kind, ActType::StopRecording);
    assert_eq!(ui.on_gesture(0, Button::Pwr, Gesture::Short).kind, ActType::AddMarker);
    assert_eq!(ui.on_gesture(3000, Button::Pwr, Gesture::Long).kind, ActType::None);
    ui.force_idle();
    assert_eq!(ui.state(), UiState::Recording);
    ui.on_recording_stopped();
    assert_eq!(ui.state(), UiState::Idle);
    ui.on_gesture(0, Button::Boot, Gesture::Long);
    ui.force_idle();
    assert_eq!(ui.state(), UiState::Idle);
}

#[test]
fn counter_window_wrap_and_reset() {
    let mut c = PressCounter::default();
    c.on_short(0);
    c.on_short(300);
    c.on_short(600);
    assert_eq!(c.poll(2099), 0);
    assert_eq!(c.poll(2100), 3);
    assert_eq!(c.poll(2200), 0);
    let mut c = PressCounter::new(500);
    c.on_short(u32::MAX - 100);
    assert_eq!(c.poll(398), 0);
    assert_eq!(c.poll(399), 1);
    c.on_short(400);
    c.reset();
    assert_eq!(c.poll(9999), 0);
}
