use std::ffi::CString;

pub(super) fn for_esp_tls(host: &str) -> Option<(CString, i32)> {
    if host.is_empty() {
        return None;
    }
    let len = i32::try_from(host.len()).ok()?;
    // ESP-IDF 5.4.4 also logs the original pointer with %s in tcp_connect.
    let name = CString::new(host).ok()?;
    Some((name, len))
}
