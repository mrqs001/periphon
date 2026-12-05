#![forbid(unsafe_code)]

mod bridge;
mod popup;
mod protocol;
mod ring;
mod state;
mod tray;
mod ui;

use rune::AppSpec;
use state::{Page, State};

fn main() {
    if std::env::args_os().any(|a| a == "--actions-ring" || a == "--edit-actions-ring") {
        ring::standalone();
        return;
    }
    tray::run(AppSpec {
        min_size: Some((390.0, 450.0)),
        setup: Some(state::setup),
        poll: Some(tray::poll),
        scenes: &[
            ("settings", |s| s.page = Page::Settings),
            ("device", |s| s.page = Page::Device),
        ],
        ..AppSpec::new("Periphon", (480.0, 670.0), State::default, ui::view)
    });
}
