use eardrop_diar_experiment::{diarize, parse_output};

#[test]
fn parses_public_cli_json_and_converts_one_based_speakers() {
    let output=br#"{"file":"private-path.wav","segments":[{"start":0.091,"end":2.319,"speaker":1},{"start":3.061,"end":4.599,"speaker":2}]}"#;
    let result = parse_output(output).unwrap();
    assert_eq!(result.len(), 2);
    assert_eq!(result[0].speaker, 0);
    assert_eq!(result[1].speaker, 1);
    assert_eq!((result[0].start, result[0].end), (0.091, 2.319));
    assert!(!format!("{result:?}").contains("private-path"));
}
#[test]
fn rejects_malformed_results_without_echoing_secrets() {
    for output in [
        r#"{"file":"private-secret","segments":[{"start":-1,"end":2,"speaker":1}]}"#,
        r#"{"segments":[{"start":0,"end":1,"speaker":9}]}"#,
        r#"{"segments":[{"start":2,"end":1,"speaker":1}]}"#,
        r#"{"file":"private-secret"}"#,
        "not json",
    ] {
        let err = parse_output(output.as_bytes()).unwrap_err().to_string();
        assert!(!err.contains("private-secret"));
    }
    assert!(parse_output(br#"{"segments":[]}"#).unwrap().is_empty());
}
#[test]
fn missing_paths_fail_without_leaking_path() {
    let temp = tempfile::tempdir().unwrap();
    let err = diarize(
        &temp.path().join("private-engine"),
        &temp.path().join("private-model"),
        &temp.path().join("private-audio"),
    )
    .unwrap_err()
    .to_string();
    assert!(!err.contains("private"));
}
