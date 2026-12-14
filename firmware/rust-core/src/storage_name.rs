//! Validate a single filename before joining it to a fixed SD mount directory.
/// Reject path separators and names that can escape a fixed SD mount directory.
pub fn valid_recording_name(name: &str) -> bool {
    !name.is_empty() && name.len() <= 128 && name != "." && name != ".."
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

/// Validate a relative path in `rec/YYYY/MM/name` or `rec/unsynced/name`.
pub fn valid_recording_path(path: &str) -> bool {
    let mut parts = path.split('/');
    if parts.next() != Some("rec") { return false; }
    let Some(year) = parts.next() else { return false; };
    if year == "unsynced" {
        return parts.next().map(valid_recording_name).unwrap_or(false) && parts.next().is_none();
    }
    let (Some(month), Some(name)) = (parts.next(), parts.next()) else { return false; };
    if parts.next().is_some() || year.len() != 4 || !year.bytes().all(|b| b.is_ascii_digit())
        || month.len() != 2 || !month.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }
    let month = month.as_bytes();
    let month = (month[0] - b'0') * 10 + month[1] - b'0';
    (1..=12).contains(&month) && valid_recording_name(name)
}
