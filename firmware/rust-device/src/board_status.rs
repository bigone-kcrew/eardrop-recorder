//! PCF85063 register decoding and the recorder's battery gauge.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Clock {
    pub year: u16,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
}

impl Clock {
    pub fn from_registers([s, m, h, d, _, mo, y]: [u8; 7]) -> Option<Self> {
        fn bcd(value: u8) -> Option<u8> {
            (value & 15 <= 9 && value >> 4 <= 9).then_some((value >> 4) * 10 + (value & 15))
        }
        if s & 0x80 != 0 {
            return None;
        }
        let clock = Self {
            year: 2000 + u16::from(bcd(y)?),
            month: bcd(mo & 0x1f)?,
            day: bcd(d & 0x3f)?,
            hour: bcd(h & 0x3f)?,
            minute: bcd(m & 0x7f)?,
            second: bcd(s & 0x7f)?,
        };
        (clock.day > 0
            && clock.day <= month_days(clock.year, clock.month)?
            && clock.hour < 24
            && clock.minute < 60
            && clock.second < 60)
            .then_some(clock)
    }

    pub fn weekday(self) -> &'static str {
        // 2000-01-01 was Saturday. The RTC stores years 2000 through 2099.
        let years = self.year - 2000;
        let mut days = years * 365 + years.div_ceil(4) + u16::from(self.day) - 1;
        for month in 1..self.month {
            days += u16::from(month_days(self.year, month).unwrap());
        }
        ["(일)", "(월)", "(화)", "(수)", "(목)", "(금)", "(토)"][usize::from((days + 6) % 7)]
    }

    pub fn iso_kst(self) -> String {
        format!(
            "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}+09:00",
            self.year, self.month, self.day, self.hour, self.minute, self.second
        )
    }
}

fn month_days(year: u16, month: u8) -> Option<u8> {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => Some(31),
        4 | 6 | 9 | 11 => Some(30),
        2 => Some(if year % 4 == 0 { 29 } else { 28 }),
        _ => None,
    }
}

pub fn battery_percent(mv: u32) -> i32 {
    let points = [(3300, 0), (3500, 5), (3650, 20), (3750, 40), (3850, 60), (4000, 80), (4150, 100)];
    let mv = mv.max(3300);
    for [(low, a), (high, b)] in points.windows(2).map(|pair| [pair[0], pair[1]]) {
        if mv <= high {
            return (a + (b - a) * (mv - low) / (high - low)) as i32;
        }
    }
    100
}
