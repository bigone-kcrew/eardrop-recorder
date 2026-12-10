use eardrop_compat::{
    llm::{build_body, parse_summary, preset, validate_header, MAX_CHARS},
    merge::Utterance,
};
use serde_json::{json, Value};

#[test]
fn requests_match_python_golden_fixtures() {
    let cases: Value = serde_json::from_str(include_str!("fixtures/llm.json")).unwrap();
    for case in cases.as_array().unwrap() {
        let utterances: Vec<_> = case["utterances"]
            .as_array()
            .unwrap()
            .iter()
            .map(|u| Utterance {
                start: u["start"].as_f64().unwrap(),
                end: u["end"].as_f64().unwrap(),
                speaker: u["speaker"].as_i64(),
                text: u["text"].as_str().unwrap().into(),
            })
            .collect();
        let body = build_body(
            "fixture",
            &utterances,
            case["mode"].as_str().unwrap(),
            case["style"].as_str().unwrap(),
            case["extra"].as_object().unwrap(),
        );
        assert_eq!(body, case["expected_body"], "{}", case["name"]);
    }
}
#[test]
fn json_extraction_handles_think_blocks_and_rejects_invalid_shapes() {
    let good = json!({"title":"t","summary":"s","decisions":["d"],"todos":[]});
    assert_eq!(
        parse_summary(&format!(
            "<THINK>{{hidden}}</THINK>\n```json\n{good}\n``` tail"
        ))
        .unwrap(),
        good
    );
    assert!(parse_summary("sorry {\"title\":1}").is_err());
    assert!(parse_summary("not json").is_err());
}
#[test]
fn extra_headers_and_long_unicode_transcripts() {
    for (name, value) in [
        ("Host", "x"),
        ("Bad Name", "v"),
        ("X-A", "v\r\nInjected: 1"),
        ("Authorization", "bad"),
    ] {
        assert!(validate_header(name, value).is_err());
    }
    assert!(validate_header("X-Gateway-Key", "synthetic").is_ok());
    let utt = Utterance {
        start: 0.0,
        end: 1.0,
        speaker: None,
        text: "가".repeat(MAX_CHARS + 20),
    };
    let body = build_body("m", &[utt], "meeting", "memo", &serde_json::Map::new());
    let content = body["messages"][1]["content"].as_str().unwrap();
    assert!(content.contains("...(중간 생략)..."));
    assert!(content.contains("길이 제한"));
}

#[test]
fn provider_presets_match_existing_contract() {
    let exaone = preset("exaone").unwrap();
    assert_eq!(
        (exaone.url, exaone.model, exaone.reasoning_low),
        ("https://api.exaone.ai/v1", "k-exaone_v2.5", true)
    );
    assert_eq!(exaone.extra()["reasoning_effort"], "low");
    let nim = preset("nim").unwrap();
    assert_eq!(
        (nim.url, nim.model),
        (
            "https://integrate.api.nvidia.com/v1",
            "nvidia/nemotron-3-ultra-550b-a55b"
        )
    );
    assert_eq!(
        preset("openrouter").unwrap().url,
        "https://openrouter.ai/api/v1"
    );
    assert!(preset("custom").unwrap().extra().is_empty());
    assert!(preset("not-a-provider").is_none());
}
