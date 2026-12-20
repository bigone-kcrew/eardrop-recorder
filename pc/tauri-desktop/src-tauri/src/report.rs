use base64::{engine::general_purpose::STANDARD, write::EncoderWriter};
use serde_json::{json, Value};
use std::{collections::BTreeMap, fmt::Write, fs::File, io::{self, Read, Seek, SeekFrom, Write as IoWrite}, path::Path};
use tauri::http::{header, Method, Request, Response, StatusCode};

const CSS: &str = include_str!("../report/minutes.css");
const JS: &str = include_str!("../report/minutes.js");

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
        .replace('"', "&quot;").replace('\'', "&#39;")
}

fn clock(seconds: f64) -> String {
    let seconds = seconds as u64;
    if seconds >= 3600 {
        format!("{}:{:02}:{:02}", seconds / 3600, seconds / 60 % 60, seconds % 60)
    } else {
        format!("{}:{:02}", seconds / 60, seconds % 60)
    }
}

fn array(value: &Value) -> &[Value] {
    value.as_array().map(Vec::as_slice).unwrap_or_default()
}

pub fn validate_document(document: &Value) -> Result<(), String> {
    eardrop_compat::minutes::Minutes::from_json(document)
        .map(|_| ()).map_err(str::to_owned)
}

pub fn render(result: &Value, audio: Option<&str>, embedded: bool) -> String {
    let audio_src = audio.map(|src| format!(" src=\"{}\"", escape(src))).unwrap_or_default();
    let checked = if audio.is_some() { " checked" } else { "" };
    let picker_open = if audio.is_some() { "" } else { " open" };
    let in_app = if embedded { " data-in-app" } else { "" };
    let save_button = if embedded {
        r#"<button id="save-document" class="primary" type="button">편집 저장</button>"#
    } else {
        r#"<button id="save-edited" type="button">수정본 HTML 저장</button>"#
    };
    let title = escape(result["title"].as_str().unwrap_or("음성 기록"));
    let personal = result["mode"] != "meeting";
    let kind = if !personal { "회의" } else if result["personal_style"] == "lecture" { "강연" } else { "음성 메모" };
    let hidden = if personal { " hidden" } else { "" };
    let info_label = if personal { "기록 정보" } else { "회의 정보" };
    let start_iso = result["start_iso"].as_str().unwrap_or_default();
    let date = escape(if start_iso.is_empty() { "미상" } else { start_iso });
    let duration = clock(result["duration_s"].as_f64().unwrap_or_default());
    let utterances = array(&result["utterances"]);
    let speakers: BTreeMap<_, _> = utterances.iter().filter_map(|u| {
        let id = u["speaker"].as_i64()?;
        let name = result["speaker_names"][id.to_string()].as_str().map(str::to_owned)
            .unwrap_or_else(|| format!("화자 {id}"));
        Some((id, name))
    }).collect();
    let mut markers: Vec<_> = array(&result["markers"]).iter().filter_map(Value::as_f64)
        .filter(|t| *t >= 0.0).collect();
    markers.sort_by(f64::total_cmp);

    let mut html = format!(r#"<!doctype html><html lang="ko"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1"><title>{title}</title>
<style>{CSS}</style></head><body{}{in_app}><main class="wrap"><header class="card head">
<h1 id="title-text" data-base="{title}">{title}</h1><dl class="facts">
<div><dt>날짜</dt><dd>{date}</dd></div><div><dt>길이</dt><dd>{duration}</dd></div>
<div><dt>구분</dt><dd>{kind}</dd></div></dl>"#, if personal { r#" class="personal""# } else { "" });
    if !personal && !speakers.is_empty() {
        html.push_str(r#"<div class="people"><span class="lbl">화자</span>"#);
        for (id, name) in &speakers {
            let _ = write!(html, r#"<span class="chip sp-{}"><i class="dot"></i><span class="who" data-sp="{id}">{}</span></span>"#, ((id.rem_euclid(8) + 7) % 8 + 1), escape(name));
        }
        html.push_str("</div>");
    }
    if !markers.is_empty() {
        html.push_str(r#"<div class="people"><span class="lbl">★ 표시</span>"#);
        for (index, &time) in markers.iter().enumerate() {
            let _ = write!(html, r##"<a class="chip star" href="#mk-{index}">★ {}</a>"##, clock(time));
        }
        html.push_str("</div>");
    }
    let _ = write!(html, r#"<section id="info" class="info"><div class="info-head"><h2>{info_label}</h2>
<button id="info-toggle" type="button" aria-controls="info-edit" aria-expanded="false">{info_label} 수정</button></div>
<dl id="info-view" class="info-view"><div data-k="location" hidden><dt>장소</dt><dd></dd></div>
<div data-k="attendees" hidden><dt>참석자</dt><dd></dd></div><div data-k="memo" hidden><dt>메모</dt><dd></dd></div></dl>
<p id="info-empty" class="none">입력된 정보가 없습니다.</p>
<div id="info-edit" class="info-edit"><label>제목<input id="info-title" maxlength="200"></label>
<label>장소<input id="info-location" maxlength="200"></label>
<label class="wide"{hidden}>참석자<textarea id="info-attendees" maxlength="1000"></textarea></label>
<label class="wide">메모<textarea id="info-memo" maxlength="5000"></textarea></label></div></section>
<audio id="player" controls preload="metadata"{audio_src}></audio>
<label class="click-play"><input type="checkbox" id="click-play"{checked}> 발언을 눌러 해당 구간 재생</label>
<details id="audio-picker"{picker_open}><summary>원본 녹음 파일 선택</summary>
<input id="audio-source" aria-label="원본 녹음" type="file" accept="audio/*,.wav,.m4a"></details></header>"#);

    if result["summary"].is_object() {
        let summary = &result["summary"];
        let _ = write!(html, r#"<section class="grid"><div class="card sum"><h2>요약</h2><p>{}</p></div>"#,
            escape(summary["summary"].as_str().unwrap_or_default()));
        for (field, heading) in [("decisions", if personal { "핵심 포인트" } else { "결정 사항" }), ("todos", "할 일")] {
            let _ = write!(html, r#"<div class="card"><h2>{heading}</h2><ul class="list">"#);
            for item in array(&summary[field]).iter().filter_map(Value::as_str) {
                let _ = write!(html, "<li>{}</li>", escape(item));
            }
            html.push_str("</ul></div>");
        }
        html.push_str("</section>");
    }

    let _ = write!(html, r#"<section class="card tx"><h2>전체 전사</h2><div class="toolbar">
<input id="q" type="search" placeholder="검색" aria-label="발언 검색">
<button id="view-toggle" type="button"{hidden}>표로 보기</button><button id="select-all" type="button">모두 선택</button>
<button id="clear-sel" type="button">선택 해제</button><span id="sel-count" aria-live="polite">0개 선택</span>
<select id="move-to" aria-label="옮길 화자"{hidden}><option value="new">새 화자</option></select>
<button id="move-btn" class="primary" type="button"{hidden}>화자 옮기기</button>
<button id="copy-md" type="button">마크다운 복사</button>{save_button}
<button id="revert" type="button">되돌리기</button></div>
<div id="groups" class="groups"{hidden}><button id="group-add" type="button">소속 추가</button><ol id="group-list" class="group-list"></ol></div>
<div id="legend" class="legend"{hidden}></div><div id="transcript" class="transcript">"#);
    let mut markers = markers.into_iter().enumerate().peekable();
    for (index, turn) in utterances.iter().enumerate() {
        let start = turn["start"].as_f64().unwrap_or_default().max(0.);
        let end = turn["end"].as_f64().unwrap_or(start).max(start);
        while markers.peek().is_some_and(|(_, time)| *time <= start || *time < end) {
            let (marker, time) = markers.next().unwrap();
            write_marker(&mut html, marker, time);
        }
        let speaker = turn["speaker"].as_i64().filter(|_| !personal);
        let sp = speaker.map(|n| n.to_string()).unwrap_or_default();
        let speaker_name = speaker.and_then(|n| speakers.get(&n)).map(String::as_str).unwrap_or("(화자 없음)");
        let text = escape(turn["text"].as_str().unwrap_or_default());
        let clock_tip = eardrop_compat::minutes::utterance_clock(start_iso, start)
            .map(|time| format!(r#" title="실제 시각 {time}""#)).unwrap_or_default();
        let _ = write!(html, r#"<div class="bubble{}" data-i="{index}" data-sp="{sp}" data-t="{start}" data-end="{end}">
<input type="checkbox" class="sel" aria-label="발언 선택"><div class="body"><div class="meta">"#,
            if personal { " paragraph" } else { "" });
        if !personal {
            let _ = write!(html, r#"<span class="who" data-sp="{sp}">{}</span>"#, escape(speaker_name));
        }
        let _ = write!(html, r#"<button type="button" class="time" data-t="{start}"{clock_tip}>{}</button></div>
<p class="text"{}>{text}</p></div></div>"#, clock(start), if personal { r#" contenteditable="true" role="textbox" aria-label="전사 교정""# } else { "" });
    }
    for (index, time) in markers { write_marker(&mut html, index, time); }
    if utterances.is_empty() { html.push_str(r#"<p class="none">전사 내용이 없습니다.</p>"#); }
    let state = json!({
        "mode":if personal {"personal"} else {"meeting"}, "personal_style":result["personal_style"],
        "speakers":speakers.keys().collect::<Vec<_>>(),
        "base":speakers.keys().map(|id| (*id, format!("화자 {id}"))).collect::<BTreeMap<_, _>>(),
        "names":result["speaker_names"], "moves":{}, "info":result["info"], "groups":result["groups"], "roles":result["roles"], "texts":{}
    }).to_string().replace('<', "\\u003c").replace('>', "\\u003e").replace('&', "\\u0026");
    let _ = write!(html, r#"</div></section><div id="toast" role="status" hidden></div></main>
<script type="application/json" id="eardrop-state">{state}</script><script>{JS}</script></body></html>"#);
    html
}

pub fn export_bundle(output: &Path, token: &str, document: &Value, audio: Option<&Path>) -> io::Result<()> {
    use eardrop_compat::minutes::{Minutes, render_csv, render_md};
    let data = Minutes::from_json(document).map_err(io::Error::other)?;
    let name = document["title"].as_str().unwrap_or("음성 기록");
    let safe_title: String = name.chars().map(|ch| if ch.is_alphanumeric() || matches!(ch, '-' | '_' | ' ') {
        ch
    } else { '_' }).take(36).collect();
    let prefix = format!("{}-{}-", safe_title.trim(), &token[..8]);
    let bundle = tempfile::Builder::new().prefix(&prefix).rand_bytes(8).tempdir_in(output)?;
    let dir = bundle.path();
    export(&dir.join("minutes.html"), document, audio)?;
    std::fs::write(dir.join("minutes.md"), render_md(&data))?;
    std::fs::write(dir.join("transcript.csv"), format!("\u{feff}{}", render_csv(&data)))?;
    std::fs::write(dir.join("transcript.json"), serde_json::to_vec_pretty(document)?)?;
    bundle.keep();
    Ok(())
}

pub fn export(path: &Path, document: &Value, audio: Option<&Path>) -> io::Result<bool> {
    use eardrop_native_prototype::local_preview::write_new;
    let Some(audio) = audio else {
        write_new(path, render(document, None, false).as_bytes())?;
        return Ok(false);
    };
    let directory = path.parent().filter(|dir| !dir.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let suffix = if audio_type(audio) == "audio/mp4" { ".m4a" } else { ".wav" };
    let mut output = tempfile::Builder::new().prefix("eardrop-audio-").suffix(suffix).rand_bytes(12)
        .tempfile_in(directory)?;
    io::copy(&mut File::open(audio)?, output.as_file_mut())?;
    output.as_file().sync_all()?;
    let (_, audio_path) = output.keep().map_err(|error| error.error)?;
    let name = audio_path.file_name().expect("generated audio filename").to_string_lossy();
    if let Err(error) = write_new(path, render(document, Some(&name), false).as_bytes()) {
        let _ = std::fs::remove_file(&audio_path);
        return Err(error);
    }
    Ok(true)
}

pub fn export_embedded(path: &Path, document: &Value, audio: Option<&Path>) -> io::Result<bool> {
    let Some(audio) = audio else { return export(path, document, None); };
    let directory = path.parent().filter(|dir| !dir.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let source = File::open(audio)?;
    // Large data URLs can exhaust memory when the browser loads the document.
    if source.metadata()?.len() > 128 * 1024 * 1024 {
        return Err(io::Error::other("원본 음성이 128 MiB를 넘습니다. ‘음성을 별도 파일로 저장’을 선택하세요."));
    }
    let mut source = io::BufReader::new(source);
    let mut output = tempfile::NamedTempFile::new_in(directory)?;
    let html = render(document, Some("data:EAR_AUDIO"), false);
    let slot = r#"<audio id="player" controls preload="metadata" src="data:EAR_AUDIO"#;
    let (before, after) = html.split_once(slot)
        .ok_or_else(|| io::Error::other("HTML 음성 위치를 찾지 못했습니다."))?;
    {
        let mut writer = io::BufWriter::new(output.as_file_mut());
        writer.write_all(before.as_bytes())?;
        write!(writer, r#"<audio id="player" controls preload="metadata" src="data:{};base64,"#, audio_type(audio))?;
        {
            let mut encoder = EncoderWriter::new(&mut writer, &STANDARD);
            io::copy(&mut source, &mut encoder)?;
            encoder.finish()?;
        }
        writer.write_all(after.as_bytes())?;
        writer.flush()?;
    }
    output.as_file().sync_all()?;
    output.persist_noclobber(path).map_err(|error| error.error)?;
    Ok(true)
}

fn audio_type(path: &Path) -> &'static str {
    match path.extension().and_then(|ext| ext.to_str()) {
        Some(ext) if ext.eq_ignore_ascii_case("m4a") => "audio/mp4",
        _ => "audio/wav",
    }
}

pub fn respond(app: &tauri::AppHandle, request: Request<Vec<u8>>) -> Response<Vec<u8>> {
    let path = request.uri().path().strip_prefix('/').unwrap_or_default();
    let (token, audio) = path.strip_suffix("/audio").map_or((path, false), |token| (token, true));
    let response = Response::builder().header(header::CACHE_CONTROL, "no-store");
    if request.method() != Method::GET && !(audio && request.method() == Method::HEAD) {
        return response.status(StatusCode::METHOD_NOT_ALLOWED).body(Vec::new()).unwrap();
    }
    if let Ok(document) = super::library::preview_document(token) {
        let source = super::library::document_audio(app, token).ok().flatten();
        if audio {
            if let Some(path) = source {
                if let Ok(result) = respond_audio(&path, &request) {
                    return result;
                }
            }
        } else {
            let base = super::library::REPORT_ORIGIN;
            let url = source.map(|_| format!("{base}/{token}/audio"));
            return response
                .header(header::CONTENT_TYPE, "text/html; charset=utf-8")
                .header(header::CONTENT_SECURITY_POLICY, format!(
                    "default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; media-src blob: {base}; img-src data:"
                ))
                .body(render(&document, url.as_deref(), true).into_bytes()).unwrap();
        }
    }
    response.status(StatusCode::NOT_FOUND).header(header::CONTENT_TYPE, "text/plain; charset=utf-8")
        .body("전사 결과 또는 원본 녹음을 열 수 없습니다.".as_bytes().to_vec()).unwrap()
}

fn audio_range(range: &str, size: u64) -> Option<(u64, u64)> {
    let (start, end) = range.strip_prefix("bytes=")?.split_once('-')?;
    let last = size.checked_sub(1)?;
    if start.is_empty() {
        let count = end.parse::<u64>().ok()?.min(size);
        return (count > 0).then(|| (size - count, last));
    }
    let start = start.parse::<u64>().ok()?;
    let end = if end.is_empty() { last } else { end.parse::<u64>().ok()?.min(last) };
    (start <= end).then_some((start, end))
}

fn respond_audio(path: &Path, request: &Request<Vec<u8>>) -> io::Result<Response<Vec<u8>>> {
    let mut file = File::open(path)?;
    let size = file.metadata()?.len();
    let mut response = Response::builder()
        .header(header::CONTENT_TYPE, audio_type(path))
        .header(header::ACCEPT_RANGES, "bytes")
        .header(header::CACHE_CONTROL, "no-store");
    let (start, length) = if let Some(range) = request.headers().get(header::RANGE) {
        let Some((start, end)) = range.to_str().ok().and_then(|value| audio_range(value, size)) else {
            return Ok(response.status(StatusCode::RANGE_NOT_SATISFIABLE)
                .header(header::CONTENT_RANGE, format!("bytes */{size}")).body(Vec::new()).unwrap());
        };
        let end = end.min(start.saturating_add(1024 * 1024 - 1));
        response = response.status(StatusCode::PARTIAL_CONTENT)
            .header(header::CONTENT_RANGE, format!("bytes {start}-{end}/{size}"));
        (start, end - start + 1)
    } else {
        (0, size)
    };
    let mut bytes = Vec::new();
    if request.method() != Method::HEAD {
        file.seek(SeekFrom::Start(start))?;
        file.take(length).read_to_end(&mut bytes)?;
        if bytes.len() as u64 != length { return Err(io::ErrorKind::UnexpectedEof.into()); }
    }
    Ok(response.header(header::CONTENT_LENGTH, length.to_string()).body(bytes).unwrap())
}

fn write_marker(html: &mut String, index: usize, time: f64) {
    let _ = write!(html, r#"<div class="marker" id="mk-{index}" data-t="{time}"><button type="button" class="mtime" data-t="{time}">★ {}</button></div>"#, clock(time));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_browser_audio_ranges() {
        assert_eq!(audio_range("bytes=0-", 100), Some((0, 99)));
        assert_eq!(audio_range("bytes=20-999", 100), Some((20, 99)));
        assert_eq!(audio_range("bytes=-10", 100), Some((90, 99)));
        assert_eq!(audio_range("bytes=100-", 100), None);
        assert_eq!(audio_range("bytes=0-", 0), None);
        assert_eq!(audio_range("bytes=0-4,9-11", 100), None);
    }

    #[test]
    fn exports_audio_beside_the_linked_html() {
        let input = tempfile::tempdir().unwrap();
        let output = tempfile::tempdir().unwrap();
        let source = input.path().join("source.M4A");
        let html = output.path().join("회의.html");
        std::fs::write(&source, b"audio").unwrap();
        assert!(export(&html, &json!({"mode":"meeting"}), Some(&source)).unwrap());
        let text = std::fs::read_to_string(&html).unwrap();
        let audio = text.split_once(r#"<audio id="player" controls preload="metadata" src=""#)
            .unwrap().1.split('"').next().unwrap();
        assert!(audio.starts_with("eardrop-audio-") && audio.ends_with(".m4a"));
        assert_eq!(std::fs::read(output.path().join(audio)).unwrap(), b"audio");
        assert!(export(&html, &json!({}), Some(&source)).is_err());
        assert_eq!(std::fs::read_dir(output.path()).unwrap().count(), 2);
    }

    #[test]
    fn embeds_the_original_wav_and_m4a_without_a_sidecar() {
        let input = tempfile::tempdir().unwrap();
        let output = tempfile::tempdir().unwrap();
        let data: Vec<u8> = (0..16387).map(|n| (n % 251) as u8).collect();
        for (extension, mime) in [("wav", "audio/wav"), ("M4A", "audio/mp4")] {
            let source = input.path().join(format!("source.{extension}"));
            let html = output.path().join(format!("{extension}.html"));
            std::fs::write(&source, &data).unwrap();
            assert!(export_embedded(&html, &json!({"title": "data:EAR_AUDIO"}), Some(&source)).unwrap());
            let rendered = std::fs::read_to_string(&html).unwrap();
            let prefix = format!(r#"src="data:{mime};base64,"#);
            let encoded = rendered.split_once(&prefix).unwrap().1.split('"').next().unwrap();
            use base64::Engine;
            assert_eq!(STANDARD.decode(encoded).unwrap(), data);
            assert!(export_embedded(&html, &json!({}), Some(&source)).is_err());
        }
        let no_audio = output.path().join("no-audio.html");
        assert!(!export_embedded(&no_audio, &json!({}), None).unwrap());
        assert_eq!(std::fs::read_dir(output.path()).unwrap().count(), 3);
    }

    #[test]
    fn renders_editable_minutes_and_keeps_recording_metadata() {
        let html = render(&json!({
            "title":"<img>", "mode":"meeting", "markers":[2.0],
            "summary":{"summary":"요약 예시","decisions":["결정 예시"],"todos":["할 일 예시"]},
            "speaker_names":{"1":"</script>"},
            "utterances":[{"start":1.0,"end":3.0,"speaker":1,"text":"<script>&"}]
        }), Some("audio.wav"), false);
        for value in ["id=\"info-toggle\"", "id=\"group-add\"", "id=\"mk-0\"", "결정 예시", "data-end=\"3\"", "src=\"audio.wav\"", "id=\"click-play\" checked", "&lt;script&gt;&amp;", "\\u003c/script\\u003e"] {
            assert!(html.contains(value), "{value}");
        }
        assert_eq!(html.matches("<script>").count(), 1);
        assert!(!html.contains("<img>"));
    }
}
