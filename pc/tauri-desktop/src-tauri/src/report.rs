use serde_json::Value;
use std::fmt::Write;

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
        .replace('"', "&quot;").replace('\'', "&#39;")
}

pub fn render(result: &Value) -> String {
    let title = escape(result["title"].as_str().unwrap_or("음성 기록"));
    let mut html = format!(r#"<!doctype html><html lang="ko"><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{title}</title><style>
:root{{color-scheme:light dark;--line:#d4d4d8;--card:#f4f4f5;--accent:#1e40af}}
@media(prefers-color-scheme:dark){{:root{{--line:#3f3f46;--card:#27272a;--accent:#93c5fd}}}}
body{{max-width:50rem;margin:2.5rem auto;padding:0 1rem;font:16px/1.65 system-ui,sans-serif}}
header{{border-bottom:1px solid var(--line);margin-bottom:1.5rem}}
article{{max-width:85%;margin:.7rem 0;padding:.65rem .9rem;border-radius:.8rem;background:var(--card);overflow-wrap:anywhere}}
article.right{{margin-left:auto}}small{{color:var(--accent);font-variant-numeric:tabular-nums}}p{{margin:.25rem 0;white-space:pre-wrap}}
</style><body><header><h1>{title}</h1></header><main aria-label="전체 전사">"#);
    for turns in result["utterances"].as_array().into_iter().flatten() {
        let text = escape(turns["text"].as_str().unwrap_or_default());
        let speaker = turns["speaker"].as_i64();
        let side = if speaker.is_some_and(|n| n.rem_euclid(2) == 1) { "right" } else { "" };
        let seconds = turns["start"].as_f64().unwrap_or(0.).max(0.) as u64;
        let name = speaker.map(|n| format!(" · 화자 {n}")).unwrap_or_default();
        let _ = write!(html, "<article class=\"{side}\"><small>{:02}:{:02}{name}</small><p>{text}</p></article>", seconds / 60, seconds % 60);
    }
    html.push_str("</main></body></html>\n");
    html
}

#[cfg(test)]
mod tests {
    #[test]
    fn escapes_titles_and_turns_and_labels_speakers() {
        let html = super::render(&serde_json::json!({
            "title": "<img>", "utterances": [{"start": 71.5, "speaker": 1, "text": "<script>&"}]
        }));
        assert!(html.contains("01:11 · 화자 1"));
        assert!(html.contains("class=\"right\""));
        assert!(html.contains("&lt;img&gt;") && html.contains("&lt;script&gt;&amp;"));
        assert!(!html.contains("<script>") && !html.contains("<img>"));
    }
}
