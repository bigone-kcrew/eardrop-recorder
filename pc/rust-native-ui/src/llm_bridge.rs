//! Only explicit user actions can authorize requests. This type is not Debug.
use crate::{settings::Settings, state::Provider};
use eardrop_compat::{llm, merge::Utterance};
use serde_json::{Map, Value};
use std::time::Duration;

pub struct Connection {
    url: String,
    key: String,
    model: String,
    timeout: Duration,
    header_name: String,
    header_value: String,
    memo_style: String,
    extra: Map<String, Value>,
}

impl Connection {
    pub fn from_settings(settings: &Settings) -> Self {
        let provider = match settings.draft.provider {
            Provider::Custom => "custom", Provider::Exaone => "exaone",
            Provider::Nim => "nim", Provider::OpenRouter => "openrouter",
        };
        Self {
            url: settings.draft.url.clone(), key: settings.draft.key.clone(),
            model: settings.draft.model.clone(), timeout: Duration::from_secs(settings.llm_timeout.into()),
            header_name: settings.header_name.clone(), header_value: settings.header_value.clone(),
            memo_style: settings.memo_style.clone(),
            extra: llm::preset(provider).map(|p| p.extra()).unwrap_or_default(),
        }
    }

    fn config(&self) -> llm::Config<'_> {
        llm::Config { url: &self.url, key: &self.key, model: &self.model, timeout: self.timeout,
            header: Some((&self.header_name, &self.header_value)) }
    }

    /// Display only the destination origin, never credentials, path, or query.
    pub fn destination(&self) -> Result<String, String> {
        let url = url::Url::parse(&self.url).map_err(|_| "서버 주소가 올바르지 않습니다.".to_string())?;
        if !["http", "https"].contains(&url.scheme()) { return Err("서버 주소는 HTTP 또는 HTTPS여야 합니다.".into()); }
        let host = url.host().ok_or_else(|| "서버 주소가 올바르지 않습니다.".to_string())?;
        let port = url.port().map(|p| format!(":{p}")).unwrap_or_default();
        Ok(format!("{}://{host}{port}", url.scheme()))
    }

    /// Probe sends only a short synthetic test string after explicit approval.
    pub fn test(&self, approved: bool) -> Result<(), String> {
        if !approved { return Err("사용자가 연결 시험을 승인하지 않았습니다.".into()); }
        llm::test_connection(&self.config(), &self.extra).map_err(|e| e.to_string())
    }

    /// A separate explicit approval is required before sending a real transcript.
    pub fn summarize(&self, approved: bool, utterances: &[Utterance], mode: &str) -> Result<Value, String> {
        if !approved { return Err("사용자가 전사 전송을 승인하지 않았습니다.".into()); }
        if !["personal", "meeting"].contains(&mode) { return Err("알 수 없는 기록 유형입니다.".into()); }
        llm::summarize(&self.config(), utterances, mode, &self.memo_style, &self.extra).map_err(|e| e.to_string())
    }
}
