//! Software-only 4-color frame rendering; no panel I/O.
extern crate alloc;
use alloc::format;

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
    bytes: [u8; 10000],
    missing: u32,
}
impl Default for Frame4 {
    fn default() -> Self {
        Self::new()
    }
}
impl Frame4 {
    pub fn new() -> Self {
        Self {
            bytes: [0x55; 10000],
            missing: 0,
        }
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
        self.fill_rect(x, y, w, 1, color);
        self.fill_rect(x, y + h - 1, w, 1, color);
        self.fill_rect(x, y, 1, h, color);
        self.fill_rect(x + w - 1, y, 1, h, color);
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
#[derive(Clone, Copy)]
pub enum WifiState {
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
    f.clear(Color::White);
    f.draw_text(
        6,
        10,
        &format!("{} 기준", in_.time_text),
        12,
        Color::Black,
        Align::Left,
    );
    f.draw_text(
        170,
        10,
        &format!("{}%", in_.battery_pct),
        12,
        Color::Black,
        Align::Right,
    );
    battery_icon(f, 174, 5, in_.battery_pct);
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
    for (i, key) in ["BOOT", "PWR"].iter().enumerate() {
        let y = 84 + i as i32 * 28;
        f.draw_rect(10, y, 181, 25, Color::Black);
        if i == 1 && !in_.dual_server_buttons {
            f.draw_rect(18, y + 6, 12, 12, Color::Black);
        } else {
            f.fill_circle(24, y + 12, 6, Color::Red);
        }
        f.draw_text(40, y + 13, labels[i], 16, Color::Black, Align::Left);
        let w = f.text_width(key, 12) + 8;
        let x = 188 - 8 - w;
        f.fill_rect(x, y + 4, w, 17, Color::Black);
        f.draw_text(x + 4, y + 12, key, 12, Color::White, Align::Left);
    }
    if in_.sd_warn {
        f.fill_rect(0, 144, 200, 17, Color::Yellow);
    }
    f.draw_text(100, 152, in_.sd_text, 12, Color::Black, Align::Center);
    let bottom = if in_.pending_count > 0 {
        f.fill_rect(0, 172, 200, 28, Color::Yellow);
        format!("전송 대기 {}건", in_.pending_count)
    } else {
        format!("모두 전송됨")
    };
    f.draw_text(10, 186, &bottom, 14, Color::Black, Align::Left);
    f.draw_text(190, 186, in_.last_text, 12, Color::Black, Align::Right);
}
