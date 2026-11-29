//! JSON contract shared by device providers and the native app.

use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct BoseSnapshot {
    pub name: Option<String>,
    pub address: Option<String>,
    pub connected: bool,
    pub paired: bool,
    pub available: bool,
    pub bluetooth_error: Option<String>,
    pub battery: Option<u8>,
    pub auto_reconnect: bool,
    pub reconnect_paused: bool,
    pub reconnect_status: String,
    pub background_reconnect: bool,
    pub background_error: Option<String>,
    pub preferences_error: Option<String>,
    pub last_reconnect_error: Option<String>,
    pub audio: Audio,
    pub vendor: Vendor,
}

#[derive(Deserialize)]
pub struct Peripheral {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub connected: bool,
    pub battery: Option<u8>,
    pub transport: Option<String>,
    #[serde(default, rename = "canConnect")]
    pub can_connect: bool,
    #[serde(default)]
    pub controls: Vec<Control>,
    #[serde(default)]
    pub info: Value,
    pub error: Option<String>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Audio {
    pub available: bool,
    pub volume: Option<i32>,
    pub muted: Option<bool>,
    pub codec: Option<String>,
    pub profile: Option<String>,
    pub error: Option<String>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Vendor {
    pub ready: bool,
    pub controls: Vec<Control>,
    pub info: Value,
    pub error: Option<String>,
}

#[derive(Deserialize)]
pub struct Control {
    pub id: String,
    pub label: String,
    pub group: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub value: Value,
    #[serde(default)]
    pub options: Vec<Choice>,
    pub min: Option<i32>,
    pub max: Option<i32>,
    pub step: Option<i32>,
    pub unit: Option<String>,
}

#[derive(Deserialize)]
pub struct Choice {
    pub label: String,
    pub value: Value,
}

impl Control {
    pub fn displayed(&self) -> String {
        self.options
            .iter()
            .find(|o| o.value == self.value)
            .map(|o| o.label.clone())
            .unwrap_or_else(|| {
                self.value
                    .as_str()
                    .map(str::to_string)
                    .unwrap_or_else(|| self.value.to_string())
            })
    }
}

#[derive(Clone)]
pub enum Action {
    Refresh,
    Connect,
    Disconnect,
    AutoReconnect(bool),
    Mute(bool),
    Volume(i32),
    Vendor(String, Value),
    SetPeripheral {
        device: String,
        key: String,
        value: Value,
    },
    RefreshPeripherals,
    ConnectPeripheral(String),
}

impl Action {
    pub(crate) fn request(&self, id: u64) -> Value {
        match self {
            Self::SetPeripheral { device, key, value } => {
                json!({"id": id, "action": "setPeripheral", "device": device, "key": key, "value": value})
            }
            Self::ConnectPeripheral(device) => {
                json!({"id": id, "action": "connectPeripheral", "device": device})
            }
            Self::RefreshPeripherals => json!({"id": id, "action": "refreshPeripherals"}),
            Self::Refresh => json!({"id": id, "action": "refresh"}),
            Self::Connect => json!({"id": id, "action": "connect"}),
            Self::Disconnect => json!({"id": id, "action": "disconnect"}),
            Self::AutoReconnect(v) => json!({"id": id, "action": "setAutoReconnect", "value": v}),
            Self::Mute(v) => json!({"id": id, "action": "setMute", "value": v}),
            Self::Volume(v) => json!({"id": id, "action": "setVolume", "value": v}),
            Self::Vendor(k, v) => json!({"id": id, "action": "setVendor", "key": k, "value": v}),
        }
    }
}

/// The worker sends unsolicited observations and numbered replies on the same stream.
#[derive(Deserialize)]
#[serde(untagged)]
pub enum Message {
    Observation(Observation),
    Reply {
        id: u64,
        ok: bool,
        error: Option<String>,
    },
}

#[derive(Deserialize)]
#[serde(tag = "event")]
pub enum Observation {
    #[serde(rename = "state")]
    Headset { state: Box<BoseSnapshot> },
    #[serde(rename = "peripherals")]
    Devices {
        devices: Vec<Peripheral>,
        error: Option<String>,
    },
    #[serde(other)]
    Unknown,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn provider_protocol_accepts_optional_fields_and_device_scoped_requests() {
        let message: Message = serde_json::from_value(json!({
            "event":"peripherals","devices":[
                {"id":"demo","name":"Demo keyboard","kind":"keyboard","connected":false,"canConnect":true}
            ], "error":null
        })).unwrap();
        let Message::Observation(Observation::Devices { devices, .. }) = message else {
            panic!("expected peripheral event")
        };
        assert!(devices[0].can_connect);
        assert!(devices[0].controls.is_empty());
        let action = Action::ConnectPeripheral(devices[0].id.clone());
        assert_eq!(
            action.request(4),
            json!({"id":4,"action":"connectPeripheral","device":"demo"})
        );
    }
}
