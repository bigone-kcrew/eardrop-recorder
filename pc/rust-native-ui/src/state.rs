//! Settings draft with independent credentials for each provider.
use serde::{Deserialize, Serialize};
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Page { Home, Results, Settings }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Provider { Custom, Exaone, Nim, #[serde(rename = "openrouter")] OpenRouter }

impl Provider {
    pub fn from_index(index: usize) -> Option<Self> {
        [Self::Custom, Self::Exaone, Self::Nim, Self::OpenRouter].get(index).copied()
    }
    pub fn index(self) -> usize {
        match self { Self::Custom => 0, Self::Exaone => 1, Self::Nim => 2, Self::OpenRouter => 3 }
    }
}

/// Blank keeps a previously stored secret; explicit clear removes it.
pub fn update_secret(existing: &mut String, entered: String, clear: bool) {
    if clear { existing.clear(); } else if !entered.is_empty() { *existing = entered; }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct ProviderDraft { url: String, model: String, key: String }

#[derive(Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Draft {
    #[serde(skip, default = "default_page")]
    pub page: Page,
    pub provider: Provider,
    pub url: String,
    pub model: String,
    pub key: String,
    providers: [ProviderDraft; 4],
}

fn default_page() -> Page { Page::Home }

impl Default for Draft {
    fn default() -> Self {
        Self {
            page: Page::Home, provider: Provider::Custom,
            url: String::new(), model: String::new(), key: String::new(),
            providers: [ProviderDraft::default(),
                ProviderDraft { url: "https://api.exaone.ai/v1".into(), model: "k-exaone_v2.5".into(), key: String::new() },
                ProviderDraft { url: "https://integrate.api.nvidia.com/v1".into(), model: "nvidia/nemotron-3-ultra-550b-a55b".into(), key: String::new() },
                ProviderDraft { url: "https://openrouter.ai/api/v1".into(), model: "openai/gpt-oss-120b".into(), key: String::new() }],
        }
    }
}

impl Draft {
    pub fn select_provider(&mut self, next: Provider) {
        if self.provider == next { return; }
        let old = &mut self.providers[self.provider.index()];
        std::mem::swap(&mut old.url, &mut self.url);
        std::mem::swap(&mut old.model, &mut self.model);
        std::mem::swap(&mut old.key, &mut self.key);
        let new = &mut self.providers[next.index()];
        std::mem::swap(&mut new.url, &mut self.url);
        std::mem::swap(&mut new.model, &mut self.model);
        std::mem::swap(&mut new.key, &mut self.key);
        self.provider = next;
    }
}
