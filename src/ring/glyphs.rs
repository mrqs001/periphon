//! Original monochrome glyphs sized for the radial launcher.
use super::{Action, Entry, color};
use rune::{El, Icon, TextStyle, icon, text};
macro_rules! glyph{($name:ident,$path:literal)=>{static $name:Icon=Icon{name:stringify!($name),view:24.,body:concat!(r#"<g fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><path d=""#,$path,r#""/></g>"#)};}}
glyph!(
    FILES,
    "M3 8V6.5A1.5 1.5 0 0 1 4.5 5h5l2 2H19a2 2 0 0 1 2 2v1M3 9.5h17.5L19 18a1.5 1.5 0 0 1-1.5 1.2H5A2 2 0 0 1 3 17.3Z"
);
glyph!(
    TERMINAL,
    "M4 5h16a1 1 0 0 1 1 1v12a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V6a1 1 0 0 1 1-1ZM6.5 9l3 3-3 3m5 .5h5"
);
glyph!(
    CAPTURE,
    "M3 9V5.5A2.5 2.5 0 0 1 5.5 3H9m6 0h3.5A2.5 2.5 0 0 1 21 5.5V9m0 6v3.5A2.5 2.5 0 0 1 18.5 21H15m-6 0H5.5A2.5 2.5 0 0 1 3 18.5V15m5-3h8m-4-4v8"
);
glyph!(
    SETTINGS,
    "M4 6h5m5 0h6M4 12h10m5 0h1M4 18h2m5 0h9M9 4v4m5 2v4m-8 2v4"
);
glyph!(BIN, "M4 6h16M9 6V3h6v3m-9 0 1 14h10l1-14m-8 4v6m4-6v6");
pub(super) fn remove() -> El {
    icon(&BIN, 17.).color(color("#B8ABC7"))
}
pub(super) fn action(e: &Entry, active: bool, size: f32) -> El {
    let ink = color(if active { "#FFFFFF" } else { "#E8E2ED" });
    let id = match &e.action {
        Action::Application { desktop, .. } => desktop.to_lowercase(),
        Action::RegionScreenshot => "screenshot".into(),
        Action::Shortcut { .. } => String::new(),
    };
    let glyph = if ["dolphin", "nautilus", "thunar", "nemo"]
        .iter()
        .any(|s| id.contains(s))
    {
        Some(&FILES)
    } else if ["konsole", "terminal", "ptyxis", "alacritty", "kitty"]
        .iter()
        .any(|s| id.contains(s))
    {
        Some(&TERMINAL)
    } else if ["spectacle", "screenshot", "screenshooter"]
        .iter()
        .any(|s| id.contains(s))
    {
        Some(&CAPTURE)
    } else if id.contains("settings") || id.contains("control-center") {
        Some(&SETTINGS)
    } else {
        None
    };
    if let Some(g) = glyph {
        icon(g, size).color(ink)
    } else {
        text(e.label.chars().take(2).collect::<String>().to_uppercase())
            .font(TextStyle::new(size * 0.61, 600.))
            .color(ink)
    }
}
