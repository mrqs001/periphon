//! Application lifecycle, selection, and reconciliation of asynchronous device reports.

use crate::bridge::Bridge;
use crate::protocol::{Action, BoseSnapshot, Message, Observation, Peripheral};
use rune::{Tx, Waker};
use serde::Deserialize;
use serde_json::Value;
use std::sync::mpsc::TryRecvError;

#[derive(Clone, Copy, Default, PartialEq)]
pub(crate) enum Page {
    #[default]
    Listen,
    Actions,
    Settings,
    Device,
}

#[derive(Clone, PartialEq)]
pub(crate) enum DeviceId {
    Bose,
    Peripheral(String),
}

impl DeviceId {
    pub(crate) fn set(&self, key: &str, value: Value) -> Action {
        match self {
            Self::Bose => Action::Vendor(key.to_owned(), value),
            Self::Peripheral(device) => Action::SetPeripheral {
                device: device.clone(),
                key: key.to_owned(),
                value,
            },
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) enum DeviceRef<'a> {
    Bose,
    Peripheral(&'a Peripheral),
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Preview {
    #[serde(flatten)]
    headset: BoseSnapshot,
    peripherals: Vec<Peripheral>,
    selected_peripheral: Option<String>,
}

#[derive(Default)]
pub(crate) struct State {
    pub(crate) headset: BoseSnapshot,
    pub(crate) headset_loaded: bool,
    pub(crate) peripherals: Vec<Peripheral>,
    pub(crate) peripherals_loaded: bool,
    pub(crate) peripheral_error: Option<String>,
    selected: Option<DeviceId>,
    pub(crate) choosing: bool,
    pub(crate) page: Page,
    pub(crate) expanded: Option<String>,
    pub(crate) draft_name: rune::TextEdit,
    pub(crate) slider: Option<(String, i32)>,
    pub(crate) panel_focused: bool,
    pub(crate) popup_anchor: Option<(f32, f32)>,
    pub(crate) forward: Option<Box<dyn Fn(Action)>>,
    pub(crate) playback: Option<Vec<Value>>,
    bridge: Option<Bridge>,
    wake: Option<Waker>,
    pub(crate) pending: Option<u64>,
    sequence: u64,
    pub(crate) notice: Option<String>,
    preview: bool,
}

impl State {
    pub(crate) fn knows_headset(&self) -> bool {
        self.headset.connected
    }

    pub(crate) fn active(&self) -> Option<DeviceRef<'_>> {
        if let Some(selected) = &self.selected {
            match selected {
                DeviceId::Bose if self.knows_headset() => return Some(DeviceRef::Bose),
                DeviceId::Peripheral(id) => {
                    if let Some(device) =
                        self.peripherals.iter().find(|d| d.connected && d.id == *id)
                    {
                        return Some(DeviceRef::Peripheral(device));
                    }
                }
                _ => {}
            }
        }
        if self.headset.connected {
            return Some(DeviceRef::Bose);
        }
        if let Some(device) = self.peripherals.iter().find(|d| d.connected) {
            return Some(DeviceRef::Peripheral(device));
        }
        None
    }

    fn active_id(&self) -> Option<DeviceId> {
        self.active().map(|d| match d {
            DeviceRef::Bose => DeviceId::Bose,
            DeviceRef::Peripheral(p) => DeviceId::Peripheral(p.id.clone()),
        })
    }

    fn reset_controls(&mut self) {
        self.page = Page::Listen;
        self.expanded = None;
        self.slider = None;
        self.draft_name = Default::default();
    }

    pub(crate) fn select(&mut self, id: DeviceId) {
        self.selected = Some(id);
        self.choosing = false;
        self.reset_controls();
        self.notice = None;
    }

    fn launch(&mut self) {
        let Some(wake) = self.wake.clone() else {
            return;
        };
        self.notice = None;
        match Bridge::start(wake) {
            Ok(bridge) => self.bridge = Some(bridge),
            Err(e) => self.notice = Some(format!("Could not start the device service. {e}")),
        }
    }

    pub(crate) fn hover_feedback(&mut self, device: String) {
        if let Some(bridge) = &mut self.bridge {
            let _ = bridge.send(Action::RingHover(device), 0);
        }
    }
    pub(crate) fn waiting(&self) -> bool {
        match self.active() {
            Some(DeviceRef::Bose) => self.headset.stale,
            Some(DeviceRef::Peripheral(p)) => p.stale,
            None => false,
        }
    }

    pub(crate) fn act(&mut self, action: Action) {
        if self.pending.is_some() || self.preview {
            return;
        }
        // The popup and main window can have different selections. Check
        // the action's actual destination, not the current tab.
        let unavailable = match &action {
            Action::SetPeripheral { device, .. } => !self
                .peripherals
                .iter()
                .any(|p| &p.id == device && p.connected && !p.stale),
            Action::Refresh
            | Action::RefreshPeripherals
            | Action::Connect
            | Action::ConnectPeripheral(_)
            | Action::RingHover(_) => false,
            _ => self.headset.stale,
        };
        if unavailable {
            return;
        }
        if let Some(send) = &self.forward {
            self.pending = Some(0);
            self.expanded = None;
            self.notice = None;
            send(action);
            return;
        }
        let Some(bridge) = &mut self.bridge else {
            if matches!(action, Action::Refresh | Action::RefreshPeripherals) {
                self.launch();
            }
            return;
        };
        self.sequence += 1;
        match bridge.send(action, self.sequence) {
            Ok(()) => {
                self.pending = Some(self.sequence);
                self.notice = None;
                self.expanded = None;
            }
            Err(e) => self.stopped(format!("Could not contact the device service. {e}")),
        }
    }

    fn stopped(&mut self, reason: String) {
        self.bridge.take();
        self.headset = BoseSnapshot::default();
        self.peripherals.clear();
        self.playback = None;
        self.peripherals_loaded = false;
        self.peripheral_error = None;
        self.headset_loaded = false;
        self.reset_controls();
        self.pending = None;
        self.notice = Some(reason);
    }
}

pub(crate) fn setup(s: &mut State, wake: Waker) {
    // Rune's headless renderer can inspect a previously captured observation offline.
    // Only tooling runs may consume this, and they never open the device or send actions.
    if cfg!(debug_assertions)
        && std::env::args().any(|a| matches!(a.as_str(), "--snap" | "--tree" | "--script"))
        && let Some(path) = std::env::var_os("HEADSET_VIEW_SNAPSHOT")
    {
        s.preview = true;
        match std::fs::read(path)
            .map_err(|e| e.to_string())
            .and_then(|data| serde_json::from_slice::<Preview>(&data).map_err(|e| e.to_string()))
        {
            Ok(snapshot) => {
                s.headset = snapshot.headset;
                s.peripherals = snapshot
                    .peripherals
                    .into_iter()
                    .filter(|d| d.connected)
                    .collect();
                s.selected = snapshot.selected_peripheral.map(DeviceId::Peripheral);
                s.peripherals_loaded = true;
                s.headset_loaded = true;
            }
            Err(e) => s.notice = Some(format!("Could not read the captured device state. {e}")),
        }
        return;
    }
    s.wake = Some(wake);
    s.launch();
}

pub(crate) fn poll(s: &mut State, _: f64, _: &mut Tx) -> bool {
    let mut changed = false;
    while let Some(bridge) = &s.bridge {
        let result = match bridge.messages.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => break,
            Err(TryRecvError::Disconnected) => Err("The device service stopped.".to_owned()),
        };
        match result {
            Ok(message) => changed |= s.apply(message),
            Err(reason) => {
                s.stopped(reason);
                return true;
            }
        }
    }
    changed
}

impl State {
    pub(crate) fn apply(&mut self, message: Message) -> bool {
        let before = self.active_id();
        match message {
            Message::Observation(Observation::Headset { state }) => {
                if !state.connected || self.headset.address != state.address {
                    self.playback = None;
                    if matches!(before, Some(DeviceId::Bose)) {
                        self.reset_controls();
                    }
                    if self.selected == Some(DeviceId::Bose) {
                        self.selected = None;
                    }
                }
                self.headset = *state;
                self.headset_loaded = true;
            }
            Message::Observation(Observation::Devices { mut devices, error }) => {
                devices.retain(|d| d.connected);
                if let Some(DeviceId::Peripheral(id)) = &self.selected
                    && !devices.iter().any(|d| d.id == *id)
                {
                    self.selected = None;
                }
                self.peripherals = devices;
                self.peripheral_error = error;
                self.peripherals_loaded = true;
            }
            Message::Observation(Observation::Playback { address, streams }) => {
                if self.headset.address.as_deref() == Some(&address) && self.headset.connected {
                    self.playback = Some(streams);
                }
            }
            Message::Observation(Observation::ActionsRing { device, pressed }) => {
                if pressed {
                    crate::ring::open(Some(device), true)
                } else {
                    crate::ring::release(&device)
                }
                // The ring owns its own surface. No device controls changed.
                return false;
            }
            Message::Reply { id, ok, error } if Some(id) == self.pending => {
                self.pending = None;
                self.notice = (!ok)
                    .then(|| error.unwrap_or_else(|| "The device declined the change.".into()));
            }
            Message::Reply { .. } | Message::Observation(Observation::Unknown) => return false,
        }
        if self.waiting() {
            self.slider = None;
        }
        if self.active_id() != before
            || (self.page == Page::Actions
                && !matches!(self.active(), Some(DeviceRef::Peripheral(p)) if p.has_actions()))
        {
            self.reset_controls();
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn discovery_selects_connected_devices_and_preserves_explicit_selection() {
        let mut state = State::default();
        state.headset.paired = true;
        state.peripherals = serde_json::from_value(json!([
            {"id":"test-keyboard","name":"Keyboard","kind":"keyboard","connected":false},
            {"id":"test-mouse","name":"Mouse","kind":"mouse","connected":true}
        ]))
        .unwrap();
        assert!(matches!(state.active(), Some(DeviceRef::Peripheral(p)) if p.id == "test-mouse"));
        state.headset.connected = true;
        assert!(matches!(state.active(), Some(DeviceRef::Bose)));
        state.select(DeviceId::Peripheral("test-keyboard".into()));
        assert!(matches!(state.active(), Some(DeviceRef::Bose)));
        state.peripherals.clear();
        assert!(matches!(state.active(), Some(DeviceRef::Bose)));
    }

    #[test]
    fn provider_writes_remain_bound_to_the_chosen_device() {
        let target = DeviceId::Peripheral("demo".into());
        match target.set("keyboard-mode", json!("media")) {
            Action::SetPeripheral { device, key, value } => {
                assert_eq!(device, "demo");
                assert_eq!(key, "keyboard-mode");
                assert_eq!(value, "media");
            }
            _ => panic!("input setting was routed to a different provider"),
        }
    }

    #[test]
    fn implicit_disconnect_resets_controls_before_showing_another_device() {
        let mut state = State::default();
        state.headset.connected = true;
        state.peripherals = serde_json::from_value(json!([
            {"id":"mouse","name":"Mouse","kind":"mouse","connected":true}
        ]))
        .unwrap();
        state.page = Page::Settings;
        state.expanded = Some("mode".into());
        state.slider = Some(("level".into(), 3));
        state.apply(Message::Observation(Observation::Headset {
            state: Box::default(),
        }));
        assert!(matches!(state.active(), Some(DeviceRef::Peripheral(_))));
        assert!(state.page == Page::Listen);
        assert!(state.expanded.is_none() && state.slider.is_none());
    }

    #[test]
    fn waiting_preserves_selection_and_prevents_writes_until_a_fresh_scan() {
        let mut s = State::default();
        let scan = |stale: bool| {
            serde_json::from_value(json!({"event":"peripherals","devices":[
                {"id":"mouse","name":"Mouse","kind":"mouse","connected":true},
                {"id":"keys","name":"Keys","kind":"keyboard","connected":true,"stale":stale}
            ]}))
            .unwrap()
        };
        s.apply(scan(false));
        let target = DeviceId::Peripheral("keys".into());
        s.select(target.clone());
        s.page = Page::Device;
        s.forward = Some(Box::new(|_| {}));
        s.apply(scan(true));
        assert!(s.waiting() && s.page == Page::Device && s.active_id() == Some(target.clone()));
        s.act(target.set("timeout", json!(30)));
        assert!(s.pending.is_none());
        s.apply(scan(false));
        assert!(!s.waiting() && s.page == Page::Device);
        s.act(target.set("timeout", json!(30)));
        assert!(s.pending.is_some());
    }
}
