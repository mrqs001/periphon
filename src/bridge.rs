use std::io::{self, BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver};

use rune::Waker;
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Snapshot {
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
}

impl Action {
    fn request(&self, id: u64) -> Value {
        match self {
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

#[derive(Deserialize)]
#[serde(untagged)]
enum Message {
    State {
        event: String,
        state: Box<Snapshot>,
    },
    Reply {
        id: u64,
        ok: bool,
        error: Option<String>,
    },
}

pub enum Update {
    State(Box<Snapshot>),
    Reply(u64, Result<(), String>),
    Stopped(String),
}

pub fn worker_path() -> io::Result<PathBuf> {
    let exe = std::env::current_exe()?;
    let adjacent = exe.with_file_name("workers").join("host.py");
    if adjacent.is_file() {
        return Ok(adjacent);
    }
    // A normal Cargo build lives in target/{debug,release}, optionally
    // under a target triple. Derive the checkout from the running binary.
    if let Some(profile) = exe.parent()
        && matches!(
            profile.file_name().and_then(|n| n.to_str()),
            Some("debug" | "release")
        )
        && let Some(target) = profile
            .ancestors()
            .skip(1)
            .take(2)
            .find(|dir| dir.file_name().is_some_and(|name| name == "target"))
        && let Some(project) = target.parent()
    {
        let source = project.join("workers/host.py");
        if project.join("Cargo.toml").is_file() && source.is_file() {
            return Ok(source);
        }
    }
    Err(io::Error::new(
        io::ErrorKind::NotFound,
        "Run the Quietcoil installer or keep the workers directory next to the executable.",
    ))
}

pub struct Bridge {
    child: Child,
    input: Option<ChildStdin>,
    pub events: Receiver<Update>,
}

impl Bridge {
    pub fn start(wake: Waker) -> io::Result<Self> {
        let mut child = Command::new("/usr/bin/python3")
            .args(["-B", "-u"])
            .arg(worker_path()?)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let input = child.stdin.take().expect("piped stdin");
        let output = child.stdout.take().expect("piped stdout");
        let (send, events) = mpsc::channel();
        std::thread::spawn(move || {
            let mut reason =
                String::from("The headset service stopped. Select Retry to reconnect.");
            for line in BufReader::new(output).lines() {
                let result = line.map_err(|e| e.to_string()).and_then(|line| {
                    serde_json::from_str::<Message>(&line).map_err(|e| e.to_string())
                });
                let update = match result {
                    Ok(Message::State { event, state }) if event == "state" => Update::State(state),
                    Ok(Message::State { .. }) => continue,
                    Ok(Message::Reply { id, ok, error }) => Update::Reply(
                        id,
                        if ok {
                            Ok(())
                        } else {
                            Err(error.unwrap_or_else(|| "The headset declined the change.".into()))
                        },
                    ),
                    Err(e) => {
                        reason = format!("Could not read the headset service response. {e}");
                        break;
                    }
                };
                if send.send(update).is_err() {
                    return;
                }
                wake();
            }
            let _ = send.send(Update::Stopped(reason));
            wake();
        });
        Ok(Self {
            child,
            input: Some(input),
            events,
        })
    }

    pub fn send(&mut self, action: Action, id: u64) -> io::Result<()> {
        let input = self.input.as_mut().expect("worker stdin before shutdown");
        writeln!(input, "{}", action.request(id))?;
        input.flush()
    }
}

impl Drop for Bridge {
    fn drop(&mut self) {
        self.input.take();
        for _ in 0..15 {
            if matches!(self.child.try_wait(), Ok(Some(_))) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
