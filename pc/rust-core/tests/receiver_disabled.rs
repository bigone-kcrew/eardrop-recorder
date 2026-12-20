use eardrop_compat::receiver::Receiver;

#[test]
fn normal_receiver_construction_fails_without_creating_files() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("recordings");
    let result = Receiver::new(root.clone(), temp.path().join("tokens.json"), temp.path().join("library.db"));
    assert!(matches!(result, Err(e) if e.kind() == std::io::ErrorKind::Unsupported));
    assert!(!root.exists());
}
