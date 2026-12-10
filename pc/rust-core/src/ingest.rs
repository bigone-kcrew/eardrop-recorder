//! Pure protocol decisions; these functions do not perform HTTP or file writes.
use serde_json::Value;
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;

#[derive(Debug, PartialEq, Eq)]
pub enum AuthResult { Allowed, Unauthorized, Forbidden, NotFound, Unavailable }

/// Validate token hashes from the existing tokens.json. No raw token is logged.
pub fn authorize(mode: &str, token: &str, tokens: &Value) -> AuthResult {
    if mode != "personal" && mode != "meeting" { return AuthResult::NotFound; }
    if token.is_empty() { return AuthResult::Unauthorized; }
    let items = match tokens.as_array() {
        Some(v) if v.iter().all(Value::is_object) => v,
        _ => return AuthResult::Unavailable,
    };
    let digest = format!("{:x}", Sha256::digest(token.as_bytes()));
    let mut owner = None;
    for item in items {
        let hash = item.get("sha256").and_then(Value::as_str).unwrap_or("");
        if bool::from(hash.as_bytes().ct_eq(digest.as_bytes())) {
            owner = item.get("mode").and_then(Value::as_str);
        }
    }
    match owner {
        None => AuthResult::Unauthorized,
        Some(owner) if owner == mode => AuthResult::Allowed,
        Some(_) => AuthResult::Forbidden,
    }
}

/// Match Python's sha256(mode + "/" + recording_id) first 16 bytes.
pub fn upload_id(mode: &str, recording_id: &str) -> String {
    let hash = Sha256::digest(format!("{mode}/{recording_id}").as_bytes());
    format!("{:x}", hash)[..32].to_owned()
}

#[derive(Debug, PartialEq, Eq)]
pub enum StartResult {
    Resume { offset: u64, done: bool },
    IdConflict,
}

/// Compare the stored normalized hash before resuming a matching recording ID.
pub fn classify_start(stored_sha: &str, request_sha: &str, offset: u64, done: bool) -> StartResult {
    if stored_sha == request_sha.to_ascii_lowercase() {
        StartResult::Resume { offset, done }
    } else {
        StartResult::IdConflict
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum FinishResult {
    HashMismatch { discard_partial: bool },
    AlreadyDone,
    Incomplete { offset: u64 },
    VerifyContent,
}

/// Decide whether the completed bytes may proceed to full-file SHA-256 verification.
pub fn classify_finish(stored_sha: &str, request_sha: &str, received: u64, total: u64, done: bool) -> FinishResult {
    if stored_sha != request_sha.to_ascii_lowercase() {
        FinishResult::HashMismatch { discard_partial: !done }
    } else if done {
        FinishResult::AlreadyDone
    } else if received != total {
        FinishResult::Incomplete { offset: received }
    } else {
        FinishResult::VerifyContent
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum ChunkResult {
    Append { received: u64 },
    AlreadyReceived { received: u64 },
    Conflict { offset: u64 },
    BeyondTotal,
    TooLarge,
}

/// Decision made while holding the upload's lock, before modifying the file.
pub fn classify_chunk(got: u64, total: u64, offset: u64, length: u64) -> ChunkResult {
    if length >= 10 * 1024 * 1024 { return ChunkResult::TooLarge; }
    let end = match offset.checked_add(length) { Some(v) => v, None => return ChunkResult::Conflict { offset: got } };
    if offset == got {
        if end > total { ChunkResult::BeyondTotal } else { ChunkResult::Append { received: end } }
    } else if end <= got {
        ChunkResult::AlreadyReceived { received: got }
    } else {
        ChunkResult::Conflict { offset: got }
    }
}
