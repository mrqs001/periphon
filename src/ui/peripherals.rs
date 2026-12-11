//! Render any provider’s control descriptors and device details.

use super::theme::{ACCENT, INK, WASH, c, caption, label, note};
use super::widgets::{button, control, detail};
use crate::protocol::{Action, Peripheral};
use crate::state::{DeviceId, Page, State};
use rune::{El, col, icon, row};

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
    let actions = s.page == Page::Actions;
    if actions && p.info.get("Actions Ring").is_some() {
        let origin = p.id.clone();
        let editor = row()
            .key("configure-actions-ring")
            .role("button")
            .label("Configure Actions Ring")
            .h(45.)
            .px(12.)
            .gap(10.)
            .center_y()
            .radius(8.)
            .fill(c(WASH))
            .child(icon(&super::icons::RING, 22.).color(c(ACCENT)))
            .child(label("Actions Ring", 14., 610., INK).grow(1.))
            .child(label("Edit ring  ›", 13., 600., ACCENT));
        pane = pane.child(super::widgets::interactive(editor, true, move |_| {
            crate::ring::configure(origin.clone())
        }));
    }
    let mut controls: Vec<_> = p
        .controls
        .iter()
        .filter(|ctl| ctl.is_action() == actions)
        .collect();
    if actions {
        controls.sort_by_key(|c| c.group != "Actions Ring");
    }
    if controls.is_empty() && p.error.is_none() && !actions {
        return pane.child(note(if p.has_actions() {
            "Open Actions to configure this device."
        } else {
            "This device has no adjustable settings."
        }));
    }
    let target = DeviceId::Peripheral(p.id.clone());
    let mut seen = Vec::new();
    for ctl in &controls {
        if !seen.contains(&ctl.group.as_str()) {
            seen.push(&ctl.group);
            let mut group = col().key(format!("peripheral-group-{}", ctl.group)).py(3.0);
            if !(actions && ctl.group == "Actions Ring" && p.info.get("Actions Ring").is_some()) {
                group = group.child(caption(ctl.group.to_uppercase()));
            }
            let group = group.children(
                controls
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
            if p.stale {
                "Waiting for device"
            } else if p.connected {
                "Connected"
            } else {
                "Offline"
            },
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
