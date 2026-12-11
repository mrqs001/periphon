//! Device registration, control validation and provider interfaces.
pub mod haptics;
pub mod input_worker;
pub mod presence;
use serde_json::Value;
use std::io;
pub mod bose_qc_ultra_2;
pub fn accepts(ctl: &Value, v: &Value) -> bool {
    match ctl["type"].as_str() {
        Some("toggle") => v.is_boolean(),
        Some("range") => v.as_i64().is_some_and(|x| {
            let low = ctl["min"].as_i64().unwrap_or(0);
            let step = ctl["step"].as_i64().unwrap_or(1);
            step > 0
                && x >= low
                && ctl["max"].as_i64().is_some_and(|max| x <= max)
                && (x - low) % step == 0
        }),
        Some("choice") => ctl["options"]
            .as_array()
            .is_some_and(|o| o.iter().any(|a| a["value"] == *v)),
        _ => false,
    }
}

/// Generic driver contract. Local device IDs are namespaced by the registry.
/// Inspection must have no side effects. A successful write requires readback.
pub trait Provider: Send {
    fn discover(&mut self, listen: bool) -> io::Result<Vec<Value>>;
    fn set(&mut self, local_id: &str, key: &str, value: &Value) -> io::Result<()>;
}
pub type Factory = (&'static str, fn() -> Box<dyn Provider>);
include!(concat!(env!("OUT_DIR"), "/providers.rs"));
