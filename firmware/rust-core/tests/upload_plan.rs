use eardrop_firmware_core::upload_plan::{next_chunk, retry_delay_ms, ChunkSizer, DEFAULT_CHUNK_BYTES};
const MIB: u64 = 1024 * 1024;

#[test]
fn chunks_115_mib_and_resumes_at_server_offset() {
    let total = 115 * MIB + 123;
    let mut offset = 0;
    let mut sizes = Vec::new();
    loop {
        let c = next_chunk(total, offset, DEFAULT_CHUNK_BYTES);
        assert_eq!(c.offset, offset);
        if c.len == 0 { break; }
        offset += u64::from(c.len);
        sizes.push(c.len);
    }
    assert_eq!(offset, total);
    assert_eq!(sizes.len(), 29);
    assert_eq!(*sizes.last().unwrap(), (total - 28 * 4 * MIB) as u32);
    let resume = next_chunk(total, 8 * MIB, DEFAULT_CHUNK_BYTES);
    assert_eq!((resume.offset, resume.len), (8 * MIB, DEFAULT_CHUNK_BYTES));
}

#[test]
fn chunk_limits_and_finished_offsets() {
    assert_eq!(next_chunk(100 * MIB, 0, 50 * MIB as u32).len, 8 * MIB as u32);
    assert_eq!(next_chunk(1000, 1000, DEFAULT_CHUNK_BYTES).len, 0);
    assert_eq!(next_chunk(1000, 2000, DEFAULT_CHUNK_BYTES).len, 0);
    assert_eq!(next_chunk(0, 0, DEFAULT_CHUNK_BYTES).len, 0);
    assert_eq!(next_chunk(u64::MAX, u64::MAX - 3, 8 * MIB as u32).len, 3);
}

#[test]
fn retry_schedule_matches_firmware() {
    for (attempt, expected) in [(-3, 2000), (0, 2000), (1, 4000), (2, 8000), (7, 256000), (8, 300000), (50, 300000)] {
        assert_eq!(retry_delay_ms(attempt), expected);
    }
}

#[test]
fn failure_halves_size_success_recovers_in_three_steps() {
    let mut s = ChunkSizer::default();
    for _ in 0..8 { s.on_failure(); }
    assert_eq!(s.bytes(), 256 * 1024);
    s.on_success();
    s.on_success();
    assert_eq!(s.bytes(), 256 * 1024);
    s.on_success();
    assert_eq!(s.bytes(), 512 * 1024);
    s.on_success();
    s.on_failure();
    s.on_success();
    s.on_success();
    assert_eq!(s.bytes(), 256 * 1024);
    s.on_success();
    assert_eq!(s.bytes(), 512 * 1024);
    for _ in 0..30 { s.on_success(); }
    assert_eq!(s.bytes(), DEFAULT_CHUNK_BYTES);
}
