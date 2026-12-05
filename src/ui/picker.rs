//! Device discovery, connection status and selection.

use super::icons::{HEADPHONES, glyph};
use super::theme::{ACCENT, INK, MUTED, c, caption, label, note, rule};
use super::widgets::interactive;
use crate::state::{DeviceId, State};
use rune::{El, Icon, col, icon, row};

fn device_row(
    s: &State,
    target: DeviceId,
    name: &str,
    symbol: &'static Icon,
    online: bool,
    battery: Option<u8>,
) -> El {
    let mut status = if online {
        "Connected".to_owned()
    } else {
        "Offline".to_owned()
    };
    if online && let Some(level) = battery {
        status.push_str(&format!(" · {level}%"));
    }
    let key = match &target {
        DeviceId::Bose => "headset".to_string(),
        DeviceId::Peripheral(id) => id.clone(),
    };
    let row = row()
        .key(format!("pick-{key}"))
        .role("button")
        .label(format!("{name}, {status}"))
        .min_h(57.0)
        .w_full()
        .center_y()
        .gap(12.0)
        .px(3.0)
        .radius(4.0)
        .child(icon(symbol, 30.0).color(c(ACCENT)))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(label(name, 14.0, 590.0, INK).truncate())
                .child(label(status, 11.8, 470.0, MUTED)),
        )
        .child(label("›", 18.0, 500.0, ACCENT));
    interactive(row, s.pending.is_none(), move |s| s.select(target.clone()))
}

pub(super) fn view(s: &State) -> El {
    let mut pane = col().gap(6.0).w_full().child(caption("YOUR DEVICES"));
    if s.knows_headset() {
        pane = pane
            .child(device_row(
                s,
                DeviceId::Bose,
                "QuietComfort Ultra",
                &HEADPHONES,
                s.headset.connected,
                s.headset.battery,
            ))
            .child(rule());
    }
    for p in &s.peripherals {
        pane = pane
            .child(device_row(
                s,
                DeviceId::Peripheral(p.id.clone()),
                &p.name,
                glyph(&p.kind),
                p.connected,
                p.battery,
            ))
            .child(rule());
    }
    if s.peripherals.is_empty() && !s.knows_headset() && (s.headset_loaded || s.notice.is_none()) {
        let message = if s.peripherals_loaded && s.headset_loaded {
            "Connect a supported device or its USB receiver, then select Refresh."
        } else {
            "Checking Bluetooth devices and wireless receivers…"
        };
        pane = pane.child(note(message));
    }
    if !s.headset.connected && s.headset.reconnect_paused && s.headset.paired {
        pane = pane.child(super::widgets::button(
            "resume-headphones",
            "Reconnect headphones",
            s.pending.is_none(),
            crate::protocol::Action::Connect,
        ));
    }
    if let Some(error) = &s.peripheral_error {
        pane = pane.child(note(error));
    }
    if let Some(error) = &s.headset.bluetooth_error {
        pane = pane.child(note(error));
    }
    pane
}
