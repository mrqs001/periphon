use super::client;
use serde_json::{Value, json};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Write},
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
};
pub fn home(var: &str, fallback: &str) -> PathBuf {
    std::env::var_os(var)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(fallback)
        })
}
fn dir() -> PathBuf {
    home("XDG_CONFIG_HOME", ".config").join("rune-headset")
}
pub fn lock(name: &str) -> io::Result<File> {
    fs::create_dir_all(dir())?;
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .mode(0o600)
        .read(true)
        .write(true)
        .open(dir().join(name))?;
    file.lock()?;
    Ok(file)
}
pub fn atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| io::Error::other("Invalid path"))?;
    fs::create_dir_all(parent)?;
    let mut f = tempfile::NamedTempFile::new_in(parent)?;
    f.write_all(bytes)?;
    f.as_file().sync_all()?;
    f.persist(path)?;
    Ok(())
}
pub fn read() -> io::Result<Value> {
    match fs::read(dir().join("preferences.json")) {
        Ok(bytes) => {
            let v = serde_json::from_slice::<Value>(&bytes)?;
            if !v.is_object() {
                return Err(io::Error::other("Invalid preferences"));
            }
            Ok(v)
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(json!({})),
        Err(e) => Err(e),
    }
}
pub fn merge(updates: Value) -> io::Result<()> {
    let _guard = lock("preferences.lock")?;
    let mut p = read()?;
    for (k, v) in updates.as_object().unwrap() {
        p[k] = v.clone()
    }
    atomic(&dir().join("preferences.json"), &serde_json::to_vec(&p)?)
}
pub const UNIT: &str = "rune-headset-reconnect.service";
pub fn active() -> bool {
    client("systemctl", &["--user", "is-active", "--quiet", UNIT]).is_ok()
}
pub fn configure(enabled: bool) -> io::Result<()> {
    let unit = home("XDG_CONFIG_HOME", ".config")
        .join("systemd/user")
        .join(UNIT);
    if !enabled {
        if unit.exists() {
            client("systemctl", &["--user", "disable", "--now", UNIT])?;
        }
        return Ok(());
    }
    let installed =
        home("XDG_DATA_HOME", ".local/share").join("rune-headset/current/runtime/periphon-worker");
    let exe = if installed.is_file() {
        installed
    } else {
        std::env::current_exe()?
    };
    let p = exe
        .to_str()
        .filter(|s| !s.chars().any(char::is_control))
        .ok_or_else(|| io::Error::other("Invalid install path"))?
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('%', "%%")
        .replace('$', "$$");
    atomic(&unit,format!("[Unit]\nDescription=Periphon headphone reconnect\n[Service]\nExecStart=\"{p}\" --reconnect\nRestart=on-failure\nRestartSec=8\n[Install]\nWantedBy=default.target\n").as_bytes())?;
    client("systemctl", &["--user", "daemon-reload"])?;
    client("systemctl", &["--user", "enable", "--now", UNIT])?;
    Ok(())
}
