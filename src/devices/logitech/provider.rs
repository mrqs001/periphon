#[path = "buttons.rs"]
mod buttons;
#[path = "hidpp.rs"]
pub(crate) mod hidpp;
#[path = "keyboard.rs"]
mod keyboard;
#[path = "mouse.rs"]
mod mouse;
use crate::devices::Provider;
use hidpp::{Device, Endpoint};
#[path = "feedback.rs"]
mod feedback;
use serde_json::{Value, json};
use std::{collections::HashMap, io, sync::mpsc, thread, time::Duration};
pub type Read = fn(&mut Endpoint) -> Vec<Value>;
pub type Write = fn(&mut Endpoint, &str, &Value) -> io::Result<()>;
pub struct Model {
    pub name: &'static str,
    pub kind: &'static str,
    pub read: Read,
    pub write: Write,
    pub ring: bool,
}
include!(concat!(env!("OUT_DIR"), "/models.rs"));
struct Listener {
    stop: Option<mpsc::Sender<()>>,
    thread: Option<thread::JoinHandle<()>>,
    location: String,
    slot: u8,
}
impl Listener {
    fn start(mut d: Device) -> io::Result<Self> {
        let location = d.io.location.clone();
        let slot = d.io.slot;
        d.io.software_id = 10;
        let before = d.io.call(mouse::BUTTONS, 2, &mouse::RING.to_be_bytes())?;
        if before[2] & 5 != 0 {
            return Err(io::Error::other(
                "Another application owns this ring button",
            ));
        }
        mouse::ring_reporting(&mut d.io, true)?;
        let (tx, rx) = mpsc::channel();
        let thread = thread::spawn(move || {
            let haptic = d.io.feature(0x19b0).is_ok();
            let device = format!("logitech:{}", d.id);
            let route = crate::devices::haptics::Route::register(device.clone());
            while matches!(
                rx.recv_timeout(Duration::from_millis(12)),
                Err(mpsc::RecvTimeoutError::Timeout)
            ) {
                d.io.pump();
                for pressed in std::mem::take(&mut d.io.ring_edges) {
                    println!(
                        "{}",
                        json!({"event":"actionsRing","device":device,"pressed":pressed})
                    );
                }
                if let Ok(t) = route.ticks.try_recv()
                    && t.elapsed() < Duration::from_millis(120)
                    && haptic
                    && let Ok(pattern) = feedback::selected(&d)
                {
                    let _ = feedback::play(&mut d, pattern);
                }
            }
            if d.same_unit() {
                let _ = mouse::ring_reporting(&mut d.io, false);
            }
        });
        Ok(Self {
            stop: Some(tx),
            thread: Some(thread),
            location,
            slot,
        })
    }
}
impl Drop for Listener {
    fn drop(&mut self) {
        self.stop.take();
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}
#[derive(Default)]
struct Logitech {
    devices: Vec<Device>,
    listeners: HashMap<String, Listener>,
}
pub fn create() -> Box<dyn Provider> {
    Box::<Logitech>::default()
}
impl Provider for Logitech {
    fn discover(&mut self, listen: bool) -> io::Result<Vec<Value>> {
        self.devices = hidpp::discover(listen).inspect_err(|_| {
            self.devices.clear();
            self.listeners.clear();
        })?;
        self.listeners.retain(|id, l| {
            self.devices
                .iter()
                .any(|d| &d.id == id && d.io.location == l.location && d.io.slot == l.slot)
        });
        let mut result = vec![];
        for d in &mut self.devices {
            let mut snap = d.snapshot();
            if d.model.ring
                && d.io.feature(0x19b0).is_ok()
                && let Ok(control) = feedback::descriptor(d)
                && let Some(controls) = snap["controls"].as_array_mut()
            {
                controls.push(control);
            }
            if d.model.ring && listen {
                // Some firmware drops temporary reporting when the mouse sleeps
                // even if it wakes before the next discovery pass.
                if self.listeners.contains_key(&d.id)
                    && d.io
                        .call(mouse::BUTTONS, 2, &mouse::RING.to_be_bytes())
                        .is_ok_and(|r| r[2] & 1 == 0)
                {
                    self.listeners.remove(&d.id);
                }
                if !self.listeners.contains_key(&d.id) {
                    match d.duplicate().and_then(Listener::start) {
                        Ok(l) => {
                            self.listeners.insert(d.id.clone(), l);
                        }
                        Err(e) => snap["error"] = json!(e.to_string()),
                    }
                }
                snap["info"]["Actions Ring"] = json!(if self.listeners.contains_key(&d.id) {
                    "Ready"
                } else {
                    "Unavailable"
                });
            }
            result.push(snap)
        }
        Ok(result)
    }
    fn set(&mut self, id: &str, key: &str, v: &Value) -> io::Result<()> {
        let d = self
            .devices
            .iter_mut()
            .find(|d| d.id == id)
            .ok_or_else(|| io::Error::other("Device disconnected"))?;
        if key == "ring-feedback" {
            return feedback::set(d, v);
        }
        d.set(key, v)?;
        Ok(())
    }
}
