//! Upload chunk sizing and retry policy, independent of networking.

pub const DEFAULT_CHUNK_BYTES: u32 = 4 * 1024 * 1024;
const MAX_CHUNK_BYTES: u32 = 8 * 1024 * 1024;
const MIN_CHUNK_BYTES: u32 = 256 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Chunk { pub offset: u64, pub len: u32 }

pub fn next_chunk(total: u64, server_offset: u64, requested: u32) -> Chunk {
    if server_offset >= total { return Chunk { offset: server_offset, len: 0 }; }
    let cap = requested.min(MAX_CHUNK_BYTES);
    Chunk { offset: server_offset, len: (total - server_offset).min(u64::from(cap)) as u32 }
}

pub fn retry_delay_ms(attempt: i32) -> u32 {
    if attempt >= 8 { return 300_000; }
    (2000u32 << attempt.max(0)).min(300_000)
}

pub struct ChunkSizer { bytes: u32, streak: u8 }
impl Default for ChunkSizer {
    fn default() -> Self { Self { bytes: DEFAULT_CHUNK_BYTES, streak: 0 } }
}
impl ChunkSizer {
    pub fn bytes(&self) -> u32 { self.bytes }
    pub fn on_failure(&mut self) {
        self.streak = 0;
        if self.bytes > MIN_CHUNK_BYTES { self.bytes /= 2; }
    }
    pub fn on_success(&mut self) {
        self.streak += 1;
        if self.streak >= 3 {
            self.streak = 0;
            if self.bytes < DEFAULT_CHUNK_BYTES { self.bytes *= 2; }
        }
    }
}
