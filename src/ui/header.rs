//! Quick access to connected devices. The full list remains available for overflow
//! and for distinguishing several devices of the same kind.
use super::icons::{self, CHEVRON, HEADPHONES, MARK};
use super::theme::{ACCENT, INK, MUTED, WASH, c, label};
use super::widgets::interactive;
use crate::state::{DeviceId, DeviceRef, State};
use rune::{El, Icon, TextStyle, col, el, icon, row, text};

pub(super) struct Device<'a> {
    pub id: DeviceId,
    pub name: &'a str,
    pub symbol: &'static Icon,
    pub transport: &'a str,
    pub battery: Option<u64>,
    pub selected: bool,
}

pub(super) fn devices(s: &State) -> Vec<Device<'_>> {
    let active = s.active();
    let mut list = Vec::new();
    if s.knows_headset() {
        list.push(Device {
            id: DeviceId::Bose,
            name: "QuietComfort Ultra",
            symbol: &HEADPHONES,
            transport: if s.headset.stale {
                "Waiting…"
            } else {
                "Bluetooth"
            },
            battery: s
                .headset
                .battery
                .map(u64::from)
                .or_else(|| s.headset.vendor.info["battery"].as_u64()),
            selected: matches!(active, Some(DeviceRef::Bose)),
        });
    }
    list.extend(
        s.peripherals
            .iter()
            .filter(|p| p.connected)
            .map(|p| Device {
                id: DeviceId::Peripheral(p.id.clone()),
                name: &p.name,
                symbol: icons::glyph(&p.kind),
                transport: if p.stale {
                    "Waiting…"
                } else {
                    p.transport.as_deref().unwrap_or("Connected")
                },
                battery: p.battery.map(u64::from),
                selected: matches!(active, Some(DeviceRef::Peripheral(d)) if d.id == p.id),
            }),
    );
    list
}

fn shortcut(s: &State, device: &Device, index: usize) -> El {
    let selected = device.selected && !s.choosing;
    let color = if selected { ACCENT } else { MUTED };
    let id = device.id.clone();
    let mut accessible = format!("Switch to {}", device.name);
    if let Some(level) = device.battery {
        accessible.push_str(&format!(", {level}% battery"));
    }
    if selected {
        accessible.push_str(", selected");
    }
    let mut node = row()
        .key(format!("quick-{index}"))
        .role("button")
        .label(accessible)
        .center()
        .gap(4.)
        .h(32.)
        .px(6.)
        .radius(8.)
        .child(icon(device.symbol, 22.).color(c(color)));
    if let Some(level) = device.battery {
        node = node.child(label(
            format!("{level}%"),
            11.5,
            600.,
            if level <= 15 { "#FFBB85" } else { color },
        ));
    }
    if selected {
        node = node.fill(c(WASH));
    }
    interactive(node, s.pending.is_none(), move |s| s.select(id.clone()))
}

pub(super) fn view(s: &State) -> El {
    let list = devices(s);
    let active = list.iter().find(|d| d.selected);
    let choosing = s.choosing || active.is_none();
    let brand = row()
        .key("choose-device")
        .role("button")
        .label("Choose device")
        .expanded(choosing)
        .center_y()
        .gap(6.)
        .h(32.)
        .px(4.)
        .radius(6.)
        .child(icon(&MARK, 21.).color(c(ACCENT)))
        .child(
            text("Periphon")
                .font(TextStyle::new(15., 660.).tracking(-0.4))
                .color(c(INK)),
        )
        .child(icon(&CHEVRON, 14.).color(c(MUTED)));
    let mut switches = row().gap(3.).center_y();
    // Keep the active device visible even when the list is longer than the panel.
    let overflow = list.len() > 3;
    let mut visible: Vec<_> = list.iter().take(if overflow { 2 } else { 3 }).collect();
    if let Some(current) = active
        && !visible.iter().any(|d| d.selected)
    {
        visible.pop();
        visible.push(current);
    }
    for (i, d) in visible.iter().enumerate() {
        switches = switches.child(shortcut(s, d, i));
    }
    if overflow {
        switches = switches.child(interactive(
            row()
                .h(32.)
                .px(8.)
                .radius(6.)
                .center()
                .role("button")
                .label("All devices")
                .child(label(
                    format!("+{}", list.len() - visible.len()),
                    12.,
                    600.,
                    ACCENT,
                )),
            true,
            |s| s.choosing = true,
        ));
    }
    let top = row()
        .w_full()
        .h(52.)
        .px(14.)
        .center_y()
        .justify_between()
        .child(interactive(brand, true, |s| {
            s.choosing = !s.choosing;
            s.expanded = None;
            s.slider = None;
        }))
        .child(switches);
    let mut header = col().key("device-header").w_full().child(top);
    if let Some(d) = active.filter(|_| !choosing) {
        let connection = match s.headset.reconnect_status.as_str() {
            "disconnecting" if d.id == DeviceId::Bose => "Disconnecting…",
            _ => d.transport,
        };
        header = header.child(
            row()
                .w_full()
                .h(43.)
                .center_y()
                .px(20.)
                .gap(10.)
                .child(
                    text(d.name)
                        .font(TextStyle::new(22., 640.).tracking(-0.65))
                        .color(c(INK))
                        .grow(1.)
                        .min_w(0.)
                        .truncate(),
                )
                .child(el().size(6., 6.).radius(3.).fill(c(ACCENT)))
                .child(label(connection, 12., 520., MUTED).truncate()),
        );
    }
    header
}
