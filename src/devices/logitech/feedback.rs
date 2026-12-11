//! Per-device desktop preference. The mouse acknowledges each played waveform.
use crate::{
    devices::logitech::hidpp::Device,
    linux::preferences::{atomic, home},
};
use serde_json::{Value, json};
use std::{fs, io, path::PathBuf};
const PATTERNS: &[(i8, &str)] = &[
    (-1, "Off"),
    (1, "Tick"),
    (4, "Soft click"),
    (2, "Click"),
    (6, "Vibration"),
    (7, "Multiple clicks"),
];
fn path(d: &Device) -> PathBuf {
    home("XDG_CONFIG_HOME", ".config")
        .join("periphon/devices")
        .join(&d.id)
        .join("ring-feedback.json")
}
pub fn selected(d: &Device) -> io::Result<i8> {
    let value = match fs::read(path(d)) {
        Ok(bytes) => serde_json::from_slice::<i8>(&bytes)?,
        Err(e) if e.kind() == io::ErrorKind::NotFound => 1,
        Err(e) => return Err(e),
    };
    if !PATTERNS.iter().any(|(i, _)| *i == value) {
        return Err(io::Error::other("Invalid saved haptic pattern"));
    }
    Ok(value)
}
pub fn descriptor(d: &Device) -> io::Result<Value> {
    Ok(
        json!({"type":"choice","page":"actions","group":"Actions Ring","label":"Hover feedback","id":"ring-feedback","value":selected(d)?,"options":PATTERNS.iter().map(|(i,label)|json!({"value":i,"label":label})).collect::<Vec<_>>()}),
    )
}
pub fn play(d: &mut Device, pattern: i8) -> io::Result<()> {
    if pattern >= 0 && d.io.call(0x19b0, 4, &[pattern as u8])?[0] != pattern as u8 {
        return Err(io::Error::other("Mouse did not confirm the haptic pattern"));
    }
    Ok(())
}
pub fn set(d: &mut Device, v: &Value) -> io::Result<()> {
    if !d.model.ring || !d.same_unit() || !crate::devices::accepts(&descriptor(d)?, v) {
        return Err(io::Error::other("Haptic pattern unavailable"));
    }
    let pattern = v.as_i64().unwrap() as i8;
    play(d, pattern)?;
    atomic(&path(d), &serde_json::to_vec(&pattern)?)?;
    if selected(d)? != pattern {
        return Err(io::Error::other("Could not save haptic feedback"));
    }
    Ok(())
}
