use super::hidpp::Endpoint;
use serde_json::{Value, json};
use std::io;
const LIGHT: u16 = 0x1982;
const TIMES: [(&str, &str); 3] = [
    ("backlight_duration_hands_out", "Timeout with hands away"),
    ("backlight_duration_hands_in", "Timeout with hands near"),
    ("backlight_duration_powered", "Timeout on external power"),
];
fn host(d: &mut Endpoint) -> u8 {
    d.call(0x1815, 0, &[])
        .ok()
        .and_then(|b| b.get(3).copied())
        .unwrap_or(0xff)
}
pub fn read(d: &mut Endpoint) -> Vec<Value> {
    let mut out = vec![];
    let slot = host(d);
    if let Ok(b) = d.call(0x40a3, 0, &[slot])
        && b[1] <= 1
    {
        out.push(json!({"id":"fn-swap","label":"Use media keys without Fn","type":"toggle","group":"Keys","value":b[1]!=0}));
    }
    if let Ok(b) = d.call(LIGHT, 0, &[]) {
        let mut opts = vec![json!({"label":"Off","value":0})];
        for (v, label, mask) in [(1, "Automatic", 8), (2, "Temporary", 16), (3, "Manual", 32)] {
            if b[2] & mask != 0 {
                opts.push(json!({"label":label,"value":v}));
            }
        }
        let mode = if b[0] == 0 { 0 } else { (b[1] >> 3) & 3 };
        if opts.iter().any(|o| o["value"] == mode) {
            out.push(json!({"id":"backlight","label":"Backlight mode","type":"choice","group":"Backlight","value":mode,"options":opts}));
        }
        for (i, (key, label)) in TIMES.iter().enumerate() {
            let off = 6 + 2 * i;
            let val = u32::from(u16::from_le_bytes([b[off], b[off + 1]])) * 5;
            if (5..=600).contains(&val) {
                out.push(json!({"id":key,"label":label,"group":"Backlight","type":"range","min":5,"max":600,"step":5,"unit":"s","value":val}));
            }
        }
        if mode == 3 && b[5] <= 7 {
            out.push(json!({"id":"backlight_level","label":"Manual brightness","group":"Backlight","type":"range","min":0,"max":7,"step":1,"value":b[5]}));
        }
    }
    if let Ok(p) = d.call(0x4531, 0, &[])
        && p[0] & 2 != 0
    {
        let mut options = vec![];
        for i in 0..p[2].min(16) {
            if let Ok(desc) = d.call(0x4531, 1, &[i]) {
                let bits = u16::from_be_bytes([desc[2], desc[3]]);
                let labels = [
                    (0x400, "Linux"),
                    (0x100, "Windows"),
                    (0x2000, "macOS"),
                    (0x4000, "iOS"),
                    (0x1000, "Android"),
                    (0x800, "ChromeOS"),
                ]
                .into_iter()
                .filter(|(bit, _)| bits & bit != 0)
                .map(|(_, n)| n)
                .collect::<Vec<_>>();
                if !labels.is_empty() && !options.iter().any(|o: &Value| o["value"] == desc[0]) {
                    options.push(json!({"value":desc[0],"label":labels.join(" / ")}));
                }
            }
        }
        if options.iter().any(|v| v["value"] == p[6]) {
            out.push(json!({"id":"multiplatform","label":"Keyboard layout","group":"Keys","type":"choice","options":options,"value":p[6]}));
        }
    }
    out
}
pub fn write(d: &mut Endpoint, key: &str, v: &Value) -> io::Result<()> {
    if key == "multiplatform" {
        d.call(0x4531, 3, &[0xff, v.as_u64().unwrap_or_default() as u8])?;
        return Ok(());
    }
    if key == "fn-swap" {
        let slot = host(d);
        d.call(0x40a3, 1, &[slot, u8::from(v == true)])?;
        return Ok(());
    }
    let b = d.call(LIGHT, 0, &[])?;
    let mut data = vec![b[0], b[1], 0xff, b[5]];
    data.extend_from_slice(&b[6..12]);
    let n = v
        .as_u64()
        .ok_or_else(|| io::Error::other("Invalid keyboard setting"))?;
    if key == "backlight" {
        data[0] = u8::from(n != 0);
        if n != 0 {
            data[1] = (data[1] & 7) | ((n as u8) << 3)
        }
    } else if key == "backlight_level" {
        data[3] = n as u8
    } else if let Some(i) = TIMES.iter().position(|(id, _)| *id == key) {
        data[4 + 2 * i..6 + 2 * i].copy_from_slice(&((n / 5) as u16).to_le_bytes());
    } else {
        return Err(io::Error::other("Unknown keyboard setting"));
    }
    if data[1] >> 3 != 3 {
        data[3] = 0
    }
    d.call(LIGHT, 1, &data)?;
    Ok(())
}
