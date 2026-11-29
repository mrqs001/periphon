//! Shared palette, typography and section separators.

use rune::{Color, El, TextStyle, el, text};

pub(super) const SURFACE: &str = "#111018";
pub(super) const INK: &str = "#EFEAF6";
pub(super) const MUTED: &str = "#B0A8BF";
pub(super) const LINE: &str = "#34303F";
pub(super) const ACCENT: &str = "#BD9AF5";
pub(super) const WASH: &str = "#32253F";

pub(super) fn c(value: &str) -> Color {
    rune::color::hex(value).expect("palette colour")
}
pub(super) fn label(value: impl Into<String>, size: f32, weight: f32, color: &str) -> El {
    text(value)
        .font(TextStyle::new(size, weight))
        .color(c(color))
}
pub(super) fn caption(value: impl Into<String>) -> El {
    text(value)
        .font(TextStyle::new(10.5, 600.0).mono().tracking(1.05))
        .color(c(MUTED))
}
pub(super) fn rule() -> El {
    el().w_full().h(1.0).fill(c(LINE))
}

pub(super) fn note(value: impl Into<String>) -> El {
    label(value, 12.3, 450.0, MUTED).w_full().wrap()
}
