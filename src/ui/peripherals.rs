//! Render any provider’s control descriptors and device details.

use super::theme::{caption, note};
use super::widgets::{button, control, detail};
use crate::protocol::{Action, Peripheral};
use crate::state::{DeviceId, State};
use rune::{El, col, row};

pub(super) fn controls(s: &State, p: &Peripheral) -> El {
    let mut pane = col().gap(6.0).w_full();
    if let Some(reason) = &p.error {
        pane = pane.child(note(reason));
    }
    if !p.connected {
        pane = pane.child(note("Wake the device to read its current settings."));
        if p.can_connect {
            pane = pane.child(row().child(button(
                "connect-input",
                "Connect Bluetooth",
                s.pending.is_none(),
                Action::ConnectPeripheral(p.id.clone()),
            )));
        }
        return pane;
    }
    if p.controls.is_empty() && p.error.is_none() {
        return pane.child(note(
            "This device has not reported any adjustable settings.",
        ));
    }
    if p.info.get("Actions Ring").is_some() {
        let origin = p.id.clone();
        pane = pane.child(super::widgets::interactive(
            row()
                .key("configure-actions-ring")
                .role("button")
                .label("Configure Actions Ring")
                .h(38.)
                .center_y()
                .child(super::theme::label(
                    "Configure Actions Ring",
                    14.,
                    600.,
                    super::theme::ACCENT,
                )),
            true,
            move |_| crate::ring::configure(origin.clone()),
        ));
    }
    let target = DeviceId::Peripheral(p.id.clone());
    let mut seen = Vec::new();
    for ctl in &p.controls {
        if !seen.contains(&ctl.group.as_str()) {
            seen.push(&ctl.group);
            let group = col()
                .key(format!("peripheral-group-{}", ctl.group))
                .py(3.0)
                .child(caption(ctl.group.to_uppercase()))
                .children(
                    p.controls
                        .iter()
                        .filter(|c| c.group == ctl.group)
                        .map(|ctl| control(s, ctl, &target)),
                );
            pane = pane.child(group);
        }
    }
    pane
}

pub(super) fn details(p: &Peripheral) -> El {
    let mut pane = col()
        .gap(2.0)
        .w_full()
        .child(caption("DEVICE INFORMATION"))
        .child(detail("Device name", &p.name))
        .child(detail(
            "Status",
            if p.connected { "Connected" } else { "Offline" },
        ));
    if let Some(transport) = &p.transport {
        pane = pane.child(detail("Connection", transport));
    }
    if let Some(level) = p.battery {
        pane = pane.child(detail("Battery", format!("{level}%")));
    }
    if let Some(info) = p.info.as_object() {
        for (key, value) in info {
            let display = match value {
                serde_json::Value::String(text) => text.to_owned(),
                serde_json::Value::Number(value) => value.to_string(),
                serde_json::Value::Bool(value) => if *value { "On" } else { "Off" }.to_string(),
                _ => continue,
            };
            pane = pane.child(detail(key, display));
        }
    }
    pane
}
