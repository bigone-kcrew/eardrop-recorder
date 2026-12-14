//! Keep the last requested screen. The display thread owns its framebuffer
//! and GPIOs, so slow e-paper refreshes never block audio capture.
use eardrop_firmware_core::{
    screen::{self, CaptureStatus, Frame4, RecordingView},
    ui_state::Mode,
};
use std::sync::Mutex;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum View {
    Status(CaptureStatus),
    Recording {
        mode: Mode,
        minutes: u16,
        markers: u16,
    },
}
pub struct Screens(Mutex<View>);

impl Screens {
    pub fn new() -> Self {
        Self(Mutex::new(View::Status(CaptureStatus::Ready)))
    }
    pub fn set(&self, view: View) {
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) = view;
    }
    pub fn changed(&self, shown: Option<View>) -> Option<View> {
        let latest = *self.0.lock().unwrap_or_else(|e| e.into_inner());
        (shown != Some(latest)).then_some(latest)
    }
}

pub fn render(frame: &mut Frame4, view: View, dual: bool) {
    match view {
        View::Status(status) => screen::draw_capture_status(frame, status, dual),
        View::Recording {
            mode,
            minutes,
            markers,
        } => screen::draw_recording(
            frame,
            &RecordingView {
                mode,
                elapsed_text: &format!("{minutes}:00"),
                marker_count: i32::from(markers),
                info_text: "분 기준",
                warn_title: "",
                warn_line: "",
                dual_server_buttons: dual,
            },
        ),
    }
}
