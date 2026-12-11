//! Only a completed scan of the device's own provider advances its counter.
//! The last reading is for display only. Never cache a device handle here.
use serde_json::Value;

const MISS_LIMIT: u8 = 3;

#[derive(Default)]
pub struct Reading {
    value: Value,
    misses: u8,
}

impl Reading {
    fn new(value: Value) -> Self {
        Self { value, misses: 0 }
    }

    fn keep_after_miss(&mut self) -> bool {
        self.misses += 1;
        if self.misses >= MISS_LIMIT {
            return false;
        }
        self.value["stale"] = Value::Bool(true);
        true
    }

    // The dedicated headset service also publishes disconnected snapshots,
    // which carry reconnect settings and Bluetooth errors for the picker.
    pub fn headset(&mut self, state: Value, disconnected_by_user: bool) -> &Value {
        let changed = state["address"].is_string() && state["address"] != self.value["address"];
        let missed = self.value["connected"] == true
            && state["connected"] != true
            && !disconnected_by_user
            && !changed;
        if !missed || !self.keep_after_miss() {
            *self = Self::new(state);
        }
        &self.value
    }
}

#[derive(Default)]
pub(super) struct Devices(Vec<Reading>);

impl Devices {
    pub fn scan(&mut self, mut fresh: Vec<Value>) {
        // Keep existing devices in place across misses and receiver reordering.
        self.0.retain_mut(|reading| {
            let next = fresh
                .iter()
                .position(|v| v["id"] == reading.value["id"])
                .map(|index| fresh.remove(index));
            if let Some(value) = next {
                *reading = Reading::new(value);
                true
            } else {
                reading.keep_after_miss()
            }
        });
        self.0.extend(fresh.into_iter().map(Reading::new));
    }

    pub fn rows(&self) -> impl Iterator<Item = &Value> {
        self.0.iter().map(|reading| &reading.value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn misses_are_consecutive_and_scoped_to_one_device() {
        let mut devices = Devices::default();
        let keys = json!({"id":"keys","connected":true,"battery":50});
        let mouse = json!({"id":"mouse","connected":true});
        devices.scan(vec![keys.clone(), mouse.clone()]);
        for _ in 0..2 {
            devices.scan(vec![mouse.clone()]);
            let rows = devices.rows().collect::<Vec<_>>();
            assert_eq!(rows[0]["id"], "keys");
            assert_eq!(rows[0]["battery"], 50);
            assert_eq!(rows[0]["stale"], true);
            assert_eq!(rows[1], &mouse);
        }
        let awake = json!({"id":"keys","connected":true,"battery":49});
        devices.scan(vec![mouse.clone(), awake.clone()]);
        assert_eq!(devices.rows().next(), Some(&awake));
        devices.scan(vec![]);
        devices.scan(vec![mouse.clone()]);
        assert_eq!(devices.rows().count(), 2);
        devices.scan(vec![mouse.clone()]);
        assert_eq!(devices.rows().collect::<Vec<_>>(), [&mouse]);
        devices.scan(vec![keys.clone()]);
        assert_eq!(devices.rows().last(), Some(&keys));
    }

    #[test]
    fn headset_misses_expire_but_disconnect_and_replacement_are_immediate() {
        let mut reading = Reading::default();
        let online = json!({"connected":true,"address":"one"});
        let offline = json!({"connected":false,"address":"one","paired":true});
        assert_eq!(reading.headset(offline.clone(), false), &offline);
        reading.headset(online.clone(), false);
        for _ in 0..2 {
            assert_eq!(reading.headset(offline.clone(), false)["stale"], true);
        }
        assert_eq!(reading.headset(online.clone(), false), &online);
        for _ in 0..2 {
            assert_eq!(reading.headset(offline.clone(), false)["stale"], true);
        }
        assert_eq!(reading.headset(offline.clone(), false), &offline);
        reading.headset(online.clone(), false);
        assert_eq!(reading.headset(offline.clone(), true), &offline);
        reading.headset(online, false);
        let other = json!({"connected":false,"address":"two"});
        assert_eq!(reading.headset(other.clone(), false), &other);
    }
}
