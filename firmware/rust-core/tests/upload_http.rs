#[path = "../../rust-device/src/upload_http.rs"]
mod upload_http;

use eardrop_firmware_core::upload_session::{Reply, Request};
use std::io::{self, Cursor, Read, Write};

struct Wire {
    request: Vec<u8>,
    response: Cursor<Vec<u8>>,
}
impl Wire {
    fn new(response: &[u8]) -> Self {
        Self {
            request: vec![],
            response: Cursor::new(response.to_vec()),
        }
    }
}
impl Read for Wire {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        let count = out.len().min(3);
        self.response.read(&mut out[..count])
    }
}
impl Write for Wire {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        let n = data.len().min(7);
        self.request.extend(&data[..n]);
        Ok(n)
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn sends_requested_wav_range_and_receives_offset() {
    let mut wav = Cursor::new(b"abcdefghijkl".to_vec());
    let mut wire = Wire::new(b"HTTP/1.0 200 OK\r\nContent-Length: 14\r\n\r\n{\"received\":8}");
    let request = Request::Put {
        mode: "meeting",
        id: "r-1",
        offset: 4,
        len: 4,
    };
    assert_eq!(
        upload_http::send(
            &mut wire,
            &mut wav,
            "pc.local",
            8443,
            "/recorder",
            "device-token",
            request
        )
        .unwrap(),
        Reply::Received(8)
    );
    let request = String::from_utf8(wire.request).unwrap();
    assert!(request.starts_with(
        "PUT /recorder/ingest/meeting/r-1?offset=4 HTTP/1.0\r\nHost: pc.local:8443\r\n"
    ));
    assert!(request.contains("\r\nAuthorization: Bearer device-token\r\n"));
    assert!(request.ends_with("Content-Length: 4\r\n\r\nefgh"));
}

#[test]
fn rejects_invalid_config_before_writing_and_does_not_follow_redirects() {
    let mut wav = Cursor::new([]);
    let mut wire =
        Wire::new(b"HTTP/1.1 302 Moved\r\nLocation: https://other\r\nContent-Length: 0\r\n\r\n");
    let req = || Request::Start {
        mode: "personal",
        metadata_json: b"{}",
    };
    for (host, prefix, token) in [
        ("bad host", "", "t"),
        ("pc", "/?x", "t"),
        ("pc", "", "t\r\n"),
    ] {
        assert!(upload_http::send(&mut wire, &mut wav, host, 443, prefix, token, req()).is_err());
        assert!(wire.request.is_empty());
    }
    assert_eq!(
        upload_http::send(&mut wire, &mut wav, "pc", 443, "", "t", req()).unwrap(),
        Reply::Invalid
    );
}

#[test]
fn rejects_truncated_oversized_and_ambiguous_responses() {
    let mut wav = Cursor::new([]);
    for response in [
        "HTTP/1.1 200 OK\r\nContent-Length: 12\r\n\r\n{}",
        "HTTP/1.1 200 OK\r\nContent-Length: 1000000\r\n\r\n",
        "HTTP/1.1 200 OK\r\nContent-Length: 11\r\nContent-Length: 11\r\n\r\n{\"ok\":true}",
        "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nContent-Length: 11\r\n\r\n{\"ok\":true}",
    ] {
        let mut wire = Wire::new(response.as_bytes());
        let request = Request::Finish {
            mode: "meeting",
            id: "r-1",
            sha256: &"aa".repeat(32),
        };
        assert!(upload_http::send(&mut wire, &mut wav, "pc", 443, "", "t", request).is_err());
    }
}

#[test]
fn refuses_a_wav_that_ends_inside_the_requested_chunk() {
    let mut wire = Wire::new(b"HTTP/1.0 200 OK\r\nContent-Length: 14\r\n\r\n{\"received\":8}");
    let mut wav = Cursor::new(b"abcdef");
    let request = Request::Put {
        mode: "meeting",
        id: "r-1",
        offset: 4,
        len: 4,
    };
    assert!(upload_http::send(&mut wire, &mut wav, "pc", 443, "", "t", request).is_err());
}
