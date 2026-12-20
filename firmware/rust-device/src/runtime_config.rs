//! SD configuration used by the recording experiment. Only stock defaults
//! are serialized to a new file. Never log values read from the card.
use serde::{Deserialize, Serialize};

#[derive(Deserialize, Serialize, Default)]
pub struct Server {
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub token: String,
    #[serde(default)]
    pub pin: String,
}
#[derive(Deserialize, Serialize)]
pub struct Network {
    pub ssid: String,
    #[serde(default)]
    pub pass: String,
}
#[derive(Deserialize, Serialize)]
#[serde(default)]
pub struct Settings {
    pub device_id: String,
    #[serde(default = "legacy_dual_server_buttons")]
    pub dual_server_buttons: bool,
    pub usb_only: bool,
    pub sample_rate: u32,
    pub mic_gain_db: i32,
    pub agc: bool,
    pub play_volume: u8,
    pub personal: Server,
    pub meeting: Server,
    pub wifi: Vec<Network>,
}
fn legacy_dual_server_buttons() -> bool { true }

impl Default for Settings {
    fn default() -> Self {
        Self {
            device_id: "eardrop".into(),
            dual_server_buttons: false,
            usb_only: false,
            sample_rate: 16000,
            mic_gain_db: 36,
            agc: true,
            play_volume: 70,
            personal: Server::default(),
            meeting: Server::default(),
            wifi: vec![],
        }
    }
}

impl Server {
    pub fn endpoint(&self) -> Option<(&str, u16, &str)> {
        if self.token.is_empty()
            || !self.token.bytes().all(|b| b.is_ascii_graphic())
            || (!self.pin.is_empty() && eardrop_firmware_core::pin_normalize(&self.pin).is_none())
        {
            return None;
        }
        let rest = self.url.strip_prefix("https://")?;
        let at = rest.find('/').unwrap_or(rest.len());
        let (authority, path) = rest.split_at(at);
        let (host, port) = match authority.split_once(':') {
            Some((host, num)) => (host, num.parse::<u16>().ok()?),
            None => (authority, 443),
        };
        if port == 0
            || host.is_empty()
            || !host
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-'))
            || !path
                .bytes()
                .all(|b| b.is_ascii_graphic() && !matches!(b, b'?' | b'#' | b'\\'))
        {
            return None;
        }
        Some((host, port, path))
    }
}

pub fn default_sd_config() -> Result<Vec<u8>, serde_json::Error> {
    serde_json::to_vec_pretty(&Settings::default())
}
