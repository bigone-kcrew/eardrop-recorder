#[path = "../../rust-device/src/board_status.rs"]
mod board_status;
use board_status::{Clock, battery_percent};

#[test]
fn rtc_checks_bcd_calendar_and_oscillator_status() {
    let valid = [0x26, 0x59, 0x18, 0x15, 0, 0x12, 0x26];
    let clock = Clock::from_registers(valid).unwrap();
    assert_eq!(clock.weekday(), "(화)");
    assert_eq!(clock.iso_kst(), "2026-12-15T18:59:26+09:00");
    for (index, bad) in [(0, 0xa6), (1, 0x6a), (2, 0x24), (3, 0x32), (5, 0x00)] {
        let mut registers = valid;
        registers[index] = bad;
        assert!(Clock::from_registers(registers).is_none());
    }
    let leap = [0, 0, 0, 0x29, 0, 0x02, 0x24];
    assert_eq!(Clock::from_registers(leap).unwrap().weekday(), "(목)");
    let mut non_leap = leap;
    non_leap[6] = 0x26;
    assert!(Clock::from_registers(non_leap).is_none());
}

#[test]
fn battery_gauge_uses_legacy_thresholds_and_interpolation() {
    for (mv, percent) in [(3100, 0), (3500, 5), (3700, 30), (4000, 80), (4200, 100)] {
        assert_eq!(battery_percent(mv), percent);
    }
}
