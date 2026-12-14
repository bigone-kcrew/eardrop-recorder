//! One HTTP/1.0 request on an already authenticated TLS stream. The recorder
//! asks for connection-close framing, and never redirects its bearer token.
use eardrop_firmware_core::{
    upload_json::{self, Phase},
    upload_session::{Reply, Request},
};
use std::io::{self, Read, Seek, SeekFrom, Write};

const MAX_HEADER: usize = 8192;
const MAX_REPLY: usize = 8192;

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

fn identifier(value: &str) -> bool {
    !value.is_empty()
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}

#[cfg(not(test))]
pub(super) fn send(
    tls: &mut crate::pinned_tls::Verified,
    wav: &mut (impl Read + Seek + ?Sized),
    host: &str,
    port: u16,
    prefix: &str,
    token: &str,
    request: Request<'_>,
    abort: &std::sync::atomic::AtomicBool,
) -> io::Result<Reply> {
    exchange(tls, wav, host, port, prefix, token, request, abort)
}

#[cfg(test)]
pub(super) fn send(
    tls: &mut (impl Read + Write),
    wav: &mut (impl Read + Seek + ?Sized),
    host: &str,
    port: u16,
    prefix: &str,
    token: &str,
    request: Request<'_>,
) -> io::Result<Reply> {
    exchange(
        tls,
        wav,
        host,
        port,
        prefix,
        token,
        request,
        &std::sync::atomic::AtomicBool::new(false),
    )
}

fn exchange(
    tls: &mut (impl Read + Write),
    wav: &mut (impl Read + Seek + ?Sized),
    host: &str,
    port: u16,
    prefix: &str,
    token: &str,
    request: Request<'_>,
    abort: &std::sync::atomic::AtomicBool,
) -> io::Result<Reply> {
    if abort.load(std::sync::atomic::Ordering::Acquire) {
        return Err(io::ErrorKind::Interrupted.into());
    }
    if host.is_empty()
        || !host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-'))
        || port == 0
        || (!prefix.is_empty() && !prefix.starts_with('/'))
        || !prefix
            .bytes()
            .all(|b| b.is_ascii_graphic() && !matches!(b, b'?' | b'#' | b'\\'))
        || token.is_empty()
        || !token.bytes().all(|b| b.is_ascii_graphic())
    {
        return Err(invalid("invalid endpoint or token"));
    }
    let mode = match &request {
        Request::Start { mode, .. } | Request::Put { mode, .. } | Request::Finish { mode, .. } => {
            *mode
        }
    };
    if !matches!(mode, "personal" | "meeting") {
        return Err(invalid("invalid recording mode"));
    }
    let base = format!("{}/ingest/{mode}", prefix.trim_end_matches('/'));
    let finish_body;
    let (method, path, phase, content_type, json, length) = match request {
        Request::Start { metadata_json, .. } => (
            "POST",
            format!("{base}/start"),
            Phase::Start,
            "application/json",
            Some(metadata_json),
            metadata_json.len() as u64,
        ),
        Request::Put {
            id, offset, len, ..
        } if identifier(id) && len > 0 => {
            wav.seek(SeekFrom::Start(offset))?;
            (
                "PUT",
                format!("{base}/{id}?offset={offset}"),
                Phase::Put,
                "application/octet-stream",
                None,
                u64::from(len),
            )
        }
        Request::Finish { id, sha256, .. } if identifier(id) => {
            finish_body = upload_json::finish(sha256).map_err(|_| invalid("invalid digest"))?;
            (
                "POST",
                format!("{base}/{id}/finish"),
                Phase::Finish,
                "application/json",
                Some(finish_body.as_slice()),
                finish_body.len() as u64,
            )
        }
        _ => return Err(invalid("invalid upload request")),
    };
    write!(tls,"{method} {path} HTTP/1.0\r\nHost: {host}:{port}\r\nConnection: close\r\nAuthorization: Bearer {token}\r\nContent-Type: {content_type}\r\nContent-Length: {length}\r\n\r\n")?;
    if let Some(body) = json {
        tls.write_all(body)?;
    } else {
        // Keep the staging block off the ESP task stack, independently of the
        // negotiated upload chunk (which can be several MiB).
        let mut scratch = vec![0; 4096];
        let mut remaining = length;
        while remaining > 0 {
            if abort.load(std::sync::atomic::Ordering::Acquire) {
                return Err(io::ErrorKind::Interrupted.into());
            }
            let count = (remaining.min(scratch.len() as u64)) as usize;
            wav.read_exact(&mut scratch[..count])?;
            tls.write_all(&scratch[..count])?;
            remaining -= count as u64;
        }
    }
    tls.flush()?;
    read_reply(tls, phase)
}

fn read_reply(tls: &mut impl Read, phase: Phase) -> io::Result<Reply> {
    let mut buffer = Vec::with_capacity(512);
    let mut block = [0; 512];
    let (header_len, status, length) = loop {
        let previous = buffer.len();
        let count = tls.read(&mut block)?;
        if count == 0 {
            return Err(invalid("incomplete response headers"));
        }
        buffer.extend_from_slice(&block[..count]);
        if !buffer[previous.saturating_sub(3)..]
            .windows(4)
            .any(|window| window == b"\r\n\r\n")
        {
            if buffer.len() >= MAX_HEADER {
                return Err(invalid("response headers too large"));
            }
            continue;
        }
        let mut headers = [httparse::EMPTY_HEADER; 32];
        let mut response = httparse::Response::new(&mut headers);
        let httparse::Status::Complete(header_len) = response
            .parse(&buffer)
            .map_err(|_| invalid("invalid HTTP response"))?
        else {
            return Err(invalid("incomplete response headers"));
        };
        if header_len > MAX_HEADER {
            return Err(invalid("response headers too large"));
        }
        let mut length = None;
        for field in response.headers.iter() {
            if field.name.eq_ignore_ascii_case("Transfer-Encoding") {
                return Err(invalid("unexpected transfer encoding"));
            }
            if field.name.eq_ignore_ascii_case("Content-Length") {
                if length.is_some()
                    || field.value.is_empty()
                    || !field.value.iter().all(u8::is_ascii_digit)
                {
                    return Err(invalid("invalid response length"));
                }
                let size = std::str::from_utf8(field.value)
                    .ok()
                    .and_then(|s| s.parse::<usize>().ok())
                    .filter(|n| *n <= MAX_REPLY)
                    .ok_or_else(|| invalid("response body too large"))?;
                length = Some(size);
            }
        }
        break (
            header_len,
            response.code.ok_or_else(|| invalid("missing status"))?,
            length,
        );
    };
    let mut body = buffer.split_off(header_len);
    if let Some(size) = length {
        if body.len() > size {
            return Err(invalid("extra response data"));
        }
        let received = body.len();
        body.resize(size, 0);
        tls.read_exact(&mut body[received..])?;
    } else {
        tls.take((MAX_REPLY - body.len() + 1) as u64)
            .read_to_end(&mut body)?;
        if body.len() > MAX_REPLY {
            return Err(invalid("response body too large"));
        }
    }
    Ok(upload_json::response(phase, status, &body)
        .map(Reply::from)
        .unwrap_or(Reply::Invalid))
}
