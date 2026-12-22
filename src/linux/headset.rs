use super::{client, playback, preferences as prefs};
use crate::devices::bose_qc_ultra_2::Session;
use serde_json::{Value, json};
use std::io;
const DEVICE: &str = "org.bluez.Device1";
fn host(settings: &Value) -> io::Result<(Value, String, bool)> {
    let data: Value = serde_json::from_slice(&client(
        "busctl",
        &[
            "--system",
            "--timeout=3s",
            "--json=short",
            "call",
            "org.bluez",
            "/",
            "org.freedesktop.DBus.ObjectManager",
            "GetManagedObjects",
        ],
    )?)?;
    let objects = data["data"][0]
        .as_object()
        .ok_or_else(|| io::Error::other("Invalid Bluetooth response"))?;
    let best = objects
        .iter()
        .filter(|(_, o)| {
            let d = &o[DEVICE];
            let model = d["Modalias"]["data"]
                .as_str()
                .map(|m| m.to_ascii_lowercase().contains("v009ep4082"))
                .unwrap_or(d["Name"]["data"] == "Bose QC Ultra 2 HP");
            model && (settings["address"].is_null() || d["Address"]["data"] == settings["address"])
        })
        .max_by_key(|(_, o)| {
            (
                o[DEVICE]["Connected"]["data"] == true,
                o[DEVICE]["Paired"]["data"] == true,
            )
        });
    let Some((path, o)) = best else {
        return Ok((
            json!({"connected":false,"address":settings["address"]}),
            String::new(),
            false,
        ));
    };
    let d = &o[DEVICE];
    let powered = d["Adapter"]["data"]
        .as_str()
        .and_then(|a| objects.get(a))
        .is_some_and(|a| a["org.bluez.Adapter1"]["Powered"]["data"] == true);
    Ok((
        json!({"name":d["Alias"]["data"],"address":d["Address"]["data"],"connected":d["Connected"]["data"],"paired":d["Paired"]["data"],"available":true,"battery":o["org.bluez.Battery1"]["Percentage"]["data"]}),
        path.clone(),
        powered && d["Blocked"]["data"] != true,
    ))
}
fn connect(path: &str, enabled: bool) -> io::Result<()> {
    client(
        "busctl",
        &[
            "--system",
            "--timeout=24s",
            "call",
            "org.bluez",
            path,
            DEVICE,
            if enabled { "Connect" } else { "Disconnect" },
        ],
    )?;
    Ok(())
}
pub fn retry() -> io::Result<bool> {
    let _guard = prefs::lock("reconnect.lock")?;
    let p = prefs::read()?;
    if p["autoReconnect"] != true || p["paused"] == true {
        return Ok(false);
    }
    let (s, path, allowed) = host(&p)?;
    if allowed && s["connected"] == false && s["paired"] == true && s["address"] == p["address"] {
        connect(&path, true)?;
        return Ok(true);
    }
    Ok(false)
}
#[derive(Default)]
pub struct Headset {
    session: Option<(String, Session)>,
}
impl Headset {
    fn session(&mut self, addr: &str) -> io::Result<&mut Session> {
        if self.session.as_ref().is_none_or(|(a, _)| a != addr) {
            self.session = Some((addr.into(), Session::open(addr)?));
        }
        Ok(&mut self.session.as_mut().unwrap().1)
    }
    pub fn snapshot(&mut self) -> Value {
        let p = prefs::read();
        let err = p.as_ref().err().map(|e| e.to_string());
        let p = p.unwrap_or_default();
        let (mut s, _, _) = host(&p).unwrap_or_else(|e| {
            (
                json!({"bluetoothError":e.to_string()}),
                String::new(),
                false,
            )
        });
        s["preferencesError"] = json!(err);
        s["autoReconnect"] = json!(p["autoReconnect"] == true);
        s["reconnectPaused"] = json!(p["paused"] == true);
        s["backgroundReconnect"] = json!(p["autoReconnect"] == true && prefs::active());
        if s["connected"] == true
            && let Some(addr) = s["address"].as_str().map(str::to_string)
        {
            s["reconnectStatus"] = json!("connected");
            s["audio"] =
                playback::snapshot(&addr).unwrap_or_else(|e| json!({"error":e.to_string()}));
            s["vendor"] = self
                .session(&addr)
                .and_then(|ch| ch.snapshot())
                .unwrap_or_else(|e| {
                    self.session = None;
                    if matches!(e.raw_os_error(), Some(libc::ECONNREFUSED | libc::EBUSY)) {
                        json!({"error":"Headset controls unavailable. Retrying automatically…"})
                    } else {
                        json!({"error":e.to_string()})
                    }
                });
        } else {
            self.session = None
        }
        s
    }
    pub fn act(&mut self, req: &Value) -> io::Result<Option<Value>> {
        let a = req["action"].as_str().unwrap_or("");
        let v = &req["value"];
        if a == "refresh" {
            return Ok(None);
        }
        let p = prefs::read()?;
        let (s, path, allowed) = host(&p)?;
        let addr = s["address"]
            .as_str()
            .ok_or_else(|| io::Error::other("Headphones unavailable"))?;
        if req.get("address").is_some_and(|v| v != addr) {
            return Err(io::Error::other("Headphone selection changed"));
        }
        match a {
            "setAutoReconnect" => {
                let on = v
                    .as_bool()
                    .ok_or_else(|| io::Error::other("Invalid reconnect setting"))?;
                if on && s["paired"] != true {
                    return Err(io::Error::other("Pair headphones first"));
                }
                let _guard = prefs::lock("service.lock")?;
                prefs::merge(json!({"address":addr,"autoReconnect":on,"paused":false}))?;
                prefs::configure(on)?;
            }
            "connect" | "disconnect" => {
                if !allowed {
                    return Err(io::Error::other("Bluetooth is unavailable"));
                }
                let _guard = prefs::lock("reconnect.lock")?;
                let on = a == "connect";
                prefs::merge(json!({"address":addr,"paused":!on}))?;
                if (s["connected"] == true) != on {
                    connect(&path, on)?;
                }
            }
            _ if s["connected"] != true => return Err(io::Error::other("Headphones disconnected")),
            "scanPlayback" | "repairPlayback" => {
                if a == "repairPlayback" {
                    playback::repair(
                        addr,
                        v.as_u64()
                            .ok_or_else(|| io::Error::other("Invalid stream"))?,
                    )?;
                }
                return Ok(Some(
                    json!({"event":"playback","address":addr,"streams":playback::scan(addr)?}),
                ));
            }
            "setMute" | "setVolume" => playback::set(addr, a, v)?,
            "setVendor" => self
                .session(addr)?
                .set(req["key"].as_str().unwrap_or(""), v)?,
            _ => return Err(io::Error::other("Unknown headphone action")),
        }
        Ok(None)
    }
}
