//! Software-only 4-color frame rendering; no panel I/O.
extern crate alloc;
use alloc::{boxed::Box, format, vec::Vec};

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
#[repr(u8)]
pub enum Color {
    Black = 0,
    White = 1,
    Yellow = 2,
    Red = 3,
}
#[derive(Copy, Clone)]
enum Align {
    Left,
    Center,
    Right,
}
struct Glyph {
    code: u32,
    w: u8,
    h: u8,
    xoff: i8,
    yoff: u8,
    adv: u8,
    off: u32,
}
struct Font {
    px: u8,
    line_h: u8,
    glyphs: &'static [Glyph],
    bits: &'static [u8],
}
#[path = "font_data.rs"]
mod font_data;

pub struct Frame4 {
    bytes: Box<[u8; 10000]>,
    missing: u32,
}
impl Default for Frame4 {
    fn default() -> Self {
        Self::new()
    }
}
impl Frame4 {
    pub fn new() -> Self {
        Self::try_new().expect("frame buffer allocation failed")
    }
    /// Allocate the panel buffer directly on the heap. The board can keep
    /// recording if RAM for the optional display worker is unavailable.
    pub fn try_new() -> Result<Self, alloc::collections::TryReserveError> {
        let mut bytes = Vec::new();
        bytes.try_reserve_exact(10000)?;
        bytes.resize(10000, 0x55);
        Ok(Self {
            bytes: bytes.into_boxed_slice().try_into().unwrap(),
            missing: 0,
        })
    }
    pub fn data(&self) -> &[u8; 10000] {
        &self.bytes
    }
    pub fn missing_glyphs(&self) -> u32 {
        self.missing
    }
    pub fn clear(&mut self, color: Color) {
        self.bytes.fill((color as u8) * 0x55);
        self.missing = 0;
    }
    pub fn set_pixel(&mut self, x: i32, y: i32, color: Color) {
        if !(0..200).contains(&x) || !(0..200).contains(&y) {
            return;
        }
        let index = y as usize * 50 + x as usize / 4;
        let shift = 6 - (x as usize % 4) * 2;
        self.bytes[index] = (self.bytes[index] & !(3 << shift)) | ((color as u8) << shift);
    }
    pub fn get(&self, x: i32, y: i32) -> Color {
        if !(0..200).contains(&x) || !(0..200).contains(&y) {
            return Color::White;
        }
        let byte = self.bytes[y as usize * 50 + x as usize / 4];
        match (byte >> (6 - (x as usize % 4) * 2)) & 3 {
            0 => Color::Black,
            1 => Color::White,
            2 => Color::Yellow,
            _ => Color::Red,
        }
    }
    fn fill_rect(&mut self, x: i32, y: i32, w: i32, h: i32, color: Color) {
        if w <= 0 || h <= 0 {
            return;
        }
        for yy in y.max(0)..(y + h).min(200) {
            for xx in x.max(0)..(x + w).min(200) {
                self.set_pixel(xx, yy, color);
            }
        }
    }
    fn draw_rect(&mut self, x: i32, y: i32, w: i32, h: i32, color: Color) {
        self.draw_rect_thick(x, y, w, h, color, 1);
    }
    fn draw_rect_thick(&mut self, x: i32, y: i32, w: i32, h: i32, color: Color, thick: i32) {
        self.fill_rect(x, y, w, thick, color);
        self.fill_rect(x, y + h - thick, w, thick, color);
        self.fill_rect(x, y, thick, h, color);
        self.fill_rect(x + w - thick, y, thick, h, color);
    }
    fn draw_line(&mut self, mut x: i32, mut y: i32, x1: i32, y1: i32, color: Color, thick: i32) {
        let dx = (x1 - x).abs();
        let dy = -(y1 - y).abs();
        let sx = if x < x1 { 1 } else { -1 };
        let sy = if y < y1 { 1 } else { -1 };
        let mut err = dx + dy;
        loop {
            self.fill_rect(x - thick / 2, y - thick / 2, thick, thick, color);
            if x == x1 && y == y1 {
                break;
            }
            let e2 = 2 * err;
            if e2 >= dy {
                err += dy;
                x += sx;
            }
            if e2 <= dx {
                err += dx;
                y += sy;
            }
        }
    }
    fn fill_circle(&mut self, cx: i32, cy: i32, r: i32, color: Color) {
        for y in -r..=r {
            for x in -r..=r {
                if x * x + y * y <= r * r {
                    self.set_pixel(cx + x, cy + y, color);
                }
            }
        }
    }
    fn draw_circle(&mut self, cx: i32, cy: i32, r: i32, color: Color, thick: i32) {
        let inner = (r - thick) * (r - thick);
        for y in -r..=r {
            for x in -r..=r {
                let d = x * x + y * y;
                if d <= r * r && (thick > r || d > inner) {
                    self.set_pixel(cx + x, cy + y, color);
                }
            }
        }
    }
    fn fill_triangle(&mut self, a: (i32, i32), b: (i32, i32), c: (i32, i32), color: Color) {
        fn edge(a: (i32, i32), b: (i32, i32), p: (i32, i32)) -> i32 {
            (b.0 - a.0) * (p.1 - a.1) - (b.1 - a.1) * (p.0 - a.0)
        }
        for y in a.1.min(b.1).min(c.1)..=a.1.max(b.1).max(c.1) {
            for x in a.0.min(b.0).min(c.0)..=a.0.max(b.0).max(c.0) {
                let (p, q, r) = (edge(a, b, (x, y)), edge(b, c, (x, y)), edge(c, a, (x, y)));
                if (p >= 0 && q >= 0 && r >= 0) || (p <= 0 && q <= 0 && r <= 0) {
                    self.set_pixel(x, y, color);
                }
            }
        }
    }
    fn font(px: i32) -> &'static Font {
        let mut best = &font_data::FONTS[0];
        for font in &font_data::FONTS {
            if font.px as i32 == px {
                return font;
            }
            if font.px as i32 <= px {
                best = font;
            }
        }
        best
    }
    fn glyph(font: &'static Font, ch: char) -> Option<&'static Glyph> {
        font.glyphs
            .binary_search_by_key(&(ch as u32), |g| g.code)
            .ok()
            .map(|i| &font.glyphs[i])
    }
    fn text_width(&self, text: &str, px: i32) -> i32 {
        let font = Self::font(px);
        text.chars()
            .map(|ch| Self::glyph(font, ch).map_or(px / 2, |g| g.adv as i32))
            .sum()
    }
    fn draw_text(
        &mut self,
        mut x: i32,
        y_mid: i32,
        text: &str,
        px: i32,
        color: Color,
        align: Align,
    ) {
        let f = Self::font(px);
        let width = self.text_width(text, px);
        match align {
            Align::Center => x -= width / 2,
            Align::Right => x -= width,
            Align::Left => {}
        }
        let top = y_mid - f.line_h as i32 / 2;
        for ch in text.chars() {
            let Some(g) = Self::glyph(f, ch) else {
                self.missing += 1;
                x += px / 2;
                continue;
            };
            let row_bytes = (g.w as usize + 7) / 8;
            for yy in 0..g.h as usize {
                for xx in 0..g.w as usize {
                    if f.bits[g.off as usize + yy * row_bytes + xx / 8] & (0x80 >> (xx % 8)) != 0 {
                        self.set_pixel(
                            x + g.xoff as i32 + xx as i32,
                            top + g.yoff as i32 + yy as i32,
                            color,
                        );
                    }
                }
            }
            x += g.adv as i32;
        }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WifiState {
    #[default]
    Unknown,
    Ok,
    Failed,
}
pub struct IdleInfo<'a> {
    pub pending_count: i32,
    pub battery_pct: i32,
    pub date_text: &'a str,
    pub week_text: &'a str,
    pub time_text: &'a str,
    pub last_text: &'a str,
    pub sd_text: &'a str,
    pub sd_warn: bool,
    pub dual_server_buttons: bool,
    pub wifi: WifiState,
}
fn battery_icon(f: &mut Frame4, x: i32, y: i32, pct: i32) {
    f.draw_rect(x, y, 22, 11, Color::Black);
    f.fill_rect(x + 22, y + 3, 3, 5, Color::Black);
    let w = 16 * pct / 100;
    if w > 0 {
        f.fill_rect(x + 3, y + 3, w, 5, Color::Black);
    }
}
fn wifi_icon(f: &mut Frame4, x: i32, y: i32, state: WifiState) {
    let bars = [(x, y + 6, 4, 4), (x + 5, y + 3, 4, 7), (x + 10, y, 4, 10)];
    for (a, b, w, h) in bars {
        if matches!(state, WifiState::Unknown) {
            f.draw_rect(a, b, w, h, Color::Black);
        } else {
            f.fill_rect(a, b, w, h, Color::Black);
        }
    }
    if matches!(state, WifiState::Failed) {
        f.draw_line(x - 1, y + 11, x + 14, y - 1, Color::Red, 2);
    }
}
pub fn draw_idle(f: &mut Frame4, in_: &IdleInfo<'_>) {
    draw_idle_with_actions(f, in_, true);
}

pub fn draw_idle_with_actions(f: &mut Frame4, in_: &IdleInfo<'_>, list_available: bool) {
    f.clear(Color::White);
    f.draw_text(
        6,
        10,
        &format!("{} 기준", in_.time_text),
        12,
        Color::Black,
        Align::Left,
    );
    let battery = if in_.battery_pct < 0 {
        format!("--%")
    } else {
        format!("{}%", in_.battery_pct)
    };
    f.draw_text(170, 10, &battery, 12, Color::Black, Align::Right);
    battery_icon(f, 174, 5, in_.battery_pct.max(0));
    wifi_icon(f, 118, 3, in_.wifi);
    let dw = f.text_width(in_.date_text, 48);
    let ww = f.text_width(in_.week_text, 24);
    let x0 = (200 - (dw + 6 + ww)) / 2;
    f.draw_text(x0, 50, in_.date_text, 48, Color::Black, Align::Left);
    f.draw_text(
        x0 + dw + 6,
        60,
        in_.week_text,
        24,
        Color::Black,
        Align::Left,
    );
    let labels = if in_.dual_server_buttons {
        ["음성 메모", "회의 녹음"]
    } else {
        ["녹음 시작", "녹음 목록"]
    };
    const BADGE_WIDTH: i32 = 48;
    const BADGE_X: i32 = 180 - BADGE_WIDTH;
    for (i, key) in ["BOOT", "PWR"].iter().enumerate() {
        if i == 1 && !in_.dual_server_buttons && !list_available {
            break;
        }
        let y = 84 + i as i32 * 28;
        f.draw_rect(10, y, 181, 25, Color::Black);
        if i == 1 && !in_.dual_server_buttons {
            f.draw_rect(18, y + 6, 12, 12, Color::Black);
        } else {
            f.fill_circle(24, y + 12, 6, Color::Red);
        }
        f.draw_text(40, y + 13, labels[i], 16, Color::Black, Align::Left);
        f.fill_rect(BADGE_X, y + 4, BADGE_WIDTH, 17, Color::Black);
        f.draw_text(BADGE_X + BADGE_WIDTH / 2, y + 12, key, 12, Color::White, Align::Center);
    }
    if in_.sd_warn {
        f.fill_rect(0, 144, 200, 17, Color::Yellow);
    }
    f.draw_text(100, 152, in_.sd_text, 12, Color::Black, Align::Center);
    let bottom = if in_.pending_count > 0 {
        f.fill_rect(0, 172, 200, 28, Color::Yellow);
        format!("전송 대기 {}건", in_.pending_count)
    } else if in_.pending_count == 0 {
        format!("모두 전송됨")
    } else {
        format!("전송 대기 --")
    };
    f.draw_text(10, 186, &bottom, 14, Color::Black, Align::Left);
    f.draw_text(190, 186, in_.last_text, 12, Color::Black, Align::Right);
}

const CAPTURE_HEADER_HEIGHT: i32 = 63;

pub struct RecordingView<'a> {
    pub mode: crate::ui_state::Mode,
    pub elapsed_text: &'a str,
    pub info_text: &'a str,
    pub marker_count: i32,
    pub warn_title: &'a str,
    pub warn_line: &'a str,
    pub dual_server_buttons: bool,
}

/// Render the recording screen using the same layout as the existing firmware.
pub fn draw_recording(f: &mut Frame4, view: &RecordingView<'_>) {
    f.clear(Color::White);
    f.fill_rect(0, 0, 200, CAPTURE_HEADER_HEIGHT, Color::Red);
    f.fill_circle(23, 31, 11, Color::White);
    f.draw_text(44, 31, "녹음 중", 24, Color::White, Align::Left);
    if view.dual_server_buttons {
        let mode = if view.mode == crate::ui_state::Mode::Personal {
            "개인"
        } else {
            "회의"
        };
        f.draw_text(188, 31, mode, 20, Color::White, Align::Right);
    }
    f.draw_text(10, 78, "경과", 12, Color::Black, Align::Left);
    f.draw_text(10, 102, view.elapsed_text, 48, Color::Black, Align::Left);
    f.draw_text(190, 90, "마커", 12, Color::Black, Align::Right);
    f.draw_text(
        190,
        112,
        &format!("{}", view.marker_count),
        24,
        Color::Black,
        Align::Right,
    );
    if !view.info_text.is_empty() {
        f.draw_text(10, 134, view.info_text, 12, Color::Black, Align::Left);
    }
    if !view.warn_title.is_empty() {
        f.fill_rect(0, 148, 200, 52, Color::Yellow);
        f.draw_text(100, 162, view.warn_title, 20, Color::Black, Align::Center);
        if !view.warn_line.is_empty() {
            let px = [16, 14, 12]
                .into_iter()
                .find(|&p| f.text_width(view.warn_line, p) <= 196)
                .unwrap_or(12);
            f.draw_text(100, 185, view.warn_line, px, Color::Black, Align::Center);
        }
        return;
    }
    f.draw_line(10, 146, 190, 146, Color::Black, 1);
    const BADGE_WIDTH: i32 = 48;
    const BADGE_CENTER: i32 = 10 + BADGE_WIDTH / 2;
    const LABEL_X: i32 = 10 + BADGE_WIDTH + 8;

    f.fill_rect(10, 152, BADGE_WIDTH, 17, Color::Black);
    f.draw_text(BADGE_CENTER, 160, "BOOT", 14, Color::White, Align::Center);
    f.draw_text(LABEL_X, 160, "눌러서 정지", 14, Color::Black, Align::Left);

    f.draw_rect(10, 176, BADGE_WIDTH, 17, Color::Black);
    f.draw_text(BADGE_CENTER, 184, "PWR", 14, Color::Black, Align::Center);
    f.draw_text(LABEL_X, 184, "눌러서 중요 표시", 14, Color::Black, Align::Left);
}

pub fn draw_resting(f: &mut Frame4, powered_off: bool) {
    f.clear(Color::White);
    f.fill_rect(0, 0, 200, 56, Color::Black);
    let title = if powered_off { "전원 꺼짐" } else { "절전 중" };
    f.draw_text(100, 28, title, 24, Color::White, Align::Center);
    let hint = if powered_off { "PWR 전원 켜기" } else { "버튼을 눌러 깨우기" };
    f.draw_text(100, 116, hint, 16, Color::Black, Align::Center);
}

pub struct UploadView<'a> {
    pub pct: i32,
    pub size_text: &'a str,
    pub rate_text: &'a str,
    pub eta_text: &'a str,
    pub file_text: &'a str,
    pub line_text: &'a str,
    pub time_text: &'a str,
}

/// Render the transfer screen; negative percent means preparing.
pub fn draw_uploading(f: &mut Frame4, title: &str, view: &UploadView<'_>) {
    f.clear(Color::White);
    f.fill_rect(0, 0, 200, 56, Color::Yellow);
    f.draw_text(12, 28, title, 24, Color::Black, Align::Left);
    f.draw_text(188, 28, view.file_text, 20, Color::Black, Align::Right);
    f.draw_text(10, 74, view.line_text, 16, Color::Black, Align::Left);
    if view.pct >= 0 {
        let pct = view.pct.min(100);
        f.draw_rect_thick(10, 98, 180, 17, Color::Black, 2);
        f.fill_rect(13, 101, 174 * pct / 100, 11, Color::Black);
        f.draw_text(190, 132, &format!("{pct}%"), 20, Color::Black, Align::Right);
        f.draw_text(10, 132, view.size_text, 12, Color::Black, Align::Left);
        f.draw_text(10, 154, view.eta_text, 14, Color::Black, Align::Left);
        f.draw_text(190, 154, view.rate_text, 12, Color::Black, Align::Right);
    } else {
        f.draw_text(100, 120, "준비 중", 20, Color::Black, Align::Center);
        f.draw_text(
            100,
            150,
            "끊겨도 이어서 올려요",
            12,
            Color::Black,
            Align::Center,
        );
    }
    f.fill_rect(0, 176, 200, 24, Color::Black);
    if view.time_text.is_empty() {
        f.draw_text(
            100,
            188,
            "끝나면 자동으로 꺼져요",
            12,
            Color::White,
            Align::Center,
        );
    } else {
        f.draw_text(
            100,
            188,
            &format!("{} 기준", view.time_text),
            12,
            Color::White,
            Align::Center,
        );
    }
}

pub struct ListRow<'a> {
    pub mode: char,
    pub time: &'a str,
    pub duration: &'a str,
    pub state: i32,
    pub playing: bool,
}

/// Draw at most six rows; callers pass the current page's rows.
pub fn draw_list(
    f: &mut Frame4,
    rows: &[ListRow<'_>],
    time: &str,
    page: i32,
    pages: i32,
    dual: bool,
) {
    f.clear(Color::White);
    f.fill_rect(0, 0, 200, 22, Color::Black);
    f.draw_text(8, 12, "녹음 목록", 14, Color::White, Align::Left);
    let page = format!("{}/{}쪽", page + 1, pages);
    let head = if time.is_empty() {
        page
    } else {
        format!("{} 기준 · {}", time, page)
    };
    f.draw_text(192, 12, &head, 12, Color::White, Align::Right);
    if rows.is_empty() {
        f.draw_text(
            100,
            100,
            "아직 녹음이 없어요",
            16,
            Color::Black,
            Align::Center,
        );
    }
    for (i, row) in rows.iter().take(6).enumerate() {
        let y = 24 + i as i32 * 26;
        f.draw_rect(4, y, 192, 24, Color::Black);
        f.fill_rect(6, y + 3, 18, 18, Color::Black);
        f.draw_text(
            15,
            y + 12,
            &format!("{}", i + 1),
            14,
            Color::White,
            Align::Center,
        );
        if row.mode == 'm' {
            f.fill_rect(28, y + 6, 12, 12, Color::Black);
        } else {
            f.fill_circle(34, y + 12, 6, Color::Red);
        }
        let available = 148 - f.text_width(row.duration, 12) - 46 - 3;
        let px = if f.text_width(row.time, 14) <= available {
            14
        } else {
            12
        };
        f.draw_text(46, y + 12, row.time, px, Color::Black, Align::Left);
        f.draw_text(148, y + 12, row.duration, 12, Color::Black, Align::Right);
        let status = if row.playing {
            "재생 중"
        } else {
            match row.state {
                1 => "대기",
                2 => "전송 중",
                3 => "충돌",
                _ => "완료",
            }
        };
        if row.playing {
            f.fill_rect(152, y + 3, 40, 18, Color::Black);
        } else if row.state == 1 || row.state == 2 {
            f.fill_rect(152, y + 3, 40, 18, Color::Yellow);
        } else if row.state == 3 {
            f.fill_rect(152, y + 3, 40, 18, Color::Red);
        }
        let color = if row.playing || row.state == 3 {
            Color::White
        } else {
            Color::Black
        };
        f.draw_text(172, y + 12, status, 12, color, Align::Center);
    }
    f.draw_line(0, 182, 199, 182, Color::Black, 1);
    let hint = if dual {
        "BOOT n번 재생 · PWR 다음·2번 이전"
    } else {
        "PWR n번 재생 · BOOT 다음·2번 이전"
    };
    f.draw_text(100, 191, hint, 12, Color::Black, Align::Center);
}

/// A pre-encoded QR bitmap. Generating the Wi-Fi QR payload is not yet ported.
pub struct QrMatrix<'a> {
    pub size: usize,
    pub modules: &'a [u8],
}
#[derive(Debug, PartialEq, Eq)]
pub enum SetupError {
    InvalidQr,
}

/// Render the setup screen from an externally supplied QR matrix.
/// `None` reproduces the existing encoder-failure screen with no QR.
pub fn draw_setup(
    f: &mut Frame4,
    ssid: &str,
    password: &str,
    url: &str,
    qr: Option<QrMatrix<'_>>,
) -> Result<(), SetupError> {
    if let Some(ref q) = qr {
        if !(21..=41).contains(&q.size)
            || (q.size - 21) % 4 != 0
            || q.modules.len() != q.size * q.size
        {
            return Err(SetupError::InvalidQr);
        }
    }
    f.clear(Color::White);
    f.fill_rect(0, 0, 200, 32, Color::Yellow);
    f.draw_text(100, 16, "설정 모드", 20, Color::Black, Align::Center);
    if let Some(q) = qr {
        for y in 0..q.size {
            for x in 0..q.size {
                if q.modules[y * q.size + x] != 0 {
                    f.fill_rect(12 + x as i32 * 3, 36 + y as i32 * 3, 3, 3, Color::Black);
                }
            }
        }
    }
    f.draw_text(112, 48, "폰 카메라로", 12, Color::Black, Align::Left);
    f.draw_text(112, 64, "QR을 스캔", 12, Color::Black, Align::Left);
    f.draw_text(112, 80, "하세요", 12, Color::Black, Align::Left);
    f.draw_text(112, 100, "접속 뒤", 12, Color::Black, Align::Left);
    f.draw_text(112, 114, "주소창에", 12, Color::Black, Align::Left);
    f.draw_text(112, 128, url, 12, Color::Black, Align::Left);
    f.draw_line(10, 138, 190, 138, Color::Black, 1);
    f.draw_text(10, 150, "이름", 12, Color::Black, Align::Left);
    f.draw_text(44, 150, ssid, 14, Color::Black, Align::Left);
    f.draw_text(10, 168, "암호", 12, Color::Black, Align::Left);
    f.draw_text(44, 168, password, 14, Color::Black, Align::Left);
    f.fill_rect(0, 184, 200, 16, Color::Black);
    f.draw_text(
        100,
        192,
        "버튼을 누르거나 5분이 지나면 종료",
        12,
        Color::White,
        Align::Center,
    );
    Ok(())
}

/// Build the Wi-Fi QR and draw the setup screen entirely in software.
pub fn draw_setup_wifi(
    f: &mut Frame4,
    ssid: &str,
    password: &str,
    url: &str,
) -> Result<(), SetupError> {
    let payload = crate::qr::wifi_payload(ssid, password);
    let qr = crate::qr::encode(&payload);
    let bitmap = qr.as_ref().map(|q| QrMatrix {
        size: q.size,
        modules: &q.modules,
    });
    draw_setup(f, ssid, password, url, bitmap)
}

fn warning_triangle(f: &mut Frame4, cx: i32, top: i32, base: i32, half: i32, outline: bool) {
    f.fill_triangle(
        (cx, top),
        (cx + half, base),
        (cx - half, base),
        Color::Yellow,
    );
    if outline {
        f.draw_line(cx, top, cx + half, base, Color::Black, 2);
        f.draw_line(cx + half, base, cx - half, base, Color::Black, 2);
        f.draw_line(cx - half, base, cx, top, Color::Black, 2);
    }
    let h = base - top;
    let bar_w = if h >= 70 { 8 } else { 6 };
    f.fill_rect(
        cx - bar_w / 2,
        top + h * 40 / 100,
        bar_w,
        h * 34 / 100,
        Color::Black,
    );
    f.fill_circle(
        cx,
        top + h * 80 / 100,
        if h >= 70 { 4 } else { 3 },
        Color::Black,
    );
}

pub fn draw_uploaded(f: &mut Frame4, count: i32) {
    f.clear(Color::White);
    f.draw_circle(100, 66, 40, Color::Black, 4);
    f.draw_line(78, 66, 93, 81, Color::Black, 7);
    f.draw_line(93, 81, 122, 51, Color::Black, 7);
    f.draw_text(100, 130, "전송 완료", 24, Color::Black, Align::Center);
    f.draw_text(
        100,
        158,
        &format!("{count}건 전송됨"),
        14,
        Color::Black,
        Align::Center,
    );
    f.draw_text(100, 180, "서버가 받았어요", 12, Color::Black, Align::Center);
}

pub fn draw_pending(f: &mut Frame4, count: i32, dual: bool) {
    f.clear(Color::White);
    warning_triangle(f, 100, 28, 106, 50, true);
    f.draw_text(
        100,
        130,
        &format!("전송 대기 {count}건"),
        20,
        Color::Black,
        Align::Center,
    );
    f.draw_text(
        100,
        154,
        "Wi-Fi를 찾지 못했어요",
        14,
        Color::Black,
        Align::Center,
    );
    f.fill_rect(0, 172, 200, 28, Color::Black);
    f.draw_text(
        100,
        186,
        if dual {
            "핫스팟을 켜고 목록에서 PWR 길게"
        } else {
            "핫스팟을 켜고 목록에서 BOOT 길게"
        },
        12,
        Color::White,
        Align::Center,
    );
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorIcon {
    Sd,
    Battery,
    Warning,
}
fn fit_text_px(f: &Frame4, text: &str, max_px: i32) -> i32 {
    [16, 14, 12]
        .into_iter()
        .find(|&px| px <= max_px && f.text_width(text, px) <= 196)
        .unwrap_or(12)
}
pub fn draw_error(f: &mut Frame4, title: &str, line: &str, icon: ErrorIcon) {
    f.clear(Color::White);
    f.fill_rect(0, 0, 200, 70, Color::Red);
    f.draw_text(
        100,
        35,
        title,
        if fit_text_px(f, title, 24) == 16 {
            20
        } else {
            24
        },
        Color::White,
        Align::Center,
    );
    match icon {
        ErrorIcon::Sd => {
            f.draw_rect_thick(76, 88, 48, 56, Color::Black, 3);
            f.fill_triangle((76, 88), (92, 88), (76, 104), Color::White);
            f.draw_line(76, 104, 92, 88, Color::Black, 3);
            f.draw_text(100, 120, "SD", 20, Color::Black, Align::Center);
        }
        ErrorIcon::Battery => {
            f.draw_rect_thick(60, 88, 76, 46, Color::Black, 4);
            f.fill_rect(138, 102, 8, 18, Color::Black);
            f.fill_rect(66, 94, 14, 34, Color::Red);
        }
        ErrorIcon::Warning => warning_triangle(f, 100, 84, 142, 38, false),
    }
    if let Some((a, b)) = line.split_once('\n') {
        f.draw_text(
            100,
            166,
            a,
            fit_text_px(f, a, 16),
            Color::Black,
            Align::Center,
        );
        f.draw_text(
            100,
            186,
            b,
            fit_text_px(f, b, 14),
            Color::Black,
            Align::Center,
        );
    } else {
        f.draw_text(
            100,
            176,
            line,
            fit_text_px(f, line, 16),
            Color::Black,
            Align::Center,
        );
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaptureStatus {
    Ready,
    Saved,
    LowBattery,
    Failed,
}

/// The experimental runtime supports recording and markers, but not yet
/// browsing or clock synchronization. Show only currently usable actions.
pub fn draw_capture_status(f: &mut Frame4, status: CaptureStatus, dual: bool) {
    if status == CaptureStatus::LowBattery {
        draw_error(f, "배터리 부족", "충전 후 녹음", ErrorIcon::Battery);
        return;
    }
    if status == CaptureStatus::Failed {
        draw_error(f, "녹음 실패", "SD 확인", ErrorIcon::Warning);
        return;
    }
    f.clear(Color::White);
    f.fill_rect(0, 0, 200, CAPTURE_HEADER_HEIGHT, Color::Black);
    let heading = if status == CaptureStatus::Saved {
        "녹음 완료"
    } else {
        "녹음 대기"
    };
    f.draw_text(100, CAPTURE_HEADER_HEIGHT / 2, heading, 24, Color::White, Align::Center);
    f.draw_text(12, 84, "BOOT", 16, Color::Black, Align::Left);
    f.draw_text(
        184,
        84,
        if dual {
            "음성 메모"
        } else {
            "녹음 시작"
        },
        16,
        Color::Black,
        Align::Right,
    );
    if dual {
        f.draw_line(12, 108, 188, 108, Color::Black, 1);
        f.draw_text(12, 136, "PWR", 16, Color::Black, Align::Left);
        f.draw_text(184, 136, "회의 녹음", 16, Color::Black, Align::Right);
    }
}
