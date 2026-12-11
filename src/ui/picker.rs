//! Full device list and discovery errors.
use super::theme::{ACCENT, INK, MUTED, c, caption, label, note, rule};
use super::widgets::{battery_meter, interactive};
use crate::state::State;
use rune::{El, col, icon, row};

pub(super) fn view(s: &State) -> El {
    let mut pane = col().gap(6.).w_full().child(caption("CONNECTED DEVICES"));
    for d in super::header::devices(s) {
        let target = d.id;
        let mut line = row()
            .role("button")
            .label(format!("Select {}", d.name))
            .w_full()
            .min_h(56.)
            .gap(12.)
            .px(6.)
            .center_y()
            .radius(6.)
            .child(icon(d.symbol, 30.).color(c(if d.selected { ACCENT } else { MUTED })))
            .child(
                col()
                    .grow(1.)
                    .min_w(0.)
                    .gap(3.)
                    .child(label(d.name, 14., 600., INK).truncate())
                    .child(label(d.transport, 12., 460., MUTED)),
            );
        if let Some(level) = d.battery {
            line =
                line.child(battery_meter(level))
                    .child(label(format!("{level}%"), 12., 550., INK));
        }
        line = line.child(label(if d.selected { "✓" } else { "›" }, 16., 600., ACCENT));
        pane = pane
            .child(interactive(line, s.pending.is_none(), move |s| {
                s.select(target.clone())
            }))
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
