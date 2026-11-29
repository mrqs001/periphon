//! Device header, navigation and the shared window shell.

mod bose;
mod icons;
mod peripherals;
mod picker;
mod theme;
mod widgets;

use self::icons::{CHEVRON, HEADPHONES};
use self::theme::{ACCENT, MUTED, SURFACE, WASH, c, label, note, rule};
use self::widgets::{battery_meter, button, interactive};
use crate::protocol::Action;
use crate::state::{DeviceRef, Page, State};
use rune::{Color, Cx, El, ScrollSpec, TextStyle, col, el, icon, row, text};

fn header(s: &State) -> El {
    let d = &s.headset;
    let (title, eyebrow, glyph, status, connected, battery) = match s.active() {
        Some(DeviceRef::Bose) => {
            let status = match d.reconnect_status.as_str() {
                "connecting" => "Connecting",
                "disconnecting" => "Disconnecting",
                _ if d.connected => "Connected",
                _ => "Disconnected",
            };
            (
                "QuietComfort Ultra",
                "BOSE  /  2ND GEN".to_string(),
                &HEADPHONES,
                status,
                d.connected,
                d.battery
                    .map(u64::from)
                    .or_else(|| d.vendor.info["battery"].as_u64()),
            )
        }
        Some(DeviceRef::Peripheral(p)) => (
            p.name.as_str(),
            p.kind.to_uppercase(),
            icons::glyph(&p.kind),
            if p.connected { "Connected" } else { "Offline" },
            p.connected,
            p.battery.map(u64::from),
        ),
        None => (
            "Periphon",
            "DEVICES".to_string(),
            &icons::DEVICES,
            if !s.headset_loaded || !s.peripherals_loaded {
                "Finding devices…"
            } else {
                "No devices found"
            },
            false,
            None,
        ),
    };
    let count = s.peripherals.len() + usize::from(s.knows_headset());
    let chooser_label = format!("Devices · {count}");
    let chooser = row()
        .key("choose-device")
        .role("button")
        .label("Choose device")
        .expanded(s.choosing)
        .h(26.0)
        .px(8.0)
        .radius(5.0)
        .border(1.0, c("#60506F"))
        .center_y()
        .gap(5.0)
        .child(label(chooser_label, 11.0, 570.0, "#E9DEF8"))
        .child(icon(&CHEVRON, 12.0).color(c("#C7AADF")));
    let chooser = interactive(chooser, true, |s| {
        s.choosing = !s.choosing;
        s.expanded = None;
        s.slider = None;
    });
    let mut connection = row()
        .gap(7.0)
        .center_y()
        .child(el().size(7.0, 7.0).radius(4.0).fill(c(if connected {
            "#C29AFF"
        } else {
            "#948B9F"
        })))
        .child(label(status, 12.0, 550.0, "#E9DEF8"));
    if connected && let Some(battery) = battery {
        connection = connection
            .child(el().w(1.0).h(12.0).fill(c("#584961")))
            .child(battery_meter(battery))
            .child(label(format!("{battery}%"), 12.0, 550.0, "#E9DEF8"));
    }
    row()
        .key("device-header")
        .fill(c("#221B2D"))
        .w_full()
        .px(23.0)
        .py(14.0)
        .gap(13.0)
        .center_y()
        .child(icon(glyph, 56.0).color(c("#C5A4F2")))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(5.0)
                .child(
                    row()
                        .center_y()
                        .justify_between()
                        .gap(8.0)
                        .child(
                            text(eyebrow)
                                .font(TextStyle::new(10.5, 600.0).mono().tracking(1.3))
                                .color(c("#C7AADF"))
                                .truncate(),
                        )
                        .child(chooser),
                )
                .child(
                    text(title)
                        .font(TextStyle::new(25.0, 610.0).tracking(-0.85))
                        .color(c("#FCF6FF"))
                        .truncate(),
                )
                .child(connection),
        )
}

fn tabs(s: &State) -> El {
    let mut bar = row()
        .key("navigation")
        .role("tablist")
        .label("Periphon sections")
        .w_full()
        .px(20.0)
        .gap(6.0)
        .fill(c(SURFACE));
    let pages: &[(Page, &str)] = match s.active() {
        Some(DeviceRef::Bose) => &[
            (Page::Listen, "Listening"),
            (Page::Settings, "Settings"),
            (Page::Device, "Device"),
        ],
        Some(DeviceRef::Peripheral(_)) => &[(Page::Listen, "Controls"), (Page::Device, "Device")],
        None => &[],
    };
    for &(page, title) in pages {
        let active = s.page == page;
        let node = col()
            .key(format!("nav-{title}"))
            .role("tab")
            .label(title)
            .focus_selected(active)
            .h(44.0)
            .grow(1.0)
            .justify_end()
            .child(row().center().grow(1.0).child(label(
                title,
                13.0,
                if active { 650.0 } else { 490.0 },
                if active { ACCENT } else { MUTED },
            )))
            .child(el().w_full().h(2.0).fill(if active {
                c(ACCENT)
            } else {
                Color::TRANSPARENT
            }));
        bar = bar.child(interactive(node, true, move |s| {
            s.page = page;
            s.expanded = None;
            s.slider = None;
        }));
    }
    bar
}

pub fn view(s: &State, _: &mut Cx<State>) -> El {
    let active = s.active();
    let choosing = s.choosing || active.is_none();
    let (content, status, connected, refresh) = match (choosing, active) {
        (true, _) => (
            picker::view(s),
            if s.peripherals_loaded && s.headset_loaded {
                "Device discovery"
            } else {
                "Finding devices…"
            },
            false,
            Action::RefreshPeripherals,
        ),
        (false, Some(DeviceRef::Peripheral(p))) => {
            let page = if s.page == Page::Device {
                peripherals::details(p)
            } else {
                peripherals::controls(s, p)
            };
            (
                page,
                if !p.connected {
                    "Device offline"
                } else if p.error.is_some() {
                    "Device needs attention"
                } else {
                    "Device in sync"
                },
                p.connected,
                Action::RefreshPeripherals,
            )
        }
        (false, Some(DeviceRef::Bose)) => {
            let page = match s.page {
                Page::Listen => bose::listen(s),
                Page::Settings => bose::settings(s),
                Page::Device => bose::device(s),
            };
            (
                page,
                if !s.headset.connected {
                    "Headset offline"
                } else if s.headset.vendor.ready {
                    "Headset in sync"
                } else {
                    "Bluetooth connected"
                },
                s.headset.connected,
                Action::Refresh,
            )
        }
        (false, None) => unreachable!("empty device selection always opens the picker"),
    };
    let status = if !s.headset_loaded && s.notice.is_some() {
        "Service offline"
    } else if s.pending.is_some() {
        "Waiting for confirmation…"
    } else {
        status
    };
    let footer = row()
        .key("status-bar")
        .w_full()
        .h(46.0)
        .center_y()
        .justify_between()
        .px(20.0)
        .fill(c("#1B1722"))
        .child(
            row()
                .center_y()
                .gap(7.0)
                .child(el().size(6.0, 6.0).radius(3.0).fill(c(if connected {
                    ACCENT
                } else {
                    MUTED
                })))
                .child(label(status, 11.5, 530.0, MUTED)),
        )
        .child(button(
            "refresh",
            if !s.headset_loaded && s.notice.is_some() {
                "Retry"
            } else {
                "Refresh"
            },
            s.pending.is_none(),
            refresh,
        ));
    let mut root = col()
        .key("headset")
        .w_full()
        .h_full()
        .min_h(0.0)
        .fill(c(SURFACE))
        .child(header(s));
    if !choosing {
        root = root.child(tabs(s));
    }
    let mut root = root.child(rule()).child(
        col()
            .key(if choosing {
                "scroll-devices".to_string()
            } else {
                let id = match active {
                    Some(DeviceRef::Peripheral(p)) => p.id.as_str(),
                    _ => "headset",
                };
                format!("scroll-{id}-{}", s.page as u8)
            })
            .grow(1.0)
            .min_h(0.0)
            .w_full()
            .scroll(ScrollSpec::default())
            .child(col().w_full().px(22.0).py(14.0).child(content)),
    );
    if let Some(message) = &s.notice {
        root = root.child(
            col()
                .w_full()
                .px(20.0)
                .py(7.0)
                .fill(c(WASH))
                .child(note(message)),
        );
    }
    root.child(rule()).child(footer)
}
