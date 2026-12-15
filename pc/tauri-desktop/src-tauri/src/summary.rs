use eardrop_native_prototype::{
    llm_bridge::Connection,
    settings::{default_root, SettingsStore},
    state::{update_secret, Provider},
};
use serde::{Deserialize, Serialize};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SummaryInfo {
    provider: Provider,
    url: String,
    model: String,
    timeout: u16,
    header_name: String,
    destination: Option<String>,
    key_saved: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SummarySettings {
    provider: Provider,
    url: String,
    model: String,
    key: String,
    clear_key: bool,
    timeout: u16,
    header_name: String,
    header_value: String,
    clear_header: bool,
}

pub fn store() -> Result<SettingsStore, String> {
    SettingsStore::open(&default_root().map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn summary_settings(provider: Option<Provider>) -> Result<SummaryInfo, String> {
    let mut store = store()?;
    let current = store.data.draft.provider;
    if let Some(provider) = provider { store.data.draft.select_provider(provider); }
    let data = &store.data;
    Ok(SummaryInfo {
        provider: data.draft.provider, url: data.draft.url.clone(), model: data.draft.model.clone(),
        timeout: data.llm_timeout, key_saved: !data.draft.key.is_empty(),
        header_name: if current == data.draft.provider { data.header_name.clone() } else { String::new() },
        destination: if data.draft.model.trim().is_empty() { None } else {
            Connection::from_settings(data).destination().ok()
        },
    })
}

#[tauri::command]
pub fn save_summary_settings(value: SummarySettings) -> Result<(), String> {
    let mut store = store()?;
    if store.data.draft.provider != value.provider { store.data.header_value.clear(); }
    store.data.draft.select_provider(value.provider);
    store.data.draft.url = value.url.trim().into();
    store.data.draft.model = value.model.trim().into();
    update_secret(&mut store.data.draft.key, value.key, value.clear_key);
    store.data.llm_timeout = value.timeout;
    if store.data.header_name != value.header_name { store.data.header_value.clear(); }
    store.data.header_name = value.header_name;
    update_secret(&mut store.data.header_value, value.header_value, value.clear_header);
    if store.data.header_name.is_empty() { store.data.header_value.clear(); }
    if !store.data.draft.url.is_empty() {
        Connection::from_settings(&store.data).destination()?;
    }
    store.save().map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn test_summary_connection() -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(|| Connection::from_settings(&store()?.data).test(true))
        .await.map_err(|e| e.to_string())?
}
