#[path = "../../rust-device/src/queue.rs"]
mod queue;
use std::{fs, io, path::Path, sync::atomic::AtomicBool};

fn fixture() -> std::path::PathBuf {
    let root = std::env::temp_dir().join(format!(
        "eardrop-queue-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    fs::create_dir_all(root.join("rec/unsynced")).unwrap();
    fs::create_dir_all(root.join("rec/2026/12")).unwrap();
    root
}
fn recording(root: &Path, base: &str, mode: &str) -> Vec<u8> {
    let mut wav = eardrop_firmware_core::wav_header(16000, 4).to_vec();
    wav.extend([1, 2, 3, 4]);
    fs::write(root.join(format!("{base}.wav")), &wav).unwrap();
    fs::write(
        root.join(format!("{base}.json")),
        format!(r#"{{"recording_id":"fixture","mode":"{mode}"}}"#),
    )
    .unwrap();
    wav
}

#[test]
fn restart_retries_completed_pair_and_writes_marker_only_after_ack() {
    let root = fixture();
    let base = "rec/2026/12/first-m";
    let wav = recording(&root, base, "meeting");
    let meta = fs::read(root.join(format!("{base}.json"))).unwrap();
    let busy = AtomicBool::new(false);
    assert_eq!(
        queue::next(&root, "", &busy).unwrap().as_deref(),
        Some(base)
    );
    assert!(
        queue::process(&root, base, &queue::SdGate::default(), |_, _, _, _| Err(
            io::ErrorKind::TimedOut.into()
        ))
        .is_err()
    );
    assert!(!root.join(format!("{base}.sent")).exists());
    assert_eq!(
        queue::next(&root, "", &busy).unwrap().as_deref(),
        Some(base)
    );
    queue::process(&root, base, &queue::SdGate::default(), |mode, _, _, _| {
        assert_eq!(mode, "meeting");
        Ok(queue::Outcome::Ack)
    })
    .unwrap();
    assert_eq!(queue::next_and_count(&root, "", &busy).unwrap(), (None, 0));
    assert_eq!(fs::read(root.join(format!("{base}.wav"))).unwrap(), wav);
    assert_eq!(fs::read(root.join(format!("{base}.json"))).unwrap(), meta);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn advances_past_invalid_files_and_honors_terminal_markers() {
    let root = fixture();
    let busy = AtomicBool::new(false);
    for name in ["a", "b", "c", "d"] {
        recording(&root, &format!("rec/unsynced/{name}"), "personal");
    }
    fs::write(root.join("rec/unsynced/a.json"), b"{").unwrap();
    fs::write(root.join("rec/unsynced/b.sent"), b"1").unwrap();
    fs::write(root.join("rec/unsynced/c.conflict"), b"1").unwrap();
    fs::write(root.join("rec/unsynced/orphan.wav"), b"partial").unwrap();
    assert!(queue::process(
        &root,
        "rec/unsynced/a",
        &queue::SdGate::default(),
        |_, _, _, _| panic!("invalid metadata sent")
    )
    .is_err());
    assert_eq!(
        queue::next(&root, "rec/unsynced/a", &busy)
            .unwrap()
            .as_deref(),
        Some("rec/unsynced/d")
    );
    queue::process(
        &root,
        "rec/unsynced/d",
        &queue::SdGate::default(),
        |_, _, _, _| Ok(queue::Outcome::Conflict),
    )
    .unwrap();
    assert!(!root.join("rec/unsynced/d.sent").exists());
    assert!(root.join("rec/unsynced/d.conflict").is_file());
    assert_eq!(
        queue::next_and_count(&root, "rec/unsynced/d", &busy).unwrap(),
        (None, 1)
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn recorder_waits_for_current_sd_operation_then_has_exclusive_access() {
    use std::{
        sync::{atomic::Ordering, mpsc},
        thread,
    };
    let gate = queue::SdGate::default();
    thread::scope(|scope| {
        let (entered, active) = mpsc::channel();
        let (end_io, wait_io) = mpsc::channel();
        let other = &gate;
        scope.spawn(move || {
            other
                .upload(|| {
                    entered.send(()).unwrap();
                    wait_io.recv().unwrap();
                    Ok(())
                })
                .unwrap()
        });
        active.recv().unwrap();
        let (started, recording) = mpsc::channel();
        let (end_rec, wait_rec) = mpsc::channel();
        scope.spawn(move || {
            let _guard = other.recording();
            started.send(()).unwrap();
            wait_rec.recv().unwrap();
        });
        while !gate.busy.load(Ordering::Acquire) {
            thread::yield_now()
        }
        assert!(matches!(
            recording.try_recv(),
            Err(mpsc::TryRecvError::Empty)
        ));
        end_io.send(()).unwrap();
        recording.recv().unwrap();
        assert_eq!(
            gate.upload(|| Ok(())).unwrap_err().kind(),
            io::ErrorKind::WouldBlock
        );
        end_rec.send(()).unwrap();
    });
    gate.upload(|| Ok(())).unwrap();
}

#[test]
fn network_wait_allows_recording_and_sd_reader_resumes_at_same_offset() {
    use std::io::SeekFrom;
    let gate = queue::SdGate::default();
    let root = fixture();
    let base = "rec/unsynced/with-audio";
    let audio = recording(&root, base, "personal");
    queue::process(&root, base, &gate, |_, _, _, wav| {
        wav.seek(SeekFrom::Start(44))?;
        let mut sample = [0; 2];
        wav.read_exact(&mut sample)?;
        assert_eq!(sample, [1, 2]);
        let guard = gate.recording();
        assert_eq!(
            wav.read_exact(&mut sample).unwrap_err().kind(),
            io::ErrorKind::WouldBlock
        );
        assert_eq!(
            wav.seek(SeekFrom::Start(0)).unwrap_err().kind(),
            io::ErrorKind::WouldBlock
        );
        drop(guard);
        wav.read_exact(&mut sample)?;
        assert_eq!(sample, [3, 4]);
        Ok(queue::Outcome::Ack)
    })
    .unwrap();
    assert_eq!(fs::read(root.join(format!("{base}.wav"))).unwrap(), audio);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn a_recording_request_after_server_ack_defers_the_marker_without_losing_files() {
    use std::sync::atomic::Ordering;
    let gate = queue::SdGate::default();
    let root = fixture();
    let base = "rec/unsynced/interrupted-ack";
    let audio = recording(&root, base, "personal");
    let metadata = fs::read(root.join(format!("{base}.json"))).unwrap();
    let result = queue::process(&root, base, &gate, |_, _, _, _| {
        // Exact handoff point between a server ACK and local SD marking.
        gate.busy.store(true, Ordering::Release);
        Ok(queue::Outcome::Ack)
    });
    assert_eq!(result.unwrap_err().kind(), io::ErrorKind::WouldBlock);
    assert!(!root.join(format!("{base}.sent")).exists());
    assert_eq!(fs::read(root.join(format!("{base}.wav"))).unwrap(), audio);
    assert_eq!(
        fs::read(root.join(format!("{base}.json"))).unwrap(),
        metadata
    );
    gate.busy.store(false, Ordering::Release);
    assert_eq!(
        queue::next(&root, "", &gate.busy).unwrap().as_deref(),
        Some(base)
    );
    queue::process(&root, base, &gate, |_, _, _, _| Ok(queue::Outcome::Ack)).unwrap();
    assert!(root.join(format!("{base}.sent")).exists());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn recovers_interrupted_wav_without_overwriting_existing_recordings() {
    let root = fixture();
    let completed = "rec/2026/12/complete-p";
    let original = recording(&root, completed, "personal");
    let orphan = "rec/unsynced/interrupted-m";
    let mut wav = eardrop_firmware_core::wav_header(16000, 2).to_vec();
    wav.extend([1, 2, 3, 4, 5]);
    fs::write(root.join(format!("{orphan}.wav")), wav).unwrap();
    assert_eq!(queue::recover_orphans(&root, "device", || "recovered-id".into()).unwrap(), 1);
    assert_eq!(queue::recover_orphans(&root, "device", || panic!("already recovered")).unwrap(), 0);
    assert_eq!(fs::read(root.join(format!("{completed}.wav"))).unwrap(), original);
    let fixed = fs::read(root.join(format!("{orphan}.wav"))).unwrap();
    assert_eq!(&fixed[..44], &eardrop_firmware_core::wav_header(16000, 4));
    assert_eq!(&fixed[44..], &[1, 2, 3, 4]);
    let meta: serde_json::Value = serde_json::from_slice(&fs::read(root.join(format!("{orphan}.json"))).unwrap()).unwrap();
    assert_eq!(meta["mode"], "meeting");
    assert_eq!(meta["recovered"], true);
    assert_eq!(meta["recording_id"], "recovered-id");
    fs::remove_dir_all(root).unwrap();
}
