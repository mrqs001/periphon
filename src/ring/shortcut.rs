//! One chord, delivered through the desktop's keyboard-only permission portal.
use super::focus;
use async_io::Timer;
use futures_lite::{StreamExt, future};
use std::{
    collections::HashMap,
    io,
    sync::{Mutex, OnceLock},
    time::Duration,
};
use zbus::{
    Connection, Proxy,
    zvariant::{OwnedObjectPath, OwnedValue, Value},
};

pub(super) fn keys(chord: &str) -> io::Result<Vec<i32>> {
    let parts = chord
        .split('+')
        .map(|s| s.trim().to_ascii_lowercase())
        .collect::<Vec<_>>();
    let (key, modifiers) = parts.split_last().unwrap();
    let invalid = || io::Error::other("Use one key, optionally with Ctrl, Alt, Shift or Super");
    let mut result = Vec::new();
    for modifier in modifiers {
        let n = match modifier.as_str() {
            "ctrl" | "control" => 0xffe3,
            "alt" => 0xffe9,
            "shift" => 0xffe1,
            "super" | "meta" | "win" => 0xffeb,
            _ => return Err(invalid()),
        };
        if result.contains(&n) {
            return Err(invalid());
        }
        result.push(n);
    }
    let n = match key.as_str() {
        s if s.len() == 1 && s.as_bytes()[0].is_ascii_graphic() => s.as_bytes()[0] as i32,
        "plus" => 43,
        "space" => 32,
        "tab" => 0xff09,
        "enter" | "return" => 0xff0d,
        "esc" | "escape" => 0xff1b,
        "backspace" => 0xff08,
        "delete" => 0xffff,
        "insert" => 0xff63,
        "home" => 0xff50,
        "end" => 0xff57,
        "left" => 0xff51,
        "up" => 0xff52,
        "right" => 0xff53,
        "down" => 0xff54,
        "pageup" => 0xff55,
        "pagedown" => 0xff56,
        s if s.starts_with('f') => s[1..]
            .parse::<i32>()
            .ok()
            .filter(|n| (1..=24).contains(n))
            .map(|n| 0xffbd + n)
            .ok_or_else(invalid)?,
        _ => return Err(invalid()),
    };
    result.push(n);
    Ok(result)
}
type Options<'a> = HashMap<&'a str, Value<'a>>;
type Results = HashMap<String, OwnedValue>;
type Error = Box<dyn std::error::Error + Send + Sync>;
const DESKTOP: &str = "org.freedesktop.portal.Desktop";
const PATH: &str = "/org/freedesktop/portal/desktop";
const REMOTE: &str = "org.freedesktop.portal.RemoteDesktop";
struct Session {
    conn: Connection,
    path: OwnedObjectPath,
}
async fn request<'a>(
    remote: &Proxy<'a>,
    method: &str,
    session: Option<&OwnedObjectPath>,
    mut opts: Options<'a>,
) -> Result<Results, Error> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let token = format!("periphon{}", NEXT.fetch_add(1, Ordering::Relaxed));
    let conn = remote.connection();
    let sender = conn
        .unique_name()
        .unwrap()
        .as_str()
        .trim_start_matches(':')
        .replace('.', "_");
    let path = format!("{PATH}/request/{sender}/{token}");
    let signal = Proxy::new(
        conn,
        DESKTOP,
        path.as_str(),
        "org.freedesktop.portal.Request",
    )
    .await?;
    let mut replies = signal.receive_signal("Response").await?;
    opts.insert("handle_token", Value::from(token));
    let requested: OwnedObjectPath = match session {
        None => remote.call(method, &opts).await?,
        Some(s) if method == "Start" => remote.call(method, &(s, "", opts)).await?,
        Some(s) => remote.call(method, &(s, opts)).await?,
    };
    if requested.as_str() != path {
        return Err(io::Error::other("Unexpected portal request").into());
    }
    let response = future::race(async { replies.next().await }, async {
        Timer::after(Duration::from_secs(90)).await;
        None
    })
    .await;
    let Some(msg) = response else {
        let _ = signal.call::<_, _, ()>("Close", &()).await;
        return Err(io::Error::other("Keyboard permission request timed out").into());
    };
    let (code, values): (u32, Results) = msg.body().deserialize()?;
    if code != 0 {
        return Err(io::Error::other("Keyboard access was not granted").into());
    }
    Ok(values)
}
impl Session {
    async fn start() -> Result<Self, Error> {
        let conn = Connection::session().await?;
        let remote = Proxy::new(&conn, DESKTOP, PATH, REMOTE).await?;
        let mut result = request(
            &remote,
            "CreateSession",
            None,
            Options::from([("session_handle_token", Value::from("periphon_keyboard"))]),
        )
        .await?;
        let value = result
            .remove("session_handle")
            .ok_or_else(|| io::Error::other("Missing keyboard session"))?;
        let path = match <&str>::try_from(&value) {
            Ok(path) => OwnedObjectPath::try_from(path)?,
            Err(_) => OwnedObjectPath::try_from(value)?,
        };
        request(
            &remote,
            "SelectDevices",
            Some(&path),
            Options::from([("types", Value::U32(1))]),
        )
        .await?;
        let result = request(&remote, "Start", Some(&path), Options::new()).await?;
        if !result
            .get("devices")
            .and_then(|v| u32::try_from(v).ok())
            .is_some_and(|v| v & 1 != 0)
        {
            return Err(io::Error::other("Keyboard access unavailable").into());
        }
        Ok(Self { conn, path })
    }
    async fn send(&self, chord: &[i32]) -> Result<(), Error> {
        let remote = Proxy::new(&self.conn, DESKTOP, PATH, REMOTE).await?;
        let key = |sym, state: u32| {
            let args = (self.path.clone(), Options::new(), sym, state);
            let remote = &remote;
            async move { remote.call::<_, _, ()>("NotifyKeyboardKeysym", &args).await }
        };
        let mut down = Vec::new();
        let mut result = Ok(());
        for &sym in chord {
            if let Err(e) = key(sym, 1).await {
                result = Err(e);
                break;
            }
            down.push(sym)
        }
        for &sym in down.iter().rev() {
            if let Err(e) = key(sym, 0).await {
                result = Err(e)
            }
        }
        Ok(result?)
    }
}
pub(super) fn run(chord: &str, target: &focus::Window) -> Result<(), Error> {
    static SESSION: OnceLock<Mutex<Option<Session>>> = OnceLock::new();
    let chord = keys(chord)?;
    let mut session = SESSION
        .get_or_init(Default::default)
        .try_lock()
        .map_err(|_| io::Error::other("Another shortcut is pending"))?;
    if session.is_none() {
        *session = Some(future::block_on(Session::start())?)
    }
    // Permission prompts and closing the overlay can change focus. Never send
    // the chord to a different document or an unrelated foreground window.
    for _ in 0..6 {
        if focus::current().as_ref() == Some(target) {
            let result = future::block_on(session.as_ref().unwrap().send(&chord));
            if result.is_err() {
                *session = None
            }
            return result;
        }
        std::thread::sleep(Duration::from_millis(40));
    }
    Err(io::Error::other("The original window no longer has focus. Reopen the ring there.").into())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires the isolated org.example.PeriphonTest application and a test keyboard portal"]
    fn sends_chord_to_focused_fixture() {
        let window = focus::current().expect("expected isolated fixture");
        assert_eq!(window.app, "org.example.periphontest");
        run("Ctrl+F", &window).unwrap();
    }
    #[test]
    fn parses_one_chord() {
        assert_eq!(keys(" Ctrl + Shift + T ").unwrap(), [0xffe3, 0xffe1, 116]);
        assert_eq!(keys("F12").unwrap(), [0xffc9]);
        for bad in ["", "Ctrl", "Ctrl+Ctrl+C", "Ctrl+C+V", "Alt+", "F25"] {
            assert!(keys(bad).is_err())
        }
    }
}
