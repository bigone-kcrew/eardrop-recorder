use eardrop_native_prototype::{llm_bridge::Connection, settings::SettingsStore, state::Provider};
use std::{io::{BufRead, BufReader, Read, Write}, net::TcpListener, thread};

#[test]
fn explicit_consent_is_required_and_saved_settings_are_used() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/v1", listener.local_addr().unwrap());
    let root = tempfile::tempdir().unwrap();
    let mut store = SettingsStore::open(root.path()).unwrap();
    store.data.draft.select_provider(Provider::Exaone);
    store.data.draft.url = url;
    store.data.draft.key = "synthetic-key".into();
    store.data.header_name = "X-Example".into();
    store.data.header_value = "synthetic-header".into();
    store.save().unwrap();
    let loaded = SettingsStore::open(root.path()).unwrap();
    let connection = Connection::from_settings(&loaded.data);
    assert!(connection.test(false).is_err());
    let synthetic = [eardrop_compat::merge::Utterance { start: 0.0, end: 1.0, speaker: None, text: "합성 문장".into() }];
    assert!(connection.summarize(false, &synthetic, "meeting").is_err());
    listener.set_nonblocking(true).unwrap();
    assert_eq!(listener.accept().err().unwrap().kind(), std::io::ErrorKind::WouldBlock);
    listener.set_nonblocking(false).unwrap();
    let worker = thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let mut stream = BufReader::new(stream); let mut headers = String::new(); let mut length = 0;
        loop { let mut line = String::new(); stream.read_line(&mut line).unwrap(); if line == "\r\n" { break; }
            if let Some((name, value)) = line.split_once(':') { if name.eq_ignore_ascii_case("content-length") { length = value.trim().parse().unwrap(); } }
            headers.push_str(&line);
        }
        let mut body = vec![0; length]; stream.read_exact(&mut body).unwrap();
        let payload = br#"{"choices":[{"message":{"content":"OK"}}]}"#;
        write!(stream.get_mut(), "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", payload.len()).unwrap();
        stream.get_mut().write_all(payload).unwrap();
        (headers, serde_json::from_slice::<serde_json::Value>(&body).unwrap())
    });
    connection.test(true).unwrap();
    let (headers, body) = worker.join().unwrap();
    let headers = headers.to_ascii_lowercase();
    assert!(headers.contains("authorization: bearer synthetic-key"));
    assert!(headers.contains("x-example: synthetic-header"));
    assert_eq!(body["reasoning_effort"], "low");
    assert!(body["messages"][0]["content"].as_str().unwrap().contains("연결 시험"));
}

#[test]
fn confirmation_destination_never_reveals_path_or_credentials() {
    let root = tempfile::tempdir().unwrap();
    let mut store = SettingsStore::open(root.path()).unwrap();
    store.data.draft.url = "https://user:synthetic-secret@example.com:4443/private?token=synthetic-secret".into();
    let connection = Connection::from_settings(&store.data);
    let destination = connection.destination().unwrap();
    assert_eq!(destination, "https://example.com:4443");
    assert!(!destination.contains("synthetic-secret"));
    assert!(!destination.contains("private"));
}

#[test]
fn failed_probe_does_not_reveal_api_key_or_header_value() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/v1", listener.local_addr().unwrap());
    let worker = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let _ = stream.read(&mut [0u8; 4096]);
        let _ = stream.write_all(b"HTTP/1.1 401 Unauthorized\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
    });
    let root = tempfile::tempdir().unwrap();
    let mut store = SettingsStore::open(root.path()).unwrap();
    store.data.draft.url = url;
    store.data.draft.model = "synthetic".into();
    store.data.draft.key = "secret-key-123".into();
    store.data.header_name = "X-Test".into();
    store.data.header_value = "secret-header-123".into();
    let error = Connection::from_settings(&store.data).test(true).unwrap_err();
    assert!(!error.contains("secret-key-123"));
    assert!(!error.contains("secret-header-123"));
    worker.join().unwrap();
}
