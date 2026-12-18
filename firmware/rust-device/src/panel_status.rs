//! Keep the last requested screen. The display thread owns its framebuffer
//! and GPIOs, so slow e-paper refreshes never block audio capture.
use eardrop_firmware_core::{
    screen::{self, CaptureStatus, Frame4, IdleInfo, RecordingView, WifiState},
    ui_state::Mode,
};
use std::sync::{Mutex, atomic::{AtomicBool, Ordering}};

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub struct Standby {
    pub date: Option<(u8, u8, &'static str)>,
    pub time: Option<(u8, u8)>,
    pub last_sent: Option<(u8, u8)>,
    pub battery_pct: Option<i32>,
    pub free_bytes: Option<u64>,
    pub pending_count: Option<u32>,
    pub saved: bool,
    pub wifi: WifiState,
}

impl Standby {
    pub fn needs_refresh(self, previous: Self) -> bool {
        let battery_changed = match (self.battery_pct, previous.battery_pct) {
            (Some(now), Some(before)) => (now - before).abs() >= 5,
            (now, before) => now != before,
        };
        battery_changed || Self { time: previous.time, battery_pct: previous.battery_pct, ..self } != previous
    }

    /// Require consecutive readings in the same direction before publishing a
    /// significant battery change. Keep the last reading on ADC failure.
    pub fn update_battery(&mut self, sample: Option<i32>, prior: &mut Option<i32>) {
        let Some(now) = sample else {
            *prior = None;
            return;
        };
        match self.battery_pct {
            None => self.battery_pct = Some(now),
            Some(base) if prior.is_some_and(|last| {
                (now >= base + 5 && last >= base + 5) || (now <= base - 5 && last <= base - 5)
            }) => self.battery_pct = Some(now),
            _ => {}
        }
        *prior = Some(now);
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListEntry {
    pub path: String,
    pub date: String,
    pub duration: String,
    pub mode: char,
    pub state: i32,
    pub playing: bool,
}

#[derive(Clone, PartialEq, Eq)]
pub enum View {
    Standby(Standby),
    Sleeping,
    PowerOff,
    Upload { meeting: bool, done: u64, total: u64, pending: u32, rate: u32, eta: i32 },
    UsbSetup,
    UsbSetupFailed,
    UsbSetupApproval,
    FormatApproval,
    Formatting,
    PhoneSetup { ssid: String, password: String },
    PhoneSetupFailed,
    List { rows: Vec<ListEntry>, page: usize, pages: usize },
    Status(CaptureStatus),
    Recording {
        mode: Mode,
        minutes: u16,
        markers: u16,
    },
}
pub struct Screens(Mutex<View>, AtomicBool);

impl Screens {
    pub fn new() -> Self {
        Self(Mutex::new(View::Standby(Standby::default())), AtomicBool::new(false))
    }
    pub fn set(&self, view: View) {
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) = view;
    }
    pub fn acknowledge(&self, view: &View) {
        if matches!(view, View::Sleeping | View::PowerOff) { self.1.store(true, Ordering::Release); }
    }
    pub fn sleep_drawn(&self) -> bool { self.1.load(Ordering::Acquire) }
    pub fn changed(&self, shown: Option<&View>) -> Option<View> {
        let latest = self.0.lock().unwrap_or_else(|e| e.into_inner());
        (shown != Some(&*latest)).then(|| latest.clone())
    }
}

pub fn render(frame: &mut Frame4, view: &View, dual: bool, sample_rate: u32) {
    match view {
        View::Sleeping => screen::draw_resting(frame, false),
        View::PowerOff => screen::draw_resting(frame, true),
        View::Upload { meeting, done, total, pending, rate, eta } => {
            let pct = if *total == 0 { -1 } else { (*done * 100 / *total).min(100) as i32 };
            let size = format!("{:.1}MB / {:.1}MB", *done as f64 / 1_048_576.0, *total as f64 / 1_048_576.0);
            let speed = if *rate == 0 { String::new() } else { format!("{}KB/s", rate / 1024) };
            let left = if *eta < 0 { String::new() } else { format!("약 {}분 남음", (*eta as u32).div_ceil(60)) };
            let files = if *pending == 0 { String::new() } else { format!("{}건", pending) };
            screen::draw_uploading(frame, "전송 중", &screen::UploadView {
                pct, size_text: &size, rate_text: &speed, eta_text: &left, file_text: &files,
                line_text: if *meeting { "회의" } else { "음성 메모" }, time_text: "현재 전송",
            });
        }
        View::Standby(info) => {
            let (date, week) = info.date.map_or_else(
                || ("--/--".into(), "(-)"),
                |(month, day, week)| (format!("{month:02}/{day:02}"), week),
            );
            let time = info.time.map_or_else(|| "--:--".into(), |(h, m)| format!("{h:02}:{m:02}"));
            let last = if info.saved {
                "녹음 완료".into()
            } else {
                info.last_sent.map_or_else(String::new, |(h, m)| format!("전송 {h:02}:{m:02}"))
            };
            let capacity = info.free_bytes.map_or_else(|| "SD 확인".into(), |free| {
                const MIB: u64 = 1024 * 1024;
                const GIB: u64 = 1024 * MIB;
                let size = if free >= GIB {
                    let tenths = free.saturating_mul(10) / GIB;
                    if tenths >= 1000 {
                        format!("{}GB", tenths / 10)
                    } else {
                        format!("{}.{}GB", tenths / 10, tenths % 10)
                    }
                } else {
                    format!("{}MB", free / MIB)
                };
                let minutes = free / (u64::from(sample_rate) * 120);
                if minutes >= 60 {
                    format!("SD {size} · 약 {}시간", minutes / 60)
                } else {
                    format!("SD {size} · 약 {minutes}분")
                }
            });
            screen::draw_idle_with_actions(frame, &IdleInfo {
                pending_count: info.pending_count.map_or(-1, |n| n.min(i32::MAX as u32) as i32),
                battery_pct: info.battery_pct.unwrap_or(-1),
                date_text: &date,
                week_text: week,
                time_text: &time,
                last_text: &last,
                sd_text: &capacity,
                sd_warn: info.free_bytes.is_none_or(|n| n < 300 * 1024 * 1024),
                dual_server_buttons: dual,
                wifi: info.wifi,
            }, true);
        }
        View::List { rows, page, pages } => {
            let display: Vec<_> = rows.iter().map(|row| screen::ListRow {
                mode: row.mode, time: &row.date, duration: &row.duration, state: row.state, playing: row.playing,
            }).collect();
            screen::draw_list(frame, &display, "", *page as i32, *pages as i32, dual);
        }
        View::UsbSetup => screen::draw_error(frame, "설정 모드", "USB 설정", screen::ErrorIcon::Warning),
        View::UsbSetupFailed => screen::draw_error(frame, "USB 설정 실패", "기기 확인", screen::ErrorIcon::Warning),
        View::UsbSetupApproval => screen::draw_error(frame, "PC 설정", "BOOT 확인\nPWR 정지", screen::ErrorIcon::Warning),
        View::FormatApproval => screen::draw_error(frame, "SD FORMAT", "BOOT 3s\nERASE ALL", screen::ErrorIcon::Warning),
        View::Formatting => screen::draw_error(frame, "SD FORMAT", "FORMATTING", screen::ErrorIcon::Warning),
        View::PhoneSetup { ssid, password } => {
            let _ = screen::draw_setup_wifi(frame, ssid, password, "192.168.4.1");
        }
        View::PhoneSetupFailed => screen::draw_error(frame, "설정 실패", "Wi-Fi 확인", screen::ErrorIcon::Warning),
        View::Status(status) => screen::draw_capture_status(frame, *status, dual),
        View::Recording {
            mode,
            minutes,
            markers,
        } => screen::draw_recording(
            frame,
            &RecordingView {
                mode: *mode,
                elapsed_text: &format!("{minutes}:00"),
                marker_count: i32::from(*markers),
                info_text: "분 기준",
                warn_title: "",
                warn_line: "",
                dual_server_buttons: dual,
            },
        ),
    }
}
