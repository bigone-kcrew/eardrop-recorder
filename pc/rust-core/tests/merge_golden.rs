use eardrop_compat::merge::{assign_speakers, Segment, Turn, Utterance};
use serde_json::Value;

#[test]
fn matches_existing_python_synthetic_golden_cases() {
    let cases: Value = serde_json::from_str(include_str!("fixtures/merge.json")).unwrap();
    for case in cases.as_array().unwrap() {
        let segments: Vec<_> = case["segments"].as_array().unwrap().iter().map(|s| Segment {
            start: s["start"].as_f64().unwrap(), end: s["end"].as_f64().unwrap(),
            text: s["text"].as_str().unwrap().into(),
        }).collect();
        let turns: Vec<_> = case["turns"].as_array().unwrap().iter().map(|t| Turn {
            start: t["start"].as_f64().unwrap(), end: t["end"].as_f64().unwrap(),
            speaker: t["speaker"].as_i64().unwrap(),
        }).collect();
        let expected: Vec<_> = case["expected"].as_array().unwrap().iter().map(|u| Utterance {
            start: u["start"].as_f64().unwrap(), end: u["end"].as_f64().unwrap(),
            speaker: u["speaker"].as_i64(), text: u["text"].as_str().unwrap().into(),
        }).collect();
        let got = assign_speakers(&segments, &turns, case["merge_adjacent"].as_bool().unwrap());
        assert_eq!(got, expected, "fixture: {}", case["name"].as_str().unwrap());
    }
}
