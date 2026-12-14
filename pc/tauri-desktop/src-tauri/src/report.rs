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
button{{font:inherit;cursor:pointer}}label{{display:block;margin-bottom:.5rem}}audio{{display:block;width:100%;max-width:28rem}}
body{{max-width:50rem;margin:2.5rem auto;padding:0 1rem;font:16px/1.65 system-ui,sans-serif}}
header{{border-bottom:1px solid var(--line);margin-bottom:1.5rem}}
article{{max-width:85%;margin:.7rem 0;padding:.65rem .9rem;border-radius:.8rem;background:var(--card);overflow-wrap:anywhere}}
article.right{{margin-left:auto}}small{{color:var(--accent);font-variant-numeric:tabular-nums}}p{{margin:.25rem 0;white-space:pre-wrap}}
</style><body><header><h1>{title}</h1>
<label>원본 녹음을 선택하면 발언 시점부터 들을 수 있습니다. <input id="source" type="file" accept="audio/*,.m4a,.wav"></label>
<audio id="audio" controls></audio></header><main aria-label="전체 전사">"#);
    for turns in result["utterances"].as_array().into_iter().flatten() {
        let text = escape(turns["text"].as_str().unwrap_or_default());
        let speaker = turns["speaker"].as_i64();
        let side = if speaker.is_some_and(|n| n.rem_euclid(2) == 1) { "right" } else { "" };
        let start = turns["start"].as_f64().unwrap_or(0.).max(0.);
        let seconds = start as u64;
        let name = speaker.map(|n| format!(" · 화자 {n}")).unwrap_or_default();
        let _ = write!(html, "<article class=\"{side}\"><small><button type=\"button\" disabled data-start=\"{start}\">{:02}:{:02}</button>{name}</small><p>{text}</p></article>", seconds / 60, seconds % 60);
    }
    html.push_str(r#"</main><script>
const audio = document.querySelector('#audio');
const buttons = document.querySelectorAll('[data-start]');
let source;
document.querySelector('#source').addEventListener('change', event => {
  const file = event.target.files[0];
  if (source) URL.revokeObjectURL(source);
  source = file ? URL.createObjectURL(file) : undefined;
  if (source) audio.src = source;
  else { audio.removeAttribute('src'); audio.load(); }
  buttons.forEach(button => { button.disabled = !source; });
});
buttons.forEach(button => button.addEventListener('click', () => {
  audio.currentTime = Number(button.dataset.start);
  audio.play().catch(() => {});
}));
</script></body></html>
"#);
    html
}

#[cfg(test)]
mod tests {
    #[test]
    fn escapes_titles_and_turns_and_labels_speakers() {
        let html = super::render(&serde_json::json!({
            "title": "<img>", "utterances": [{"start": 71.5, "speaker": 1, "text": "<script>&"}]
        }));
        assert!(html.contains("data-start=\"71.5\">01:11</button> · 화자 1"));
        assert!(html.contains("class=\"right\""));
        assert!(html.contains("&lt;img&gt;") && html.contains("&lt;script&gt;&amp;"));
        assert_eq!(html.matches("<script>").count(), 1);
        assert!(!html.contains("<img>"));
    }
}
