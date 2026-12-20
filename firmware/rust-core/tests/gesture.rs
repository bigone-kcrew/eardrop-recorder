use eardrop_firmware_core::{Button, ButtonPair, ComboHold, Gesture, GestureDetector};

fn press(detector: &mut GestureDetector, start: u32, held: u32) -> Gesture {
    assert_eq!(detector.update(start, true), Gesture::None);
    detector.update(start.wrapping_add(held), false)
}

#[test]
fn press_thresholds_and_wraparound() {
    let mut d = GestureDetector::default();
    for (n, expected) in [(0, Gesture::None), (29, Gesture::None), (30, Gesture::Short),
        (999, Gesture::Short), (1000, Gesture::None), (1499, Gesture::None), (1500, Gesture::Long)] {
        assert_eq!(press(&mut d, 100, n), expected);
    }
    assert_eq!(press(&mut d, u32::MAX - 10, 30), Gesture::Short);
}

#[test]
fn button_pair_discards_overlapping_presses_and_recovers() {
    let mut p = ButtonPair::default();
    assert_eq!(p.update(0, true, false), None);
    assert_eq!(p.update(50, true, true), None);
    assert_eq!(p.update(200, false, true), None);
    assert_eq!(p.update(250, false, false), None);
    assert_eq!(p.update(1000, false, true), None);
    assert_eq!(p.update(1100, false, false), Some((Button::Pwr, Gesture::Short)));
    assert_eq!(p.update(1200, true, false), None);
    assert_eq!(p.update(2800, false, false), Some((Button::Boot, Gesture::Long)));
}

#[test]
fn combo_fires_once_and_resets_after_either_button_release() {
    let mut c = ComboHold::default();
    assert!(!c.update(0, true, true));
    assert!(!c.update(2999, true, true));
    assert!(c.update(3000, true, true));
    assert!(!c.update(6000, true, true));
    assert!(!c.update(6100, true, false));
    assert!(!c.update(6200, true, true));
    assert!(c.update(9200, true, true));
}

#[test]
fn combo_handles_timer_wraparound() {
    let mut c = ComboHold::default();
    assert!(!c.update(u32::MAX - 1000, true, true));
    assert!(c.update(1999, true, true));
}

#[test]
fn usb_setup_requires_two_seconds_of_simultaneous_hold() {
    let mut combo = ComboHold::default();
    assert!(!combo.update_with_hold(0, true, false, 2000));
    assert!(!combo.update_with_hold(300, true, true, 2000));
    assert!(!combo.update_with_hold(2299, true, true, 2000));
    assert!(combo.update_with_hold(2300, true, true, 2000));
    assert!(!combo.update_with_hold(2500, true, true, 2000));
    assert!(!combo.update_with_hold(2600, false, true, 2000));
}
