use eardrop_firmware_core::screen::{draw_list, Frame4, ListRow};

#[test]
fn recording_list_matches_cpp_with_playback_and_statuses() {
    let rows = [
        ListRow {
            mode: 'p',
            time: "09:10",
            duration: "41:08",
            state: 2,
            playing: true,
        },
        ListRow {
            mode: 'p',
            time: "08:52",
            duration: "03:21",
            state: 1,
            playing: false,
        },
        ListRow {
            mode: 'm',
            time: "어제 17:30",
            duration: "1h52m",
            state: 0,
            playing: false,
        },
        ListRow {
            mode: 'p',
            time: "어제 12:03",
            duration: "00:48",
            state: 3,
            playing: false,
        },
        ListRow {
            mode: 'm',
            time: "12/02 09:00",
            duration: "10:00",
            state: 0,
            playing: false,
        },
        ListRow {
            mode: 'p',
            time: "12/01 08:00",
            duration: "01:05",
            state: 0,
            playing: false,
        },
    ];
    let mut f = Frame4::new();
    draw_list(&mut f, &rows, "09:35", 2, 7, true);
    assert_eq!(f.missing_glyphs(), 0);
    assert_eq!(f.data().as_slice(), include_bytes!("golden/list_rows.bin"));
}
#[test]
fn empty_list_single_server_matches_cpp() {
    let mut f = Frame4::new();
    draw_list(&mut f, &[], "", 0, 1, false);
    assert_eq!(f.missing_glyphs(), 0);
    assert_eq!(f.data().as_slice(), include_bytes!("golden/list_empty.bin"));
}
