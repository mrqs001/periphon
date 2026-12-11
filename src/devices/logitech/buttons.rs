use super::{hidpp::Endpoint, mouse::BUTTONS};
use serde_json::{Value, json};
use std::io;
const NAMES: &[(u16, &str)] = &[
    (0x50, "Left click"),
    (0x51, "Right click"),
    (0x52, "Middle button"),
    (0x53, "Back button"),
    (0x56, "Forward button"),
    (0xc3, "Gesture button"),
    (0xc4, "Wheel mode button"),
];
pub fn read(d: &mut Endpoint) -> Vec<Value> {
    let Ok(count) = d.call(BUTTONS, 0, &[]) else {
        return vec![];
    };
    let mut keys = vec![];
    for i in 0..count[0].min(64) {
        if let Ok(p) = d.call(BUTTONS, 1, &[i]) {
            let cid = u16::from_be_bytes([p[0], p[1]]);
            if let Some((_, label)) = NAMES.iter().find(|t| t.0 == cid) {
                keys.push((cid, *label, p[6], p[7]));
            }
        }
    }
    let mut out = vec![];
    for &(cid, label, _, mask) in &keys {
        if cid < 0x52 || mask == 0 {
            continue;
        }
        let Ok(p) = d.call(BUTTONS, 2, &cid.to_be_bytes()) else {
            continue;
        };
        if p[..2] != cid.to_be_bytes() || p[2] & 5 != 0 {
            continue;
        }
        let mapped = u16::from_be_bytes([p[3], p[4]]);
        let current = if mapped == 0 { cid } else { mapped };
        let options = keys
            .iter()
            .filter(|(k, _, group, _)| {
                *k == cid || (1..=8).contains(group) && mask & (1 << (group - 1)) != 0
            })
            .map(|(v, n, _, _)| json!({"value":v,"label":n}))
            .collect::<Vec<_>>();
        if options.len() > 1 && options.iter().any(|o| o["value"] == current) {
            out.push(json!({"id":format!("button-{cid}"),"group":"Button actions","label":label,"type":"choice","page":"actions","value":current,"options":options}));
        }
    }
    out
}
pub fn write(d: &mut Endpoint, key: &str, v: &Value) -> io::Result<()> {
    let cid = key
        .strip_prefix("button-")
        .and_then(|s| s.parse::<u16>().ok())
        .filter(|i| *i >= 0x52 && NAMES.iter().any(|t| t.0 == *i))
        .ok_or_else(|| io::Error::other("Invalid button"))?;
    let [h, l] = cid.to_be_bytes();
    let target = u16::try_from(v.as_u64().unwrap_or(u64::MAX))
        .map_err(io::Error::other)?
        .to_be_bytes();
    d.call(BUTTONS, 3, &[h, l, 0, target[0], target[1]])?;
    Ok(())
}
