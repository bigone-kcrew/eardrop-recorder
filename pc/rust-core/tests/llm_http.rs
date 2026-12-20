use eardrop_compat::{
    llm::{summarize, Config},
    merge::Utterance,
};
use serde_json::{json, Map, Value};
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::TcpListener,
    thread,
    time::Duration,
};

fn server(
    status: &str,
    content: Vec<u8>,
    pause: Duration,
) -> (String, thread::JoinHandle<(String, Value)>) {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = l.local_addr().unwrap();
    let status = status.to_owned();
    let worker = thread::spawn(move || {
        let (socket, _) = l.accept().unwrap();
        socket
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        let mut rd = BufReader::new(socket);
        let mut headers = String::new();
        let mut length = 0usize;
        loop {
            let mut line = String::new();
            if rd.read_line(&mut line).unwrap() == 0 {
                break;
            }
            if line == "\r\n" {
                break;
            }
            if let Some((k, v)) = line.split_once(':') {
                if k.eq_ignore_ascii_case("content-length") {
                    length = v.trim().parse().unwrap();
                }
            }
            headers.push_str(&line);
        }
        let mut body = vec![0; length];
        rd.read_exact(&mut body).unwrap();
        thread::sleep(pause);
        let response=format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\nLocation: http://127.0.0.1:9/nope\r\nConnection: close\r\n\r\n",content.len());
        let socket = rd.get_mut();
        let _ = socket.write_all(response.as_bytes());
        let _ = socket.write_all(&content);
        (headers, serde_json::from_slice(&body).unwrap())
    });
    (format!("http://{addr}/v1"), worker)
}
fn cfg<'a>(url: &'a str) -> Config<'a> {
    Config {
        url,
        key: "synthetic-secret",
        model: "m",
        timeout: Duration::from_secs(2),
        header: Some(("X-Gateway-Key", "synthetic-header")),
    }
}
fn utterances() -> Vec<Utterance> {
    vec![Utterance {
        start: 0.0,
        end: 1.0,
        speaker: Some(1),
        text: "합성".into(),
    }]
}
#[test]
fn sends_request_headers_and_parses_response() {
    let content=json!({"choices":[{"message":{"content":"```json\n{\"title\":\"t\",\"summary\":\"s\",\"decisions\":[],\"todos\":[]}\n```"}}]}).to_string().into_bytes();
    let (url, server) = server("200 OK", content, Duration::ZERO);
    let mut extra = Map::new();
    extra.insert("reasoning_effort".into(), json!("low"));
    extra.insert("model".into(), json!("unsafe override"));
    let result = summarize(&cfg(&url), &utterances(), "meeting", "memo", &extra).unwrap();
    assert_eq!(result["title"], "t");
    let (headers, body) = server.join().unwrap();
    let h = headers.to_ascii_lowercase();
    assert!(h.starts_with("post /v1/chat/completions http/1.1"));
    assert!(h.contains("authorization: bearer synthetic-secret"));
    assert!(h.contains("x-gateway-key: synthetic-header"));
    assert_eq!(body["model"], "m");
    assert_eq!(body["reasoning_effort"], "low");
}
#[test]
fn redirects_and_unauthorized_do_not_expose_secrets() {
    for status in ["302 Found", "401 Unauthorized"] {
        let (url, server) = server(status, b"{}".to_vec(), Duration::ZERO);
        let error = summarize(&cfg(&url), &utterances(), "meeting", "memo", &Map::new())
            .unwrap_err()
            .to_string();
        assert!(!error.contains("synthetic-secret"));
        assert!(!error.contains("synthetic-header"));
        if status.starts_with("302") {
            assert!(error.contains("이동"));
        } else {
            assert!(error.contains("401"));
        }
        server.join().unwrap();
    }
}
#[test]
fn timeout_is_reported_without_secrets() {
    let (url, server) = server("200 OK", b"{}".to_vec(), Duration::from_millis(200));
    let mut c = cfg(&url);
    c.timeout = Duration::from_millis(30);
    let e = summarize(&c, &utterances(), "meeting", "memo", &Map::new())
        .unwrap_err()
        .to_string();
    assert!(e.contains("시간"));
    assert!(!e.contains("synthetic-secret"));
    server.join().unwrap();
}
#[test]
fn response_over_two_mebibytes_is_rejected() {
    let (url, server) = server("200 OK", vec![b'x'; 2 * 1024 * 1024 + 1], Duration::ZERO);
    let e = summarize(&cfg(&url), &utterances(), "meeting", "memo", &Map::new())
        .unwrap_err()
        .to_string();
    assert!(e.contains("너무 큽니다"));
    server.join().unwrap();
}
#[test]
fn connection_probe_uses_short_message_and_omits_empty_credentials() {
    let content = json!({"choices":[{"message":{"content":"OK"}}]})
        .to_string()
        .into_bytes();
    let (url, server) = server("200 OK", content, Duration::ZERO);
    let c = Config {
        url: &url,
        key: "",
        model: "m",
        timeout: Duration::from_secs(2),
        header: None,
    };
    eardrop_compat::llm::test_connection(&c, &Map::new()).unwrap();
    let (headers, body) = server.join().unwrap();
    assert!(!headers.to_ascii_lowercase().contains("authorization:"));
    assert_eq!(
        body["messages"][0]["content"],
        "연결 시험입니다. OK 라고만 답하세요."
    );
}
#[test]
fn slow_response_body_reports_timeout() {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/v1", l.local_addr().unwrap());
    let server = thread::spawn(move || {
        let (socket, _) = l.accept().unwrap();
        let mut rd = BufReader::new(socket);
        let mut length = 0;
        loop {
            let mut line = String::new();
            rd.read_line(&mut line).unwrap();
            if line == "\r\n" {
                break;
            }
            if let Some((k, v)) = line.split_once(':') {
                if k.eq_ignore_ascii_case("content-length") {
                    length = v.trim().parse().unwrap();
                }
            }
        }
        let mut body = vec![0; length];
        rd.read_exact(&mut body).unwrap();
        rd.get_mut()
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 8\r\n\r\n")
            .unwrap();
        rd.get_mut().flush().unwrap();
        thread::sleep(Duration::from_millis(200));
        let _ = rd.get_mut().write_all(b"12345678");
    });
    let mut c = cfg(&url);
    c.timeout = Duration::from_millis(30);
    let e = summarize(&c, &utterances(), "meeting", "memo", &Map::new())
        .unwrap_err()
        .to_string();
    assert!(e.contains("시간"), "{e}");
    assert!(!e.contains("synthetic-secret"));
    server.join().unwrap();
}
