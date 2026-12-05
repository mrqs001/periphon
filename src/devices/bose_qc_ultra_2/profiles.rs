use serde_json::{Value, json};
use std::{collections::BTreeMap, io};
pub type Catalogue = BTreeMap<u8, Vec<u8>>;
const NAMES: [(&str, u8); 12] = [
    ("Commute", 7),
    ("Outdoor", 8),
    ("Workout", 9),
    ("Home", 10),
    ("Work", 11),
    ("Music", 12),
    ("Focus", 13),
    ("Relax", 14),
    ("Flight", 15),
    ("Gym", 19),
    ("Walk", 21),
    ("Podcast", 28),
];
pub fn name(p: &[u8]) -> String {
    String::from_utf8_lossy(p[6..38].split(|c| *c == 0).next().unwrap_or_default()).into_owned()
}
fn sound(p: &[u8]) -> Vec<u8> {
    [&p[42..45], &p[46..48]].concat()
}
pub fn valid(s: &[u8]) -> bool {
    matches!(s, [0..=10, 0..=1, 0..=2, 0..=1, 0..=1])
}
fn revision(p: &[u8]) -> String {
    p.iter().map(|b| format!("{b:02x}")).collect()
}
pub fn editor(c: &Catalogue) -> Option<Value> {
    if !(0..11).all(|i| {
        c.get(&i).is_some_and(|p| {
            p.len() == 48 && p[0] == i && p[3] <= 1 && p[4] <= 1 && valid(&sound(p))
        })
    }) {
        return None;
    }
    let mut profiles = vec![];
    let mut free = 0;
    for (&slot, p) in c.range(4..) {
        match &p[3..5] {
            [1, 0] => free += 1,
            [1, 1] => profiles.push(json!({"slot":slot,"name":name(p),"revision":revision(p)})),
            _ => {}
        }
    }
    Some(
        json!({"profiles":profiles,"free_slots":free,"suggested_names":NAMES.iter().filter(|(n,_)|!c.values().any(|r|name(r).eq_ignore_ascii_case(n))).map(|(n,_)|*n).collect::<Vec<_>>()}),
    )
}
pub fn save(c: &Catalogue, key: &str, v: &Value, s: &[u8]) -> io::Result<Vec<u8>> {
    if editor(c).is_none() || !valid(s) {
        return Err(io::Error::other("Incomplete headphone mode catalogue"));
    }
    let mut out = vec![0; 35];
    if key == "create_mode" {
        let n = v.as_str().unwrap_or("").trim();
        if n.is_empty()
            || n.len() > 31
            || n.chars().any(char::is_control)
            || ["none", "custom"].contains(&n.to_lowercase().as_str())
            || c.values()
                .any(|r| name(r).to_lowercase() == n.to_lowercase())
        {
            return Err(io::Error::other(
                "Choose a unique mode name of up to 31 UTF-8 bytes",
            ));
        }
        out[0] = *c
            .range(4..)
            .find(|(_, p)| p[3..5] == [1, 0])
            .ok_or_else(|| io::Error::other("No free custom mode slots"))?
            .0;
        out[2] = NAMES.iter().find(|(k, _)| *k == n).map_or(0, |(_, v)| *v);
        out[3..3 + n.len()].copy_from_slice(n.as_bytes());
    } else {
        let slot = v["slot"]
            .as_u64()
            .filter(|i| (4..=10).contains(i))
            .ok_or_else(|| io::Error::other("Select a saved mode"))? as u8;
        let p = &c[&slot];
        if p[3..5] != [1, 1] || v["name"] != name(p) || v["revision"] != revision(p) {
            return Err(io::Error::other("This mode changed. Select it again"));
        }
        out[..3].copy_from_slice(&p[..3]);
        out[3..].copy_from_slice(&p[6..38]);
    }
    out.extend(s);
    Ok(out)
}
pub fn matches(p: &[u8], payload: &[u8]) -> bool {
    p.len() == 48
        && payload.len() == 40
        && p[3..5] == [1, 1]
        && p[..3] == payload[..3]
        && p[6..38] == payload[3..35]
        && sound(p) == payload[35..]
}

#[cfg(test)]
mod tests {
    use super::*;
    fn catalogue() -> Catalogue {
        (0..11)
            .map(|id| {
                let mut p = vec![0; 48];
                p[0] = id;
                p[3] = u8::from(id >= 4);
                (id, p)
            })
            .collect()
    }
    #[test]
    fn custom_slot_requires_complete_catalogue_and_current_revision() {
        let mut c = catalogue();
        let sound = [2, 0, 1, 0, 1];
        let payload = save(&c, "create_mode", &json!("Focus"), &sound).unwrap();
        assert_eq!(payload[0], 4);
        assert_eq!(payload[2], 13);
        let p = c.get_mut(&4).unwrap();
        p[4] = 1;
        p[1..3].copy_from_slice(&payload[1..3]);
        p[6..38].copy_from_slice(&payload[3..35]);
        p[42..45].copy_from_slice(&sound[..3]);
        p[46..48].copy_from_slice(&sound[3..]);
        assert!(matches(p, &payload));
        let selected = editor(&c).unwrap()["profiles"][0].clone();
        assert!(save(&c, "update_mode", &selected, &sound).is_ok());
        c.get_mut(&4).unwrap()[42] = 5;
        assert!(save(&c, "update_mode", &selected, &sound).is_err());
        c.remove(&8);
        assert!(save(&c, "create_mode", &json!("Work"), &sound).is_err());
    }
}
