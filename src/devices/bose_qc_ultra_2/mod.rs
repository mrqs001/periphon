//! Bose QuietComfort Ultra Headphones (2nd Gen), BMAP product 0x4082.
mod channel;
mod profiles;
use channel::{Channel, Key};
use profiles::{Catalogue, valid};
use serde_json::{Value, json};
use std::{collections::BTreeMap, io};
const FIELDS: &[(Key, &str, &str)] = &[
    ((31, 3), "mode", "Listening mode"),
    ((31, 10), "spatial", "Immersive audio"),
    ((1, 24), "auto_pause", "Auto play/pause"),
    ((1, 27), "auto_answer", "Auto-answer calls"),
    ((31, 5), "remember_mode", "Remember last mode"),
    ((1, 10), "multipoint", "Multipoint"),
    ((1, 9), "shortcut", "Volume strip shortcut"),
    ((1, 3), "voice_prompts", "Connection voice prompts"),
    ((1, 11), "self_voice", "Self voice on calls"),
    ((1, 4), "standby", "Automatic power-off"),
    ((31, 8), "favorites", "Favorite"),
];
const SHORT: &[(u16, &str)] = &[
    (1, "Voice assistant"),
    (3, "Battery level"),
    (14, "Off"),
    (16, "Spotify"),
    (19, "Immersive audio"),
];
const STANDBY: &[(u16, &str)] = &[
    (0, "Never"),
    (5, "5 minutes"),
    (20, "20 minutes"),
    (40, "40 minutes"),
    (60, "1 hour"),
    (180, "3 hours"),
    (1440, "24 hours"),
];
fn names(c: &Catalogue) -> BTreeMap<u8, String> {
    let presets = ["Quiet", "Aware", "Immersion", "Cinema"];
    let mut names = BTreeMap::new();
    for (&i, p) in c {
        let n = profiles::name(p);
        if i < 4 || p[4] == 1 && !n.is_empty() {
            names.insert(
                i,
                if n.is_empty() {
                    presets[i as usize].into()
                } else {
                    n
                },
            );
        }
    }
    if names.is_empty() {
        for (i, n) in presets.iter().enumerate() {
            names.insert(i as _, n.to_string());
        }
    }
    names
}
fn opts(values: &[(u16, &str)]) -> Vec<Value> {
    values
        .iter()
        .map(|(v, n)| json!({"value":v,"label":n}))
        .collect()
}
fn controls(k: Key, id: &str, label: &str, p: &[u8], c: &Catalogue) -> Vec<Value> {
    let mut out = vec![];
    let group = if matches!(k, (31, 3) | (31, 10)) {
        "Listening"
    } else {
        "Preferences"
    };
    let toggle = |id: &str, label: &str, v: bool| json!({"id":id,"label":label,"group":group,"type":"toggle","value":v});
    let choice = |id: &str, label: &str, v: u16, o: Vec<Value>| json!({"id":id,"label":label,"group":group,"type":"choice","value":v,"options":o});
    match (id, p) {
        ("mode", [v]) => {
            let n = names(c);
            if n.contains_key(v) || *v == 255 {
                out.push(choice(
                    id,
                    label,
                    *v as _,
                    n.into_iter()
                        .map(|(v, n)| json!({"value":v,"label":n}))
                        .collect(),
                ));
            }
        }
        ("spatial", p) if valid(p) => {
            out.push(choice(
                id,
                label,
                p[2] as _,
                opts(&[(0, "Off"), (1, "Still"), (2, "Motion")]),
            ));
            out.push(toggle("noise_control", "Noise control", p[4] == 1));
            if p[4] == 1 && p[1] == 0 && p[3] == 0 {
                out.push(json!({"id":"noise_level","label":"Noise cancellation","group":group,"type":"range","min":0,"max":10,"value":10-p[0]}));
            }
            out.push(toggle("wind_block", "WindBlock", p[3] == 1));
        }
        ("auto_pause" | "auto_answer" | "remember_mode", [v @ 0..=1]) => {
            out.push(toggle(id, label, *v == 1))
        }
        ("multipoint", [v]) if v & 2 != 0 => out.push(toggle(id, label, v & 1 != 0)),
        ("shortcut", p) if matches!(p.len(), 7 | 11) && p[..2] == [128, 9] => {
            let mut mask = u32::from_be_bytes(p[3..7].try_into().unwrap());
            if p.len() == 11 {
                mask &= !u32::from_be_bytes(p[7..].try_into().unwrap())
            }
            let o = opts(SHORT)
                .into_iter()
                .filter(|o| mask & (1 << o["value"].as_u64().unwrap()) != 0)
                .collect::<Vec<_>>();
            if o.iter().any(|o| o["value"] == p[2]) {
                out.push(choice(id, label, p[2] as _, o));
            }
        }
        ("voice_prompts", p) if p.len() == 7 && p[6] <= 1 => {
            out.push(toggle(id, label, p[0] & 32 != 0));
            out.push(toggle(
                "battery_prompt",
                "Announce battery at startup",
                p[6] == 1,
            ));
        }
        ("self_voice", [0..=1, v, mask]) => {
            let o = opts(&[(0, "Off"), (3, "Low"), (2, "Medium"), (1, "High")])
                .into_iter()
                .filter(|o| mask & (1 << o["value"].as_u64().unwrap()) != 0)
                .collect::<Vec<_>>();
            if o.iter().any(|o| o["value"] == *v) {
                out.push(choice(id, label, *v as _, o));
            }
        }
        ("standby", p) if matches!(p.len(), 1 | 3) => {
            let v = u16::from_le_bytes([p[0], p.get(2).copied().unwrap_or(0)]);
            if STANDBY.iter().any(|o| o.0 == v) {
                out.push(choice(id, label, v, opts(STANDBY)));
            }
        }
        ("favorites", [11, h, l]) => {
            let mask = u16::from_be_bytes([*h, *l]);
            for (i, n) in names(c) {
                out.push(toggle(
                    &format!("favorite_{i}"),
                    &format!("Favorite · {n}"),
                    mask & (1 << i) != 0,
                ));
            }
        }
        _ => {}
    }
    out
}
pub struct Session {
    channel: Channel,
    firmware: String,
}
impl Session {
    pub fn open(addr: &str) -> io::Result<Self> {
        let mut channel = Channel::connect(addr)?;
        let firmware = String::from_utf8_lossy(&channel.get((0, 5)).unwrap_or_default())
            .trim_matches('\0')
            .to_string();
        Ok(Self { channel, firmware })
    }
    pub fn snapshot(&mut self) -> io::Result<Value> {
        let c = self.channel.catalogue().unwrap_or_default();
        let mut info = json!({"firmware":self.firmware});
        let mut ctls = vec![];
        for &(k, id, label) in FIELDS {
            if let Ok(p) = self.channel.get(k) {
                ctls.extend(controls(k, id, label, &p, &c));
                if k == (31, 10)
                    && valid(&p)
                    && let Some(editor) = profiles::editor(&c)
                {
                    info["mode_editor"] = editor;
                }
            }
        }
        if ctls.is_empty() {
            return Err(io::Error::other("No headphone settings available"));
        }
        if let Some(b) = self
            .channel
            .get((2, 2))
            .ok()
            .and_then(|b| b.first().copied())
            .filter(|b| *b <= 100)
        {
            info["battery"] = json!(b)
        }
        if let Some(p) = c.get(&1) {
            info["active_sense"] = json!(if p[43] == 1 { "On" } else { "Off" })
        }
        let mut sources = BTreeMap::new();
        if let Ok(list) = self.channel.get((4, 4))
            && !list.is_empty()
            && list.len() <= 37
        {
            for addr in list[1..].as_chunks::<6>().0 {
                if let Ok(p) = self.channel.exchange((4, 5), 1, addr)
                    && p.len() > 9
                    && p.starts_with(addr)
                {
                    let name = String::from_utf8_lossy(&p[9..])
                        .trim_end_matches('\0')
                        .chars()
                        .filter(|c| !c.is_control())
                        .collect::<String>();
                    if !name.is_empty() {
                        sources.insert(addr.to_vec(), name);
                    }
                }
            }
        }
        if !sources.is_empty() {
            info["sources"] = json!(sources.values().cloned().collect::<Vec<_>>().join(", "));
        }
        if let Ok(p) = self.channel.get((5, 1))
            && p.len() >= 3
        {
            info["source"] = json!(match p[2] {
                0 => "Idle",
                1 => sources
                    .get(p.get(3..9).unwrap_or_default())
                    .map(String::as_str)
                    .unwrap_or("Bluetooth"),
                2 => "AUX",
                _ => "Unknown",
            });
        }
        Ok(json!({"controls":ctls,"info":info,"ready":true}))
    }
    pub fn set(&mut self, key: &str, v: &Value) -> io::Result<()> {
        let custom = matches!(key, "create_mode" | "update_mode");
        let c = if custom || key == "mode" || key.starts_with("favorite_") {
            self.channel.catalogue()?
        } else {
            Catalogue::new()
        };
        if custom {
            let payload = profiles::save(&c, key, v, &self.channel.get((31, 10))?)?;
            if !profiles::matches(&c[&payload[0]], &payload) {
                self.channel.exchange((31, 6), 2, &payload)?;
            }
            if !self
                .channel
                .catalogue()?
                .get(&payload[0])
                .is_some_and(|p| profiles::matches(p, &payload))
            {
                return Err(io::Error::other("Mode readback failed"));
            }
            return Ok(());
        }
        let target = match key {
            "noise_level" | "noise_control" | "wind_block" => "spatial",
            "battery_prompt" => "voice_prompts",
            k if k.starts_with("favorite_") => "favorites",
            k => k,
        };
        let &(k, id, label) = FIELDS
            .iter()
            .find(|f| f.1 == target)
            .ok_or_else(|| io::Error::other("Unknown setting"))?;
        let mut p = self.channel.get(k)?;
        let ctl = controls(k, id, label, &p, &c)
            .into_iter()
            .find(|c| c["id"] == key)
            .ok_or_else(|| io::Error::other("Setting unavailable"))?;
        if !super::accepts(&ctl, v) {
            return Err(io::Error::other("Value unavailable"));
        }
        if ctl["value"] == *v {
            return Ok(());
        }
        let n = v.as_u64().unwrap_or_else(|| u64::from(v == true)) as u16;
        let op = if key == "mode" { 5 } else { 2 };
        match key {
            "mode" => p = vec![n as _, 1],
            "spatial" => p[2] = n as _,
            "noise_level" => p[0] = 10 - n as u8,
            "noise_control" => p[4] = n as _,
            "wind_block" => p[3] = n as _,
            "shortcut" => {
                p.truncate(3);
                p[2] = n as _
            }
            "voice_prompts" => p = vec![(p[0] & 31) | ((n as u8) << 5), p[6]],
            "battery_prompt" => p = vec![p[0] & 63, n as _],
            "self_voice" => p = vec![p[0], n as _],
            "standby" if n > 255 => p = n.to_le_bytes().to_vec(),
            x if x.starts_with("favorite_") => {
                let bit = 1u16 << x[9..].parse::<u8>().map_err(io::Error::other)?;
                let mask = u16::from_be_bytes([p[1], p[2]]);
                p[1..].copy_from_slice(
                    &(if n != 0 { mask | bit } else { mask & !bit }).to_be_bytes(),
                );
            }
            _ => p = vec![n as _],
        }
        self.channel.exchange(k, op, &p)?;
        if !controls(k, id, label, &self.channel.get(k)?, &c)
            .iter()
            .any(|b| b["id"] == key && b["value"] == *v)
        {
            return Err(io::Error::other("Headphone readback failed"));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unknown_reports_and_overridden_controls_stay_hidden() {
        let c = Catalogue::new();
        let pick = |p: &[u8]| controls((31, 10), "spatial", "Immersive audio", p, &c);
        assert!(pick(&[1, 0, 8, 0, 1]).is_empty());
        assert!(
            pick(&[0, 0, 0, 0, 1])
                .iter()
                .any(|c| c["id"] == "noise_level" && c["value"] == 10)
        );
        assert!(
            pick(&[0, 0, 0, 1, 1])
                .iter()
                .all(|c| c["id"] != "noise_level")
        );
        assert!(controls((31, 8), "favorites", "Favorite", &[5, 0, 3], &c).is_empty());
    }
}
