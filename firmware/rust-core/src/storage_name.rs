//! Validate a single filename before joining it to a fixed SD mount directory.
/// Experimental root-level names only; existing `/rec/YYYY/MM` support is not yet ported.
pub fn valid_recording_name(name: &str) -> bool {
    !name.is_empty() && name.len() <= 128 && name != "." && name != ".."
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}
