use eardrop_compat::minutes::{render_csv, render_md, Minutes};
use serde_json::Value;

#[test]
fn markdown_and_csv_match_python_synthetic_fixtures() {
    let cases: Value = serde_json::from_str(include_str!("fixtures/minutes.json")).unwrap();
    for case in cases.as_array().unwrap() {
        let m = Minutes::from_json(&case["input"]).unwrap();
        let name = case["name"].as_str().unwrap();
        assert_eq!(
            render_md(&m),
            case["md"].as_str().unwrap(),
            "markdown fixture: {name}"
        );
        assert_eq!(
            render_csv(&m),
            case["csv"].as_str().unwrap(),
            "csv fixture: {name}"
        );
    }
}
