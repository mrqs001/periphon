use super::hidpp::Endpoint;
use serde_json::{Value, json};
use std::io;
const DPI: u16 = 0x2201;
fn shift(d: &mut Endpoint) -> io::Result<(u16, u8)> {
    if d.feature(0x2111).is_ok() {
        Ok((0x2111, 1))
    } else {
        d.feature(0x2110)?;
        Ok((0x2110, 0))
    }
}
const WHEEL: u16 = 0x2121;
const THUMB: u16 = 0x2150;
pub const BUTTONS: u16 = 0x1b04;
pub const RING: u16 = 0x01a0;
fn toggle(id: &str, label: &str, value: bool) -> Value {
    json!({"type":"toggle","id":id,"label":label,"group":"Scrolling","value":value})
}
pub fn read(d: &mut Endpoint) -> Vec<Value> {
    let mut out = vec![];
    if let (Ok(l), Ok(s)) = (d.call(DPI, 1, &[0]), d.call(DPI, 2, &[0])) {
        let word = |a: &[u8], i: usize| u16::from_be_bytes([a[i], a[i + 1]]);
        let (min, marker, max, n) = (word(&l, 1), word(&l, 3), word(&l, 5), word(&s, 1));
        let n = if n == 0 { word(&s, 3) } else { n };
        if marker > 0xe000 && (min..=max).contains(&n) {
            out.push(json!({"id":"dpi","label":"Pointer sensitivity","group":"Pointer","type":"range","min":min,"max":max,"step":marker-0xe000,"unit":"DPI","value":n}));
        }
    }
    if let Ok((f, get)) = shift(d)
        && let Ok(b) = d.call(f, get, &[])
    {
        if matches!(b[0], 1 | 2) {
            out.push(json!({"id":"scroll-ratchet","label":"Wheel mode","group":"Scrolling","type":"choice","value":b[0],"options":[{"value":1,"label":"Free spin"},{"value":2,"label":"Ratchet"}]}));
        }
        if f == 0x2111
            && b.len() >= 3
            && (1..=100).contains(&b[2])
            && d.call(f, 0, &[]).is_ok_and(|caps| caps[0] & 1 != 0)
        {
            out.push(json!({"id":"scroll-force","label":"Ratchet force","group":"Scrolling","type":"range","min":1,"max":100,"step":1,"unit":"%","value":b[2]}));
        }
        if b[1] > 0 {
            out.push(json!({"id":"smart-shift","label":"SmartShift sensitivity","group":"Scrolling","type":"range","min":1,"max":50,"step":1,"value":b[1].min(50)}));
        }
    }
    if let Ok(b) = d.call(WHEEL, 1, &[]) {
        out.push(toggle(
            "hires-smooth-resolution",
            "High-resolution scrolling",
            b[0] & 2 != 0,
        ));
        out.push(toggle(
            "hires-smooth-invert",
            "Reverse vertical scrolling",
            b[0] & 4 != 0,
        ));
    }
    if let Ok(b) = d.call(THUMB, 1, &[]) {
        out.push(toggle(
            "thumb-scroll-invert",
            "Reverse thumb wheel",
            b[1] & 1 != 0,
        ));
    }
    out.extend(super::buttons::read(d));
    out
}
pub fn write(d: &mut Endpoint, key: &str, v: &Value) -> io::Result<()> {
    if key.starts_with("button-") {
        return super::buttons::write(d, key, v);
    }
    match key {
        "dpi" => {
            let [h, l] = (v.as_u64().unwrap_or_default() as u16).to_be_bytes();
            d.call(DPI, 3, &[0, h, l])?;
        }
        "scroll-ratchet" | "smart-shift" | "scroll-force" => {
            let (f, get) = shift(d)?;
            let status = d.call(f, get, &[])?;
            let n = v.as_u64().unwrap_or_default() as u8;
            let mut data = if f == 0x2111 {
                status[..3].to_vec()
            } else {
                status[..2].to_vec()
            };
            match key {
                "scroll-ratchet" => data[0] = n,
                "scroll-force" if f == 0x2111 => data[2] = n,
                "smart-shift" => data[1] = if n == 50 { 255 } else { n },
                _ => return Err(io::Error::other("Wheel force unavailable")),
            }
            d.call(f, get + 1, &data)?;
        }
        "hires-smooth-resolution" | "hires-smooth-invert" => {
            let b = d.call(WHEEL, 1, &[])?;
            let mask = if key == "hires-smooth-resolution" {
                2
            } else {
                4
            };
            d.call(
                WHEEL,
                2,
                &[(b[0] & !mask) | if v == true { mask } else { 0 }],
            )?;
        }
        "thumb-scroll-invert" => {
            let b = d.call(THUMB, 1, &[])?;
            d.call(THUMB, 2, &[b[0], (b[1] & !1) | u8::from(v == true)])?;
        }
        _ => return Err(io::Error::other("Unknown mouse control")),
    }
    Ok(())
}
pub fn ring_reporting(d: &mut Endpoint, enable: bool) -> io::Result<()> {
    let before = d.call(BUTTONS, 2, &RING.to_be_bytes())?;
    if before[..2] != RING.to_be_bytes() {
        return Err(io::Error::other("The ring button is unavailable"));
    }
    // Bits 0/1 are temporary diversion and its change-valid flag. Leave
    // persistent diversion and existing button mappings untouched.
    d.call(BUTTONS, 3, &[1, 0xa0, 2 | u8::from(enable), 0, 0])?;
    let after = d.call(BUTTONS, 2, &RING.to_be_bytes())?;
    if after[2] & 1 != u8::from(enable) {
        return Err(io::Error::other(
            "The ring button did not confirm the change",
        ));
    }
    d.ring_index = if enable {
        Some(d.feature(BUTTONS)?)
    } else {
        None
    };
    Ok(())
}
