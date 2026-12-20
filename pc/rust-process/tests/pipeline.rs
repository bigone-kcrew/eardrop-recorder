use eardrop_compat::merge::{Segment, Turn, Utterance};
use eardrop_process_experiment::*;
use serde_json::{json, Value};
use std::{
    path::Path,
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Arc, Barrier,
    },
};

struct Fake {
    calls: AtomicUsize,
    cancel: bool,
    barrier: Option<Arc<Barrier>>,
}
impl Engine for Fake {
    fn stt(&self, _: &Path, cancel: &AtomicBool) -> Result<Vec<Segment>, ()> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        if let Some(b) = &self.barrier {
            b.wait();
            b.wait();
        }
        if self.cancel {
            cancel.store(true, Ordering::SeqCst);
        }
        Ok(vec![Segment {
            start: 0.,
            end: 1.,
            text: "안녕하세요".into(),
        }])
    }
    fn diarize(&self, _: &Path, _: &AtomicBool) -> Result<Vec<Turn>, ()> {
        self.calls.fetch_add(10, Ordering::SeqCst);
        Ok(vec![Turn {
            start: 0.,
            end: 1.,
            speaker: 0,
        }])
    }
    fn summarize(
        &self,
        _: &LlmSettings<'_>,
        _: &[Utterance],
        _: &str,
        _: &str,
    ) -> Result<Value, ()> {
        self.calls.fetch_add(100, Ordering::SeqCst);
        Ok(json!({"title":"요약 제목","summary":"요약","decisions":[],"todos":[]}))
    }
}
fn fake() -> Fake {
    Fake {
        calls: AtomicUsize::new(0),
        cancel: false,
        barrier: None,
    }
}
#[test]
fn default_is_offline_and_renders_transcript_without_mutating_input() {
    let dir = tempfile::tempdir().unwrap();
    let audio = dir.path().join("input.wav");
    std::fs::write(&audio, b"synthetic").unwrap();
    let p = Processor::new(fake());
    let out = p
        .run(&Request::new(&audio), &AtomicBool::new(false))
        .unwrap();
    assert_eq!(p.engine.calls.load(Ordering::SeqCst), 1);
    assert!(out.markdown.contains("안녕하세요"));
    assert!(out.csv.contains("안녕하세요"));
    assert!(out.transcript["summary"].is_null());
    assert_eq!(std::fs::read(&audio).unwrap(), b"synthetic");
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
}
#[test]
fn explicit_diarization_and_summary() {
    let p = Processor::new(fake());
    let mut r = Request::new(Path::new("unused.wav"));
    r.diarize = true;
    r.llm = Some(LlmSettings {
        url: "http://127.0.0.1",
        key: "",
        model: "fake",
        timeout: std::time::Duration::from_secs(1),
        header: None,
        extra: Default::default(),
    });
    let out = p.run(&r, &AtomicBool::new(false)).unwrap();
    assert_eq!(p.engine.calls.load(Ordering::SeqCst), 111);
    assert_eq!(out.transcript["utterances"][0]["speaker"], 0);
    assert_eq!(out.transcript["title"], "요약 제목");
}
#[test]
fn cancellation_stops_following_stages() {
    let mut f = fake();
    f.cancel = true;
    let p = Processor::new(f);
    let mut r = Request::new(Path::new("unused.wav"));
    r.diarize = true;
    assert_eq!(
        p.run(&r, &AtomicBool::new(false)).unwrap_err(),
        ProcessError::Cancelled
    );
    assert_eq!(p.engine.calls.load(Ordering::SeqCst), 1);
}
#[test]
fn rejects_second_concurrent_job() {
    let barrier = Arc::new(Barrier::new(2));
    let mut f = fake();
    f.barrier = Some(barrier.clone());
    let p = Arc::new(Processor::new(f));
    let p2 = p.clone();
    let worker = std::thread::spawn(move || {
        p2.run(
            &Request::new(Path::new("unused.wav")),
            &AtomicBool::new(false),
        )
    });
    barrier.wait();
    assert_eq!(
        p.run(
            &Request::new(Path::new("unused.wav")),
            &AtomicBool::new(false)
        )
        .unwrap_err(),
        ProcessError::Busy
    );
    barrier.wait();
    assert!(worker.join().unwrap().is_ok());
}

struct Failing;
impl Engine for Failing {
    fn stt(&self, _: &Path, _: &AtomicBool) -> Result<Vec<Segment>, ()> {
        Err(())
    }
    fn diarize(&self, _: &Path, _: &AtomicBool) -> Result<Vec<Turn>, ()> {
        panic!("must stop")
    }
    fn summarize(
        &self,
        _: &LlmSettings<'_>,
        _: &[Utterance],
        _: &str,
        _: &str,
    ) -> Result<Value, ()> {
        panic!("must stop")
    }
}
#[test]
fn stt_failure_preserves_original_and_creates_no_output() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("input.wav");
    std::fs::write(&input, b"synthetic input").unwrap();
    assert_eq!(
        Processor::new(Failing)
            .run(&Request::new(&input), &AtomicBool::new(false))
            .unwrap_err(),
        ProcessError::Stt
    );
    assert_eq!(std::fs::read(&input).unwrap(), b"synthetic input");
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
}

struct LocalLlm;
impl Engine for LocalLlm {
    fn stt(&self, _: &Path, _: &AtomicBool) -> Result<Vec<Segment>, ()> {
        Ok(vec![Segment {
            start: 0.,
            end: 1.,
            text: "합성 문장".into(),
        }])
    }
    fn diarize(&self, _: &Path, _: &AtomicBool) -> Result<Vec<Turn>, ()> {
        Err(())
    }
    fn summarize(
        &self,
        c: &LlmSettings<'_>,
        u: &[Utterance],
        m: &str,
        s: &str,
    ) -> Result<Value, ()> {
        NativeEngine {
            whisper_model: Default::default(),
            language: String::new(),
            threads: 1,
            diar: None,
        }
        .summarize(c, u, m, s)
    }
}
#[test]
fn synthetic_summary_over_loopback() {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        stream
            .set_read_timeout(Some(std::time::Duration::from_secs(10)))
            .unwrap();
        let mut data = Vec::new();
        let mut buf = [0u8; 4096];
        loop {
            let n = stream.read(&mut buf).unwrap();
            if n == 0 {
                break;
            }
            data.extend_from_slice(&buf[..n]);
            if let Some(end) = data.windows(4).position(|s| s == b"\r\n\r\n") {
                let head = String::from_utf8_lossy(&data[..end]);
                let len = head
                    .lines()
                    .find_map(|l| {
                        l.to_ascii_lowercase()
                            .strip_prefix("content-length:")
                            .and_then(|x| x.trim().parse::<usize>().ok())
                    })
                    .unwrap_or(0);
                if data.len() >= end + 4 + len {
                    break;
                }
            }
        }
        let body=json!({"choices":[{"message":{"content":"{\"title\":\"합성 요약\",\"summary\":\"테스트\",\"decisions\":[],\"todos\":[]}"}}]}).to_string();
        write!(stream,"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",body.len(),body).unwrap();
    });
    let base = format!("http://{addr}/v1");
    let mut req = Request::new(Path::new("synthetic.wav"));
    req.llm = Some(LlmSettings {
        url: &base,
        key: "",
        model: "test",
        timeout: std::time::Duration::from_secs(10),
        header: None,
        extra: Default::default(),
    });
    let result = Processor::new(LocalLlm)
        .run(&req, &AtomicBool::new(false))
        .unwrap();
    server.join().unwrap();
    assert_eq!(result.transcript["title"], "합성 요약");
    assert!(result.markdown.contains("테스트"));
}
