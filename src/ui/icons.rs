//! Local vector glyphs for device families and listening modes.

use rune::Icon;

pub(super) const HEADPHONES: Icon = Icon {
    name: "headset-over-ear",
    view: 80.0,
    body: r#"<g fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round">
    <path d="M12 48v-9c0-17 12-29 28-29s28 12 28 29v9" stroke-width="3"/>
    <path d="M17 36c1-12 11-21 23-21s22 9 23 21" stroke-width="4"/>
    <path d="M15 44l-3 4v9l5 5M65 44l3 4v9l-5 5" stroke-width="2"/>
    <rect x="17" y="40" width="12" height="25" rx="5" transform="rotate(-9 23 52)" stroke-width="3"/>
    <rect x="51" y="40" width="12" height="25" rx="5" transform="rotate(9 57 52)" stroke-width="3"/>
    <path d="M23 45l2 14M57 45l-2 14" stroke-width="1.5"/></g>"#,
};
pub(super) const QUIET: Icon = Icon {
    name: "mode-quiet",
    view: 24.0,
    body: r#"<g stroke="currentColor" stroke-width="1.65" stroke-linecap="round"><path d="M3 12h3m3-3v6m3-9v12m3-9v6m3-3h3"/></g>"#,
};
pub(super) const AWARE: Icon = Icon {
    name: "mode-aware",
    view: 24.0,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="1.65" stroke-linecap="round"><path d="M5.5 4.5a10 10 0 0 0 0 15m13-15a10 10 0 0 1 0 15M8.5 8a5.5 5.5 0 0 0 0 8m7-8a5.5 5.5 0 0 1 0 8"/><circle cx="12" cy="12" r="1.5"/></g>"#,
};
pub(super) const IMMERSION: Icon = Icon {
    name: "mode-immersion",
    view: 24.0,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="1.55" transform="rotate(-26 12 12)"><ellipse cx="12" cy="12" rx="10" ry="4.3"/><ellipse cx="12" cy="12" rx="5.2" ry="8.5"/></g>"#,
};
pub(super) const CINEMA: Icon = Icon {
    name: "mode-cinema",
    view: 24.0,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="1.65" stroke-linejoin="round"><path d="M3 8l17-4 1 4-17 4zM4 12h16v8H4zM8 7l3 3M14 5.7l3 3"/></g>"#,
};
pub(super) const OTHER_MODE: Icon = Icon {
    name: "mode-custom",
    view: 24.0,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="1.65"><circle cx="12" cy="12" r="8"/><circle cx="12" cy="12" r="3"/></g>"#,
};
pub(super) const CHEVRON: Icon = Icon {
    name: "chevron",
    view: 16.0,
    body: r#"<path d="M4 6l4 4 4-4" stroke="currentColor" stroke-width="1.6" fill="none" stroke-linecap="round" stroke-linejoin="round"/>"#,
};

pub(super) const DEVICES: Icon = Icon {
    name: "device-collection",
    view: 48.0,
    body: r#"<g stroke="currentColor" stroke-width="2" stroke-linejoin="round" fill="none"><rect x="5" y="7" width="29" height="22" rx="3"/><path d="M12 36h12m-6-7v7"/><rect x="29" y="22" width="14" height="20" rx="3"/></g>"#,
};
const MOUSE: Icon = Icon {
    name: "wireless-mouse",
    view: 48.0,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M13 22c0-9 2-16 10-17 7-1 12 4 13 11l3 16c1 5-3 8-8 10-7 3-18-1-20-7-1-4 2-7 2-13Z"/><path d="M13 27c4 1 7 0 9-3m4-19 1 8"/><rect x="24" y="13" width="5" height="8" rx="2"/><path d="m14 32 5-2"/></g>"#,
};
const KEYBOARD: Icon = Icon {
    name: "wireless-keyboard",
    view: 48.0,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="2" stroke-linejoin="round" stroke-linecap="round"><rect x="2.5" y="12" width="43" height="25" rx="3"/><path d="M8 19h2m5 0h2m5 0h2m5 0h2m5 0h3M8 25h2m5 0h2m5 0h2m5 0h2m5 0h3M9 31h2m6 0h14m5 0h3"/></g>"#,
};

pub(super) fn glyph(kind: &str) -> &'static Icon {
    match kind {
        "mouse" => &MOUSE,
        "keyboard" => &KEYBOARD,
        _ => &DEVICES,
    }
}

pub(super) const MARK: Icon = Icon {
    name: "periphon-mark",
    view: 32.,
    body: r#"<path d="M7 28V4h12a9 9 0 0 1 0 18h-4" stroke="currentColor" stroke-width="5.5" stroke-linecap="round" stroke-linejoin="round" fill="none"/><circle cx="15.5" cy="13" r="2.6" fill="currentColor"/>"#,
};
pub(super) const RING: Icon = Icon {
    name: "ring",
    view: 24.,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="1.6"><circle cx="12" cy="12" r="8"/><circle cx="12" cy="12" r="2"/><g fill="currentColor"><circle cx="12" cy="4" r="1.7"/><circle cx="12" cy="20" r="1.7"/><circle cx="4" cy="12" r="1.7"/><circle cx="20" cy="12" r="1.7"/></g></g>"#,
};
pub(super) const REFRESH: Icon = Icon {
    name: "refresh-controls",
    view: 24.,
    body: r#"<path stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round" fill="none" d="M20 10a8 8 0 1 0-1 6M20 5v5h-5"/>"#,
};
