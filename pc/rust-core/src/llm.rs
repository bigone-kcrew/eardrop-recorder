//! Experimental OpenAI-compatible summarization client. Callers decide what data to send.
use crate::merge::Utterance;
use reqwest::{
    blocking::Client,
    header::{HeaderMap, HeaderName, HeaderValue, AUTHORIZATION, CONTENT_TYPE},
    redirect::Policy,
};
use serde_json::{json, Map, Value};
use std::{fmt, io::Read, time::Duration};

pub const MAX_CHARS: usize = 60_000;
pub const MAX_RESPONSE_BYTES: u64 = 2 * 1024 * 1024;
const SYSTEM_PROMPT: &str = "당신은 회의록 작성 도우미입니다. 사용자가 주는 전사를 읽고 반드시 엄격한 JSON 객체 하나만 출력하세요. 키는 정확히 title(문자열), summary(문자열), decisions(문자열 배열), todos(문자열 배열) 네 개입니다. 한국어로 작성하고 JSON 외의 설명은 쓰지 마세요.";

pub struct Config<'a> {
    pub url: &'a str,
    pub key: &'a str,
    pub model: &'a str,
    pub timeout: Duration,
    pub header: Option<(&'a str, &'a str)>,
}
#[derive(Debug, PartialEq, Eq)]
pub struct LlmError(String);
impl fmt::Display for LlmError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for LlmError {}
fn error(s: &str) -> LlmError {
    LlmError(s.to_owned())
}
fn read_timed_out(e: &std::io::Error) -> bool {
    if e.kind() == std::io::ErrorKind::TimedOut {
        return true;
    }
    let mut source = e.get_ref().map(|v| v as &(dyn std::error::Error + 'static));
    while let Some(current) = source {
        if current
            .downcast_ref::<reqwest::Error>()
            .is_some_and(reqwest::Error::is_timeout)
            || current
                .downcast_ref::<std::io::Error>()
                .is_some_and(|e| e.kind() == std::io::ErrorKind::TimedOut)
        {
            return true;
        }
        source = current.source();
    }
    false
}

pub struct Preset {
    pub url: &'static str,
    pub model: &'static str,
    pub reasoning_low: bool,
}
impl Preset {
    pub fn extra(&self) -> Map<String, Value> {
        let mut result = Map::new();
        if self.reasoning_low {
            result.insert("reasoning_effort".into(), json!("low"));
        }
        result
    }
}
pub fn preset(provider: &str) -> Option<Preset> {
    match provider {
        "exaone" => Some(Preset {
            url: "https://api.exaone.ai/v1",
            model: "k-exaone_v2.5",
            reasoning_low: true,
        }),
        "openrouter" => Some(Preset {
            url: "https://openrouter.ai/api/v1",
            model: "openai/gpt-oss-120b",
            reasoning_low: false,
        }),
        "nim" => Some(Preset {
            url: "https://integrate.api.nvidia.com/v1",
            model: "nvidia/nemotron-3-ultra-550b-a55b",
            reasoning_low: false,
        }),
        "custom" => Some(Preset {
            url: "",
            model: "",
            reasoning_low: false,
        }),
        _ => None,
    }
}

pub fn validate_header(name: &str, value: &str) -> Result<(), LlmError> {
    if name.is_empty() && value.is_empty() {
        return Ok(());
    }
    let reserved = [
        "host",
        "content-length",
        "content-type",
        "transfer-encoding",
        "connection",
        "authorization",
    ];
    if name.is_empty()
        || name.len() > 64
        || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        || reserved.iter().any(|r| name.eq_ignore_ascii_case(r))
    {
        return Err(error("추가 헤더 이름은 영문·숫자·- 만 쓸 수 있고, Host·Authorization 같은 기본 헤더는 쓸 수 없습니다."));
    }
    if value.chars().count() > 4096 || value.chars().any(|c| matches!(c, '\r' | '\n' | '\0')) {
        return Err(error(
            "추가 헤더 값에 줄바꿈을 넣을 수 없고 4096자 이하여야 합니다.",
        ));
    }
    Ok(())
}
fn timestamp(sec: f64) -> String {
    let s = sec.max(0.0) as u64;
    format!("{:02}:{:02}", s / 60, s % 60)
}
fn transcript(utts: &[Utterance]) -> (String, bool) {
    let text = utts
        .iter()
        .map(|u| {
            format!(
                "[{}] {}: {}",
                timestamp(u.start),
                u.speaker
                    .map(|s| format!("화자 {s}"))
                    .unwrap_or_else(|| "화자 미상".into()),
                u.text
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    let n = text.chars().count();
    if n <= MAX_CHARS {
        return (text, false);
    }
    let head: String = text.chars().take(MAX_CHARS / 2).collect();
    let tail: String = text.chars().skip(n - MAX_CHARS / 2).collect();
    (format!("{head}\n...(중간 생략)...\n{tail}"), true)
}
pub fn build_body(
    model: &str,
    utts: &[Utterance],
    mode: &str,
    style: &str,
    extra: &Map<String, Value>,
) -> Value {
    let (text, truncated) = transcript(utts);
    let mut user = "다음은 회의 전사입니다.".to_string();
    if truncated {
        user.push_str(" (길이 제한으로 중간 부분이 생략되었습니다.)");
    }
    user.push_str("\n\n");
    user.push_str(&text);
    let prompt = if mode == "personal" {
        let kind = if style == "lecture" {
            "강연 기록"
        } else {
            "음성 메모"
        };
        format!("당신은 {kind} 정리 도우미입니다. 전사를 시간 흐름과 문맥에 맞게 정리하세요. 반드시 JSON 객체만 답하세요: title(제목 문자열), summary(요약 문자열), decisions(핵심 포인트 문자열 배열), todos(할 일 문자열 배열). 회의 참석자나 합의·결정 사항을 만들어 내지 마세요. 내용에 없는 할 일은 빈 배열로 쓰세요.")
    } else {
        SYSTEM_PROMPT.to_owned()
    };
    let mut body = extra.clone();
    body.insert("model".into(), json!(model));
    body.insert("temperature".into(), json!(0.2));
    body.insert(
        "messages".into(),
        json!([{"role":"system","content":prompt},{"role":"user","content":user}]),
    );
    Value::Object(body)
}
fn remove_think(input: &str) -> String {
    let mut remaining = input;
    let mut output = String::new();
    loop {
        let lower = remaining.to_ascii_lowercase();
        let start = match lower.find("<think>") {
            Some(n) => n,
            None => {
                output.push_str(remaining);
                break;
            }
        };
        let end = match lower[start + 7..].find("</think>") {
            Some(n) => start + 7 + n + 8,
            None => {
                output.push_str(remaining);
                break;
            }
        };
        output.push_str(&remaining[..start]);
        remaining = &remaining[end..];
    }
    output
}
pub fn parse_summary(content: &str) -> Result<Value, LlmError> {
    let text = remove_think(content);
    for (pos, ch) in text.char_indices() {
        if ch != '{' {
            continue;
        }
        let value = serde_json::Deserializer::from_str(&text[pos..])
            .into_iter::<Value>()
            .next();
        let obj = match value {
            Some(Ok(Value::Object(o))) => o,
            _ => continue,
        };
        if !["title", "summary", "decisions", "todos"]
            .iter()
            .any(|k| obj.contains_key(*k))
        {
            continue;
        }
        let valid = obj.get("title").and_then(Value::as_str).is_some()
            && obj.get("summary").and_then(Value::as_str).is_some()
            && ["decisions", "todos"].iter().all(|k| {
                obj.get(*k)
                    .and_then(Value::as_array)
                    .is_some_and(|a| a.iter().all(Value::is_string))
            });
        if !valid {
            return Err(error("LLM 응답의 항목 형식이 올바르지 않습니다."));
        }
        let mut result = Map::new();
        for key in ["title", "summary", "decisions", "todos"] {
            result.insert(key.into(), obj[key].clone());
        }
        return Ok(Value::Object(result));
    }
    Err(error("LLM 응답이 JSON 형식이 아닙니다. 모델이 JSON으로 답하도록 지원하는지, 모델 이름이 맞는지 확인하세요."))
}
fn post(config: &Config<'_>, body: &Value) -> Result<String, LlmError> {
    let base = config.url.trim().trim_end_matches('/');
    let mut url = reqwest::Url::parse(base)
        .map_err(|_| error("주소는 http:// 또는 https:// 로 시작해야 합니다."))?;
    if url.scheme() != "http" && url.scheme() != "https" {
        return Err(error("주소는 http:// 또는 https:// 로 시작해야 합니다."));
    }
    // Preserve the Python contract: append the endpoint to the supplied base URL.
    url = reqwest::Url::parse(&format!("{base}/chat/completions"))
        .map_err(|_| error("주소가 올바르지 않습니다."))?;
    let mut headers = HeaderMap::new();
    headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
    if let Some((name, value)) = config.header {
        validate_header(name, value)?;
        if !name.is_empty() {
            let name = HeaderName::from_bytes(name.as_bytes())
                .map_err(|_| error("추가 헤더 이름이 올바르지 않습니다."))?;
            let value = HeaderValue::from_str(value)
                .map_err(|_| error("추가 헤더 값이 올바르지 않습니다."))?;
            headers.insert(name, value);
        }
    }
    if !config.key.is_empty() {
        let value = HeaderValue::from_str(&format!("Bearer {}", config.key))
            .map_err(|_| error("키가 올바르지 않습니다."))?;
        headers.insert(AUTHORIZATION, value);
    }
    let client = Client::builder()
        .timeout(config.timeout)
        .redirect(Policy::none())
        .build()
        .map_err(|_| error("LLM 연결을 준비하지 못했습니다."))?;
    let mut response = client
        .post(url)
        .headers(headers)
        .json(body)
        .send()
        .map_err(|e| {
            if e.is_timeout() {
                error("LLM 서버가 제한 시간 안에 답하지 않았습니다.")
            } else {
                error("LLM 서버에 연결하지 못했습니다.")
            }
        })?;
    let status = response.status().as_u16();
    if (300..400).contains(&status) {
        return Err(error(
            "서버가 다른 주소로 이동시켰습니다. 주소를 확인하세요.",
        ));
    }
    if status == 401 || status == 403 {
        return Err(LlmError(format!(
            "키가 올바르지 않거나 권한이 없습니다(HTTP {status})."
        )));
    }
    if status == 404 {
        return Err(error("주소나 모델 이름을 찾을 수 없습니다(HTTP 404)."));
    }
    if !(200..300).contains(&status) {
        return Err(LlmError(format!(
            "LLM 서버가 오류를 반환했습니다(HTTP {status})."
        )));
    }
    let mut bytes = Vec::new();
    (&mut response)
        .take(MAX_RESPONSE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| {
            if read_timed_out(&e) {
                error("LLM 서버가 제한 시간 안에 답하지 않았습니다.")
            } else {
                error("LLM 서버에 연결하지 못했거나 연결이 끊겼습니다.")
            }
        })?;
    if bytes.len() as u64 > MAX_RESPONSE_BYTES {
        return Err(error("LLM 응답이 너무 큽니다. 주소와 모델을 확인하세요."));
    }
    let payload: Value =
        serde_json::from_slice(&bytes).map_err(|_| error("LLM 응답을 해석하지 못했습니다."))?;
    match payload
        .get("choices")
        .and_then(Value::as_array)
        .and_then(|a| a.first())
        .and_then(|v| v.get("message"))
        .and_then(|v| v.get("content"))
    {
        Some(Value::String(s)) => Ok(s.clone()),
        Some(Value::Null) => Ok(String::new()),
        _ => Err(error("LLM 응답을 해석하지 못했습니다.")),
    }
}
pub fn summarize(
    config: &Config<'_>,
    utts: &[Utterance],
    mode: &str,
    style: &str,
    extra: &Map<String, Value>,
) -> Result<Value, LlmError> {
    let content = post(config, &build_body(config.model, utts, mode, style, extra))?;
    parse_summary(&content)
}
/// Probe with a short synthetic message; like the existing app, limit this call to 60 seconds.
pub fn test_connection(config: &Config<'_>, extra: &Map<String, Value>) -> Result<(), LlmError> {
    if config.url.trim().is_empty() {
        return Err(error("주소를 먼저 넣어 주세요."));
    }
    let mut body = extra.clone();
    body.insert("model".into(), json!(config.model));
    body.insert(
        "messages".into(),
        json!([{"role":"user","content":"연결 시험입니다. OK 라고만 답하세요."}]),
    );
    let probe = Config {
        url: config.url,
        key: config.key,
        model: config.model,
        timeout: config.timeout.min(Duration::from_secs(60)),
        header: config.header,
    };
    post(&probe, &Value::Object(body)).map(|_| ())
}
