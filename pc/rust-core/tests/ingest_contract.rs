use eardrop_compat::ingest::{authorize, classify_chunk, classify_finish, classify_start, upload_id, AuthResult, ChunkResult, FinishResult, StartResult};
use serde_json::json;

#[test]
fn authorization_matches_mode_and_fails_closed_on_corrupt_tokens() {
    let tokens = json!([{"mode":"personal","sha256":"2bb80d537b1da3e38bd30361aa855686bde0eacd7162fef6a25fe97bf527a25b"}]);
    assert_eq!(authorize("personal", "secret", &tokens), AuthResult::Allowed);
    assert_eq!(authorize("meeting", "secret", &tokens), AuthResult::Forbidden);
    assert_eq!(authorize("personal", "wrong", &tokens), AuthResult::Unauthorized);
    assert_eq!(authorize("invalid", "secret", &tokens), AuthResult::NotFound);
    assert_eq!(authorize("personal", "secret", &json!({})), AuthResult::Unavailable);
    assert_eq!(authorize("personal", "", &json!({})), AuthResult::Unauthorized);
}

#[test]
fn repeated_start_returns_saved_offset_or_id_conflict() {
    assert_eq!(classify_start("abcdef", "ABCDEF", 8, false), StartResult::Resume { offset: 8, done: false });
    assert_eq!(classify_start("abcdef", "abcdef", 20, true), StartResult::Resume { offset: 20, done: true });
    assert_eq!(classify_start("abcdef", "123456", 8, false), StartResult::IdConflict);
}

#[test]
fn finish_checks_hash_and_offset_before_finalizing() {
    assert_eq!(classify_finish("abcd", "wrong", 20, 20, false), FinishResult::HashMismatch { discard_partial: true });
    assert_eq!(classify_finish("abcd", "wrong", 20, 20, true), FinishResult::HashMismatch { discard_partial: false });
    assert_eq!(classify_finish("abcd", "ABCD", 8, 20, false), FinishResult::Incomplete { offset: 8 });
    assert_eq!(classify_finish("abcd", "abcd", 20, 20, false), FinishResult::VerifyContent);
    assert_eq!(classify_finish("abcd", "abcd", 20, 20, true), FinishResult::AlreadyDone);
}

#[test]
fn upload_id_is_mode_scoped_and_matches_python() {
    assert_eq!(upload_id("personal", "abc"), "eedc6f032f295de6f2fee8366d17231c");
    assert_ne!(upload_id("personal", "abc"), upload_id("meeting", "abc"));
}

#[test]
fn chunk_retries_resume_and_conflicts_match_python() {
    assert_eq!(classify_chunk(8, 20, 8, 4), ChunkResult::Append { received: 12 });
    assert_eq!(classify_chunk(8, 20, 0, 4), ChunkResult::AlreadyReceived { received: 8 });
    assert_eq!(classify_chunk(8, 20, 7, 4), ChunkResult::Conflict { offset: 8 });
    assert_eq!(classify_chunk(18, 20, 18, 4), ChunkResult::BeyondTotal);
    assert_eq!(classify_chunk(0, 20_000_000, 0, 10 * 1024 * 1024), ChunkResult::TooLarge);
}
