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
    apply_settings(&mut store.data, value)?;
    store.save().map_err(|e| e.to_string())
}

fn apply_settings(data: &mut eardrop_native_prototype::settings::Settings, value: SummarySettings) -> Result<(), String> {
    if !(30..=600).contains(&value.timeout) { return Err("제한 시간은 30~600초여야 합니다.".into()); }
    if data.draft.provider != value.provider { data.header_value.clear(); }
    data.draft.select_provider(value.provider);
    let url = value.url.trim();
    if data.draft.url != url {
        data.draft.key.clear();
        data.header_value.clear();
    }
    data.draft.url = url.into();
    data.draft.model = value.model.trim().into();
    update_secret(&mut data.draft.key, value.key, value.clear_key);
    data.llm_timeout = value.timeout;
    if data.header_name != value.header_name { data.header_value.clear(); }
    data.header_name = value.header_name;
    update_secret(&mut data.header_value, value.header_value, value.clear_header);
    if data.header_name.is_empty() { data.header_value.clear(); }
    eardrop_compat::llm::validate_header(&data.header_name, &data.header_value)
        .map_err(|error| error.to_string())?;
    if !data.draft.url.is_empty() {
        Connection::from_settings(data).destination()?;
    }
    Ok(())
}

#[tauri::command]
pub async fn test_summary_connection(value: SummarySettings) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let mut data = store()?.data;
        apply_settings(&mut data, value)?;
        Connection::from_settings(&data).test(true)
    })
        .await.map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changing_custom_address_discards_old_credentials() {
        let mut data = eardrop_native_prototype::settings::Settings::default();
        data.draft.url = "https://old.invalid/v1".into();
        data.draft.key = "old-key".into();
        data.header_name = "X-Test-Key".into();
        data.header_value = "old-header".into();
        apply_settings(&mut data, SummarySettings {
            provider: Provider::Custom, url: "https://new.invalid/v1".into(), model: "test".into(),
            key: String::new(), clear_key: false, timeout: 180, header_name: "X-Test-Key".into(),
            header_value: String::new(), clear_header: false,
        }).unwrap();
        assert_eq!(data.draft.url, "https://new.invalid/v1");
        assert!(data.draft.key.is_empty());
        assert!(data.header_value.is_empty());
    }
}
