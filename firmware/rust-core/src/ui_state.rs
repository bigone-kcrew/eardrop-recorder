//! UI button actions and transitions, independent of board I/O.
use crate::{Button, Gesture};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode { Personal, Meeting }
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UiState { Idle, Recording, List }
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActType { None, StartRecording, StopRecording, AddMarker, OpenList, CloseList, PowerOff, SendNow, PageKey, SelectItem }
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Action { pub kind: ActType, pub mode: Mode, pub n: i32 }
impl Default for Action {
    fn default() -> Self { Self { kind: ActType::None, mode: Mode::Personal, n: 0 } }
}

pub struct UiMachine {
    dual_server_buttons: bool,
    state: UiState,
    started_at: u32,
}
impl Default for UiMachine {
    fn default() -> Self { Self { dual_server_buttons: true, state: UiState::Idle, started_at: 0 } }
}
impl UiMachine {
    pub fn set_dual_server_buttons(&mut self, enabled: bool) { self.dual_server_buttons = enabled; }
    pub fn state(&self) -> UiState { self.state }
    pub fn on_gesture(&mut self, now_ms: u32, button: Button, gesture: Gesture) -> Action {
        let mut action = Action::default();
        if gesture == Gesture::None { return action; }
        match self.state {
            UiState::Idle => match (button, gesture) {
                (Button::Boot, Gesture::Short) => action.kind = ActType::StartRecording,
                (Button::Pwr, Gesture::Short) if self.dual_server_buttons => {
                    action.kind = ActType::StartRecording;
                    action.mode = Mode::Meeting;
                }
                (Button::Pwr, Gesture::Short) => {
                    action.kind = ActType::OpenList;
                    self.state = UiState::List;
                }
                (Button::Boot, Gesture::Long) if self.dual_server_buttons => {
                    action.kind = ActType::OpenList;
                    self.state = UiState::List;
                }
                (Button::Pwr, Gesture::Long) => action.kind = ActType::PowerOff,
                _ => {}
            },
            UiState::Recording => match (button, gesture) {
                (Button::Boot, Gesture::Short) if now_ms.wrapping_sub(self.started_at) >= 3000 => action.kind = ActType::StopRecording,
                (Button::Pwr, Gesture::Short) => action.kind = ActType::AddMarker,
                _ => {}
            },
            UiState::List => {
                let selection_button = (button == Button::Boot) == self.dual_server_buttons;
                match (selection_button, gesture) {
                    (true, Gesture::Short) => action.kind = ActType::SelectItem,
                    (true, Gesture::Long) => { action.kind = ActType::CloseList; self.state = UiState::Idle; }
                    (false, Gesture::Short) => action.kind = ActType::PageKey,
                    (false, Gesture::Long) => action.kind = ActType::SendNow,
                    _ => {}
                }
            }
        }
        action
    }
    pub fn on_recording_started(&mut self, now_ms: u32) { self.state = UiState::Recording; self.started_at = now_ms; }
    pub fn on_recording_stopped(&mut self) { self.state = UiState::Idle; }
    pub fn force_idle(&mut self) { if self.state == UiState::List { self.state = UiState::Idle; } }
}

pub struct PressCounter { window: u32, count: i32, last: u32 }
impl Default for PressCounter { fn default() -> Self { Self::new(1500) } }
impl PressCounter {
    pub fn new(window_ms: u32) -> Self { Self { window: window_ms, count: 0, last: 0 } }
    pub fn on_short(&mut self, now_ms: u32) { self.count += 1; self.last = now_ms; }
    pub fn poll(&mut self, now_ms: u32) -> i32 {
        if self.count > 0 && now_ms.wrapping_sub(self.last) >= self.window {
            let count = self.count;
            self.count = 0;
            return count;
        }
        0
    }
    pub fn reset(&mut self) { self.count = 0; }
}
