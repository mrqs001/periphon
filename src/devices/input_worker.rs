//! Poll each transport independently. One slow device family cannot stall another.
use super::{PROVIDERS, Provider, presence::Devices};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, HashMap},
    io,
    sync::mpsc::{self, Receiver, RecvTimeoutError, Sender},
    thread,
    time::{Duration, Instant},
};
// Commands and provider results wake the same receiver. An idle coordinator
// can block until a device reports or the UI asks for work.
enum Event {
    Request(Value),
    Report(Report),
    Stop,
}
pub struct Inputs {
    events: Sender<Event>,
    thread: Option<thread::JoinHandle<()>>,
}
impl Inputs {
    pub fn start() -> Self {
        let (events, rx) = mpsc::channel();
        let out = events.clone();
        let thread = thread::spawn(move || run(rx, out));
        Self {
            events,
            thread: Some(thread),
        }
    }
    pub fn request(&self, request: Value) -> bool {
        self.events.send(Event::Request(request)).is_ok()
    }
}
impl Drop for Inputs {
    fn drop(&mut self) {
        let _ = self.events.send(Event::Stop);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}
struct Report {
    family: &'static str,
    devices: io::Result<Vec<Value>>,
    reply: Option<(u64, io::Result<()>)>,
}
fn collect(family: &str, p: &mut dyn Provider, listen: bool) -> io::Result<Vec<Value>> {
    let mut devices = p.discover(listen)?;
    devices.retain(|d| d["connected"] == true && d["id"].as_str().is_some_and(|s| !s.is_empty()));
    for d in &mut devices {
        d["id"] = json!(format!("{}:{}", family, d["id"].as_str().unwrap()))
    }
    Ok(devices)
}
fn snapshot(snap: &BTreeMap<&str, Devices>, errors: &BTreeMap<&str, String>) -> Value {
    let error =
        (!errors.is_empty()).then(|| errors.values().cloned().collect::<Vec<_>>().join(" · "));
    json!({"event":"peripherals","devices":snap.values().flat_map(Devices::rows).collect::<Vec<_>>(),"error":error})
}
pub fn inspect() -> io::Result<Value> {
    let mut snap = BTreeMap::<_, Devices>::new();
    let mut errors = BTreeMap::new();
    for &(name, make) in PROVIDERS {
        match collect(name, make().as_mut(), false) {
            Ok(v) => {
                snap.entry(name).or_default().scan(v);
            }
            Err(e) => {
                errors.insert(name, e.to_string());
            }
        }
    }
    Ok(snapshot(&snap, &errors))
}
fn poll(
    family: &'static str,
    mut provider: Box<dyn Provider>,
    rx: Receiver<Value>,
    send: Sender<Event>,
) {
    let mut due = Instant::now();
    loop {
        let req = match rx.recv_timeout(due.saturating_duration_since(Instant::now())) {
            Ok(r) => Some(r),
            Err(RecvTimeoutError::Disconnected) => break,
            _ => None,
        };
        let mut reply = req
            .as_ref()
            .and_then(|r| r["id"].as_u64())
            .map(|id| (id, Ok(())));
        if let Some(q) = req
            && q["action"] == "setPeripheral"
            && let Some((_, result)) = &mut reply
        {
            *result = q["device"]
                .as_str()
                .and_then(|s| s.split_once(':'))
                .ok_or_else(|| io::Error::other("Invalid device ID"))
                .and_then(|(_, id)| provider.set(id, q["key"].as_str().unwrap_or(""), &q["value"]));
        }
        let devices = collect(family, provider.as_mut(), true);
        if let Err(e) = &devices
            && let Some((_, result)) = &mut reply
            && result.is_ok()
        {
            *result = Err(io::Error::other(e.to_string()));
        }
        if send
            .send(Event::Report(Report {
                family,
                devices,
                reply,
            }))
            .is_err()
        {
            break;
        }
        due = Instant::now() + Duration::from_secs(5);
    }
}
fn run(rx: Receiver<Event>, out: Sender<Event>) {
    let mut families = HashMap::new();
    let mut joins = vec![];
    for &(family, make) in PROVIDERS {
        let (tx, rx) = mpsc::channel();
        families.insert(family, tx);
        let out = out.clone();
        joins.push(thread::spawn(move || poll(family, make(), rx, out)));
    }
    drop(out);
    let mut pending = HashMap::new();
    let mut states = BTreeMap::<_, Devices>::new();
    let mut errors = BTreeMap::new();
    let mut last = Value::Null;
    while let Ok(event) = rx.recv() {
        match event {
            Event::Request(q) => {
                let id = q["id"].as_u64().unwrap_or_default();
                let mut count = 0;
                for (&name, tx) in &families {
                    if (q["action"] == "refreshPeripherals"
                        || q["device"]
                            .as_str()
                            .and_then(|s| s.split_once(':'))
                            .is_some_and(|(family, _)| family == name))
                        && tx.send(q.clone()).is_ok()
                    {
                        count += 1
                    }
                }
                if count == 0 {
                    println!(
                        "{}",
                        json!({"id":id,"ok":false,"error":"Device unavailable"})
                    )
                } else {
                    pending.insert(id, (count, None::<String>));
                }
            }
            Event::Stop => break,
            Event::Report(r) => {
                match r.devices {
                    Ok(rows) => {
                        states.entry(r.family).or_default().scan(rows);
                        errors.remove(r.family);
                    }
                    Err(e) => {
                        states.entry(r.family).or_default().scan(Vec::new());
                        errors.insert(r.family, e.to_string());
                    }
                }
                let event = snapshot(&states, &errors);
                if event != last || r.reply.is_some() {
                    println!("{event}");
                    last = event
                }
                if let Some((id, result)) = r.reply
                    && let Some((count, error)) = pending.get_mut(&id)
                {
                    if let Err(e) = result {
                        *error = Some(e.to_string())
                    }
                    *count -= 1;
                    if *count == 0 {
                        println!("{}", json!({"id":id,"ok":error.is_none(),"error":error}));
                        pending.remove(&id);
                    }
                }
            }
        }
    }
    drop(families);
    for j in joins {
        let _ = j.join();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Example;
    impl Provider for Example {
        fn discover(&mut self, listen: bool) -> io::Result<Vec<Value>> {
            assert!(!listen);
            Ok(vec![
                json!({"id":"one","connected":true}),
                json!({"id":"old","connected":false}),
            ])
        }
        fn set(&mut self, _: &str, _: &str, _: &Value) -> io::Result<()> {
            Ok(())
        }
    }
    #[test]
    fn providers_can_use_the_same_local_id() {
        let mut p = Example;
        let a = collect("one", &mut p, false).unwrap();
        let b = collect("two", &mut p, false).unwrap();
        assert_eq!(a.len(), 1);
        assert_eq!(a[0]["id"], "one:one");
        assert_eq!(b[0]["id"], "two:one");
    }
}
