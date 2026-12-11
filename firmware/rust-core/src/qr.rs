//! QR byte-mode encoder compatible with the existing device's versions 1–6.
extern crate alloc;
use alloc::{format, string::String, vec, vec::Vec};

pub struct QrCode {
    pub size: usize,
    pub modules: Vec<u8>,
}

pub fn gf_mul(a: u8, b: u8) -> u8 {
    let mut r = 0u16;
    for i in (0..8).rev() {
        r = (r << 1) ^ ((r >> 7) * 0x11d);
        r ^= u16::from((b >> i) & 1) * u16::from(a);
    }
    r as u8
}
pub fn rs_remainder(data: &[u8], n: usize) -> Vec<u8> {
    if n == 0 {
        return Vec::new();
    }
    let mut generator = vec![0; n];
    generator[n - 1] = 1;
    let mut root = 1;
    for _ in 0..n {
        for j in 0..n {
            generator[j] = gf_mul(generator[j], root);
            if j + 1 < n {
                generator[j] ^= generator[j + 1];
            }
        }
        root = gf_mul(root, 2);
    }
    let mut rem = vec![0; n];
    for &b in data {
        let factor = b ^ rem[0];
        rem.rotate_left(1);
        rem[n - 1] = 0;
        for i in 0..n {
            rem[i] ^= gf_mul(generator[i], factor);
        }
    }
    rem
}
pub fn format_bits(ecc: i32, mask: i32) -> i32 {
    let data = (ecc << 3) | mask;
    let mut rem = data;
    for _ in 0..10 {
        rem = (rem << 1) ^ ((rem >> 9) * 0x537);
    }
    ((data << 10) | rem) ^ 0x5412
}
#[derive(Clone, Copy)]
struct Spec {
    data: usize,
    ec: usize,
    blocks: usize,
}
const SPEC: [[Spec; 2]; 6] = [
    [
        Spec {
            data: 16,
            ec: 10,
            blocks: 1,
        },
        Spec {
            data: 19,
            ec: 7,
            blocks: 1,
        },
    ],
    [
        Spec {
            data: 28,
            ec: 16,
            blocks: 1,
        },
        Spec {
            data: 34,
            ec: 10,
            blocks: 1,
        },
    ],
    [
        Spec {
            data: 44,
            ec: 26,
            blocks: 1,
        },
        Spec {
            data: 55,
            ec: 15,
            blocks: 1,
        },
    ],
    [
        Spec {
            data: 64,
            ec: 18,
            blocks: 2,
        },
        Spec {
            data: 80,
            ec: 20,
            blocks: 1,
        },
    ],
    [
        Spec {
            data: 86,
            ec: 24,
            blocks: 2,
        },
        Spec {
            data: 108,
            ec: 26,
            blocks: 1,
        },
    ],
    [
        Spec {
            data: 108,
            ec: 16,
            blocks: 4,
        },
        Spec {
            data: 136,
            ec: 18,
            blocks: 2,
        },
    ],
];
struct Grid {
    n: usize,
    modules: Vec<u8>,
    function: Vec<u8>,
}
impl Grid {
    fn new(n: usize) -> Self {
        Self {
            n,
            modules: vec![0; n * n],
            function: vec![0; n * n],
        }
    }
    fn set(&mut self, x: usize, y: usize, dark: bool) {
        let i = y * self.n + x;
        self.modules[i] = u8::from(dark);
        self.function[i] = 1;
    }
    fn dark(&self, x: usize, y: usize) -> bool {
        self.modules[y * self.n + x] != 0
    }
}
fn finder(g: &mut Grid, cx: i32, cy: i32) {
    for dy in -4i32..=4 {
        for dx in -4i32..=4 {
            let x = cx + dx;
            let y = cy + dy;
            if x < 0 || y < 0 || x >= g.n as i32 || y >= g.n as i32 {
                continue;
            }
            let d = dx.abs().max(dy.abs());
            g.set(x as usize, y as usize, d != 2 && d != 4);
        }
    }
}
fn draw_format(g: &mut Grid, ecc: i32, mask: i32) {
    let bits = format_bits(ecc, mask);
    let b = |i| ((bits >> i) & 1) != 0;
    for i in 0..=5 {
        g.set(8, i, b(i));
    }
    g.set(8, 7, b(6));
    g.set(8, 8, b(7));
    g.set(7, 8, b(8));
    for i in 9..15 {
        g.set(14 - i, 8, b(i));
    }
    for i in 0..8 {
        g.set(g.n - 1 - i, 8, b(i));
    }
    for i in 8..15 {
        g.set(8, g.n - 15 + i, b(i));
    }
    g.set(8, g.n - 8, true);
}
fn draw_function(g: &mut Grid, version: usize) {
    for i in 0..g.n {
        g.set(6, i, i % 2 == 0);
        g.set(i, 6, i % 2 == 0);
    }
    finder(g, 3, 3);
    finder(g, g.n as i32 - 4, 3);
    finder(g, 3, g.n as i32 - 4);
    if version >= 2 {
        let c = g.n as i32 - 7;
        for dy in -2i32..=2 {
            for dx in -2i32..=2 {
                g.set(
                    (c + dx) as usize,
                    (c + dy) as usize,
                    dx.abs().max(dy.abs()) != 1,
                );
            }
        }
    }
    draw_format(g, 0, 0);
}
fn place_data(g: &mut Grid, cw: &[u8], remainder: usize) {
    let mut i = 0;
    let total = cw.len() * 8 + remainder;
    let mut right = g.n as i32 - 1;
    while right >= 1 {
        if right == 6 {
            right = 5;
        }
        for vert in 0..g.n {
            for j in 0..2 {
                let x = (right - j) as usize;
                let up = ((right + 1) & 2) == 0;
                let y = if up { g.n - 1 - vert } else { vert };
                let index = y * g.n + x;
                if g.function[index] != 0 || i >= total {
                    continue;
                }
                g.modules[index] = if i < cw.len() * 8 {
                    (cw[i >> 3] >> (7 - (i & 7))) & 1
                } else {
                    0
                };
                i += 1;
            }
        }
        right -= 2;
    }
}
fn mask_bit(mask: i32, x: i32, y: i32) -> bool {
    match mask {
        0 => (x + y) % 2 == 0,
        1 => y % 2 == 0,
        2 => x % 3 == 0,
        3 => (x + y) % 3 == 0,
        4 => (x / 3 + y / 2) % 2 == 0,
        5 => x * y % 2 + x * y % 3 == 0,
        6 => (x * y % 2 + x * y % 3) % 2 == 0,
        _ => ((x + y) % 2 + x * y % 3) % 2 == 0,
    }
}
fn apply_mask(g: &mut Grid, mask: i32) {
    for y in 0..g.n {
        for x in 0..g.n {
            let i = y * g.n + x;
            if g.function[i] == 0 && mask_bit(mask, x as i32, y as i32) {
                g.modules[i] ^= 1;
            }
        }
    }
}
fn run_penalty(line: &[u8]) -> i32 {
    let mut p = 0;
    let mut run = 1;
    for i in 1..=line.len() {
        if i < line.len() && line[i] == line[i - 1] {
            run += 1;
        } else {
            if run >= 5 {
                p += 3 + (run - 5);
            }
            run = 1;
        }
    }
    for i in 0..=line.len() - 7 {
        if line[i..i + 7] != [1, 0, 1, 1, 1, 0, 1] {
            continue;
        }
        let left = i >= 4 && line[i - 4..i].iter().all(|&v| v == 0);
        let right = i + 11 <= line.len() && line[i + 7..i + 11].iter().all(|&v| v == 0);
        if left || right {
            p += 40;
        }
    }
    p
}
fn penalty(g: &Grid) -> i32 {
    let mut p = 0;
    let mut dark = 0;
    let mut line = vec![0; g.n];
    for y in 0..g.n {
        for (x, item) in line.iter_mut().enumerate() {
            *item = u8::from(g.dark(x, y));
            dark += *item as i32;
        }
        p += run_penalty(&line);
    }
    for x in 0..g.n {
        for (y, item) in line.iter_mut().enumerate() {
            *item = u8::from(g.dark(x, y));
        }
        p += run_penalty(&line);
    }
    for y in 0..g.n - 1 {
        for x in 0..g.n - 1 {
            let c = g.dark(x, y);
            if c == g.dark(x + 1, y) && c == g.dark(x, y + 1) && c == g.dark(x + 1, y + 1) {
                p += 3;
            }
        }
    }
    let total = (g.n * g.n) as i32;
    let mut diff = (dark * 20 - total * 10).abs();
    let mut k = 0;
    while diff > total {
        diff -= total;
        k += 1;
    }
    p + k * 10
}
fn put(bits: &mut Vec<u8>, value: usize, n: usize) {
    for i in (0..n).rev() {
        bits.push(((value >> i) & 1) as u8);
    }
}

pub fn encode(text: &str) -> Option<QrCode> {
    let len = text.len();
    if len > 255 {
        return None;
    }
    let mut choice = None;
    'outer: for ecc in 0..2 {
        for version in 1..=6 {
            if (SPEC[version - 1][ecc].data * 8 - 12) / 8 >= len {
                choice = Some((version, ecc));
                break 'outer;
            }
        }
    }
    let (version, ecc) = choice?;
    let spec = SPEC[version - 1][ecc];
    let mut bits = Vec::new();
    put(&mut bits, 4, 4);
    put(&mut bits, len, 8);
    for b in text.bytes() {
        put(&mut bits, b as usize, 8);
    }
    let cap = spec.data * 8;
    for _ in 0..4 {
        if bits.len() < cap {
            bits.push(0);
        }
    }
    while bits.len() % 8 != 0 {
        bits.push(0);
    }
    let mut data = vec![0; bits.len() / 8];
    for (i, b) in bits.iter().enumerate() {
        data[i / 8] |= *b << (7 - i % 8);
    }
    let mut pad = 0xec;
    while data.len() < spec.data {
        data.push(pad);
        pad ^= 0xec ^ 0x11;
    }
    let per = spec.data / spec.blocks;
    let mut blocks = Vec::new();
    let mut ec = Vec::new();
    for b in 0..spec.blocks {
        let block = &data[b * per..(b + 1) * per];
        blocks.push(block);
        ec.push(rs_remainder(block, spec.ec));
    }
    let mut codewords = Vec::new();
    for i in 0..per {
        for block in &blocks {
            codewords.push(block[i]);
        }
    }
    for i in 0..spec.ec {
        for block in &ec {
            codewords.push(block[i]);
        }
    }
    let mut g = Grid::new(17 + 4 * version);
    draw_function(&mut g, version);
    place_data(&mut g, &codewords, if version >= 2 { 7 } else { 0 });
    let mut best = 0;
    let mut best_penalty = i32::MAX;
    for mask in 0..8 {
        apply_mask(&mut g, mask);
        draw_format(&mut g, ecc as i32, mask);
        let score = penalty(&g);
        if score < best_penalty {
            best_penalty = score;
            best = mask;
        }
        apply_mask(&mut g, mask);
    }
    apply_mask(&mut g, best);
    draw_format(&mut g, ecc as i32, best);
    Some(QrCode {
        size: g.n,
        modules: g.modules,
    })
}

pub fn wifi_payload(ssid: &str, password: &str) -> String {
    fn escape(s: &str) -> String {
        let mut out = String::new();
        for c in s.chars() {
            if matches!(c, '\\' | ';' | ',' | '"' | ':') {
                out.push('\\');
            }
            out.push(c);
        }
        out
    }
    format!("WIFI:T:WPA;S:{};P:{};;", escape(ssid), escape(password))
}
