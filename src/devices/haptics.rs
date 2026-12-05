//! Hover feedback is time-sensitive and independent of settings discovery.
//! A one-slot queue per connected device prevents delayed buzzes on a busy mouse.
use std::{
    collections::HashMap,
    sync::{
        LazyLock, Mutex,
        mpsc::{self, Receiver, SyncSender},
    },
    time::Instant,
};
static ROUTES: LazyLock<Mutex<HashMap<String, SyncSender<Instant>>>> =
    LazyLock::new(Default::default);
pub struct Route {
    device: String,
    pub ticks: Receiver<Instant>,
}
impl Route {
    pub fn register(device: String) -> Self {
        let (tx, ticks) = mpsc::sync_channel(1);
        ROUTES.lock().unwrap().insert(device.clone(), tx);
        Self { device, ticks }
    }
}
impl Drop for Route {
    fn drop(&mut self) {
        ROUTES.lock().unwrap().remove(&self.device);
    }
}
pub fn tick(device: &str) {
    if let Some(tx) = ROUTES.lock().unwrap().get(device) {
        let _ = tx.try_send(Instant::now());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hover_ticks_stay_with_the_opening_device_and_do_not_queue_up() {
        let one = Route::register("test-a".into());
        let two = Route::register("test-b".into());
        tick("test-a");
        tick("test-a");
        assert!(one.ticks.try_recv().is_ok());
        assert!(one.ticks.try_recv().is_err());
        assert!(two.ticks.try_recv().is_err());
        drop(one);
        tick("test-a");
    }
}
