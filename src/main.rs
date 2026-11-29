#![forbid(unsafe_code)]

mod bridge;
mod tray;
mod ui;

use bridge::{Action, Bridge, Snapshot, Update};
use rune::{AppSpec, Tx, Waker};
use std::sync::mpsc::TryRecvError;

#[derive(Clone, Copy, Default, PartialEq)]
enum Page {
    #[default]
    Listen,
    Settings,
    Device,
}

#[derive(Default)]
struct State {
    device: Snapshot,
    loaded: bool,
    page: Page,
    expanded: Option<String>,
    draft_name: rune::TextEdit,
    slider: Option<(String, i32)>,
    bridge: Option<Bridge>,
    wake: Option<Waker>,
    pending: Option<u64>,
    sequence: u64,
    notice: Option<String>,
    preview: bool,
}

impl State {
    fn launch(&mut self) {
        let Some(wake) = self.wake.clone() else {
            return;
        };
        self.notice = None;
        match Bridge::start(wake) {
            Ok(bridge) => self.bridge = Some(bridge),
            Err(e) => self.notice = Some(format!("Could not start the headset service. {e}")),
        }
    }

    fn act(&mut self, action: Action) {
        if self.pending.is_some() || self.preview {
            return;
        }
        let Some(bridge) = &mut self.bridge else {
            if matches!(action, Action::Refresh) {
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
            Err(e) => self.stopped(format!("Could not contact the headset service. {e}")),
        }
    }

    fn stopped(&mut self, reason: String) {
        self.bridge.take();
        self.device = Snapshot::default();
        self.loaded = false;
        self.slider = None;
        self.pending = None;
        self.notice = Some(reason);
    }
}

fn setup(s: &mut State, wake: Waker) {
    // Rune's headless renderer can inspect a previously captured observation offline.
    // Only tooling runs may consume this, and they never open the device or send actions.
    if cfg!(debug_assertions)
        && std::env::args().any(|a| matches!(a.as_str(), "--snap" | "--tree" | "--script"))
        && let Some(path) = std::env::var_os("HEADSET_VIEW_SNAPSHOT")
    {
        s.preview = true;
        match std::fs::read(path)
            .map_err(|e| e.to_string())
            .and_then(|data| serde_json::from_slice(&data).map_err(|e| e.to_string()))
        {
            Ok(snapshot) => {
                s.device = snapshot;
                s.loaded = true;
            }
            Err(e) => s.notice = Some(format!("Could not read the captured device state. {e}")),
        }
        return;
    }
    s.wake = Some(wake);
    s.launch();
}

fn poll(s: &mut State, _: f64, _: &mut Tx) -> bool {
    let mut changed = false;
    while let Some(bridge) = &s.bridge {
        match bridge.events.try_recv() {
            Ok(Update::State(device)) => {
                if !device.connected {
                    s.slider = None;
                    s.expanded = None;
                }
                s.device = *device;
                s.loaded = true;
            }
            Ok(Update::Reply(id, result)) if Some(id) == s.pending => {
                s.pending = None;
                s.notice = result.err();
            }
            Ok(Update::Reply(..)) => continue,
            Ok(Update::Stopped(reason)) => s.stopped(reason),
            Err(TryRecvError::Empty) => break,
            Err(TryRecvError::Disconnected) => s.stopped("The headset service stopped.".to_owned()),
        }
        changed = true;
    }
    changed
}

fn main() {
    tray::run(AppSpec {
        min_size: Some((390.0, 450.0)),
        setup: Some(setup),
        poll: Some(tray::poll),
        scenes: &[
            ("settings", |s| s.page = Page::Settings),
            ("device", |s| s.page = Page::Device),
        ],
        ..AppSpec::new("Quietcoil", (480.0, 670.0), State::default, ui::view)
    });
}
