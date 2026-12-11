//! Local JSON-lines service. Each transport has one owner and its own I/O thread.
use periphon::{
    devices::{input_worker, presence::Reading},
    linux::{
        headset::{self, Headset},
        preferences,
    },
};
use serde_json::{Value, json};
use std::{
    io::{self, BufRead},
    sync::mpsc::{self, RecvTimeoutError},
    thread,
    time::{Duration, Instant},
};
fn bose(rx: mpsc::Receiver<Value>) {
    let mut headset = Headset::default();
    let mut last = Value::Null;
    let mut reading = Reading::default();
    let mut deadline = Instant::now();
    let mut next_retry = Instant::now();
    loop {
        let req = match rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
            Ok(q) => Some(q),
            Err(RecvTimeoutError::Disconnected) => break,
            _ => None,
        };
        let result = req.as_ref().map(|q| headset.act(q));
        if let Some(Ok(Some(event))) = &result {
            println!("{event}")
        }
        let mut state = headset.snapshot();
        if state["autoReconnect"] == true
            && state["backgroundReconnect"] != true
            && state["connected"] != true
            && state["reconnectPaused"] != true
            && Instant::now() >= next_retry
        {
            if let Err(e) = headset::retry() {
                state["lastReconnectError"] = json!(e.to_string())
            }
            next_retry = Instant::now() + Duration::from_secs(60);
        }
        // Reconnect logic above must always see the actual Bluetooth scan.
        let disconnect = state["reconnectPaused"] == true
            || (req.as_ref().is_some_and(|q| q["action"] == "disconnect")
                && matches!(result, Some(Ok(_))));
        let state = reading.headset(state, disconnect);
        if state != &last || req.is_some() {
            println!("{}", json!({"event":"state","state":state}));
            last = state.clone();
        }
        if let (Some(q), Some(result)) = (req, result) {
            println!(
                "{}",
                json!({"id":q["id"],"ok":result.is_ok(),"error":result.err().map(|e|e.to_string())})
            );
        }
        deadline = Instant::now() + Duration::from_secs(5);
    }
}
fn main() -> io::Result<()> {
    match std::env::args().nth(1).as_deref() {
        Some("--inspect-peripherals") => {
            println!("{}", input_worker::inspect()?);
            return Ok(());
        }
        Some("--inspect" | "--inspect-vendor") => {
            println!("{}", Headset::default().snapshot());
            return Ok(());
        }
        Some("--reconnect") => {
            let mut wait = 8;
            loop {
                let attempted = headset::retry();
                wait = if matches!(attempted, Ok(false)) {
                    8
                } else {
                    (wait * 2).min(180)
                };
                thread::sleep(Duration::from_secs(wait));
            }
        }
        Some("--refresh-service") => {
            if preferences::read()?["autoReconnect"] == true && preferences::active() {
                preferences::configure(true)?;
                periphon::linux::client("systemctl", &["--user", "restart", preferences::UNIT])?;
            }
            return Ok(());
        }
        Some(_) => return Err(io::Error::other("Unknown worker option")),
        None => {}
    }
    let (tx_b, rx_b) = mpsc::channel();
    let inputs = input_worker::Inputs::start();
    let headphones = thread::spawn(move || bose(rx_b));
    // On session logout systemd signals the entire control group. Allow the
    // input owner to release temporary button diversion before the worker exits.
    static STOP: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    unsafe {
        signal_hook_registry::register(libc::SIGTERM, || {
            STOP.store(true, std::sync::atomic::Ordering::Release)
        })?;
    }
    let (lines, input) = mpsc::channel();
    thread::spawn(move || {
        for line in io::stdin().lock().lines().map_while(Result::ok) {
            if lines.send(line).is_err() {
                break;
            }
        }
    });
    while !STOP.load(std::sync::atomic::Ordering::Acquire) {
        let line = match input.recv_timeout(Duration::from_millis(150)) {
            Ok(line) => line,
            Err(RecvTimeoutError::Disconnected) => break,
            _ => continue,
        };
        let Ok(q) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        if q["action"] == "ringHover" {
            if let Some(device) = q["device"].as_str() {
                periphon::devices::haptics::tick(device)
            }
            continue;
        }
        let sent = match q["action"].as_str() {
            Some("setPeripheral" | "refreshPeripherals") => inputs.request(q),
            _ => tx_b.send(q).is_ok(),
        };
        if !sent {
            break;
        }
    }
    drop(tx_b);
    drop(inputs);
    let _ = headphones.join();
    Ok(())
}
