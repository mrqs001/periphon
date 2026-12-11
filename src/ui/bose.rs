//! Listening modes, custom profiles and reconnect settings for the Bose headset.

use super::icons::{AWARE, CINEMA, IMMERSION, OTHER_MODE, QUIET};
use super::theme::{ACCENT, INK, LINE, MUTED, c, caption, label, note, rule};
use super::widgets::{Scale, button, control, detail, interactive, toggle, value_slider};
use crate::protocol::{Action, Control};
use crate::state::{DeviceId, State};
use rune::{El, TextStyle, col, el, icon, row};
use serde_json::json;

fn mode_panel(s: &State, control: &Control) -> El {
    let mut heading = row()
        .justify_between()
        .center_y()
        .child(caption("LISTENING MODE"));
    if control.value == 255 {
        heading = heading.child(label("Adjusted settings", 12.0, 540.0, ACCENT));
    }
    let mut pane = col().gap(8.0).py(3.0).child(heading);
    for (n, choices) in control.options.chunks(4).enumerate() {
        let mut line = row().key(format!("mode-row-{n}")).w_full().gap(6.0);
        for opt in choices {
            let selected = control.value == opt.value;
            let ink = if selected { "#F2DFFF" } else { INK };
            let symbol = match opt.label.as_str() {
                "Quiet" => &QUIET,
                "Aware" => &AWARE,
                "Immersion" => &IMMERSION,
                "Cinema" => &CINEMA,
                _ => &OTHER_MODE,
            };
            let node = col()
                .key(format!("mode-{}", opt.value))
                .role("radio")
                .label(&opt.label)
                .checked(selected)
                .grow(1.0)
                .min_w(0.0)
                .h(58.0)
                .center()
                .gap(4.0)
                .radius(8.0)
                .fill(c(if selected { "#3C2D50" } else { "#201D28" }))
                .border(1.0, c(if selected { "#9371BA" } else { LINE }))
                .child(icon(symbol, 21.0).color(c(ink)))
                .child(label(&opt.label, 11.6, 570.0, ink).truncate());
            let action = Action::Vendor(control.id.clone(), opt.value.clone());
            line = line.child(interactive(node, s.pending.is_none(), move |s| {
                s.act(action.clone())
            }));
        }
        for _ in choices.len()..4 {
            line = line.child(el().grow(1.0));
        }
        pane = pane.child(line);
    }
    pane.role("radiogroup").label("Listening mode")
}

fn vendor_status(s: &State) -> Option<El> {
    if s.headset.vendor.ready {
        return None;
    }
    let message = if !s.headset_loaded {
        if s.notice.is_some() {
            "Headset service unavailable."
        } else {
            "Reading the device connection…"
        }
    } else if !s.headset.connected {
        "Connect the headphones to read their settings."
    } else {
        s.headset
            .vendor
            .error
            .as_deref()
            .unwrap_or("Reading settings from the headphones…")
    };
    Some(
        col()
            .gap(6.0)
            .py(6.0)
            .child(caption("HEADSET CONTROLS"))
            .child(note(message)),
    )
}

fn connection_button(s: &State) -> El {
    let connected = s.headset.connected;
    button(
        "change-connection",
        if connected { "Disconnect" } else { "Connect" },
        s.headset_loaded && s.headset.available && s.headset.paired && s.pending.is_none(),
        if connected {
            Action::Disconnect
        } else {
            Action::Connect
        },
    )
}

pub(super) fn listen(s: &State) -> El {
    let d = &s.headset;
    let mut page = col().gap(6.0).w_full();
    if let Some(unavailable) = vendor_status(s) {
        page = page.child(unavailable);
        if s.headset_loaded && !d.connected {
            page = page.child(row().child(connection_button(s)));
        }
    } else {
        if let Some(ctl) = d.vendor.controls.iter().find(|ctl| ctl.id == "mode") {
            page = page.child(mode_panel(s, ctl));
        }
        let mut options = col();
        for ctl in d
            .vendor
            .controls
            .iter()
            .filter(|ctl| ctl.group == "Listening" && ctl.id != "mode")
        {
            options = options.child(control(s, ctl, &DeviceId::Bose));
        }
        page = page.child(options);
    }
    let mut audio = col().key("audio-section").gap(3.);
    let mut tools = row().w_full().center_y().justify_between();
    if d.audio.available && d.connected {
        if let Some(v) = d.audio.volume {
            audio = audio.child(value_slider(
                s,
                "output-volume",
                "Volume",
                v,
                Scale {
                    min: 0,
                    max: 100,
                    step: 1,
                    unit: Some("%"),
                },
                Action::Volume,
            ));
        }
        if let Some(mute) = d.audio.muted {
            tools = tools.child(
                row()
                    .gap(10.)
                    .center_y()
                    .min_h(34.)
                    .child(label("Mute output", 13.5, 520.0, INK))
                    .child(toggle(
                        s,
                        "output-mute",
                        "Mute output",
                        mute,
                        true,
                        Action::Mute(!mute),
                    )),
            );
        }
    } else {
        let msg = d
            .audio
            .error
            .as_deref()
            .unwrap_or("Headphone audio output is unavailable.");
        audio = audio.child(note(msg));
    }
    let output = d
        .address
        .as_ref()
        .filter(|_| d.connected && d.audio.available);
    if let Some(addr) = output {
        tools = tools.child(button(
            "scan-playback",
            "Check quiet playback",
            s.pending.is_none(),
            Action::ScanPlayback(addr.clone()),
        ));
    }
    audio = audio.child(tools);
    if let Some(addr) = output
        && let Some(streams) = &s.playback
    {
        if streams.is_empty() {
            audio = audio.child(note("No reduced stream gain found on this output."));
        }
        for stream in streams {
            if let (Some(serial), Some(name), Some(gain)) = (
                stream["serial"].as_u64(),
                stream["name"].as_str(),
                stream["gain"].as_f64(),
            ) {
                audio = audio
                    .child(note(format!(
                        "{name} · stream gain {:.2}%. Repair limits headphone volume to 20%.",
                        gain * 100.0
                    )))
                    .child(row().child(button(
                        &format!("repair-{serial}"),
                        &format!("Repair {name}"),
                        s.pending.is_none(),
                        Action::RepairPlayback(addr.clone(), serial),
                    )));
            }
        }
    }
    page.child(audio)
}

fn automatic(s: &State) -> El {
    let d = &s.headset;
    let detail = if d.reconnect_paused && d.auto_reconnect {
        "Paused after disconnect. Select Connect to resume."
    } else if d.background_reconnect && d.auto_reconnect {
        "Runs at login and after this window closes."
    } else if d.auto_reconnect {
        "Retries while the app is open."
    } else {
        "Reconnect this computer when the headphones return."
    };
    let mut result = col()
        .gap(2.0)
        .child(
            row()
                .center_y()
                .justify_between()
                .min_h(31.0)
                .child(label("Auto-reconnect", 14.0, 590.0, INK))
                .child(toggle(
                    s,
                    "auto-reconnect",
                    "Auto-reconnect",
                    d.auto_reconnect,
                    s.headset_loaded && d.address.is_some(),
                    Action::AutoReconnect(!d.auto_reconnect),
                )),
        )
        .child(note(detail));
    for issue in [
        &d.background_error,
        &d.preferences_error,
        &d.last_reconnect_error,
    ]
    .into_iter()
    .flatten()
    {
        result = result.child(note(issue));
    }
    result
}

fn custom_modes(s: &State) -> Option<El> {
    let editor = s.headset.vendor.info.get("mode_editor")?;
    let profiles = editor["profiles"].as_array()?;
    let free = editor["free_slots"].as_u64()?;
    let mut section = col().w_full().gap(6.0).child(caption("CUSTOM MODES"));
    if free > 0 {
        let editing = s.expanded.as_deref() == Some("new-mode");
        let new_button = row()
            .key("new-mode")
            .role("button")
            .label("Create mode")
            .h(30.0)
            .px(11.0)
            .center()
            .radius(5.0)
            .border(1.0, c(LINE))
            .child(label(
                if editing { "Cancel" } else { "Create mode" },
                12.0,
                560.0,
                ACCENT,
            ));
        let header = row()
            .center_y()
            .justify_between()
            .child(label(
                format!("{free} of 7 slots available"),
                13.0,
                500.0,
                INK,
            ))
            .child(interactive(new_button, s.pending.is_none(), move |s| {
                s.expanded = if editing {
                    None
                } else {
                    Some("new-mode".into())
                };
                s.draft_name = rune::TextEdit::default();
            }));
        section = section.child(header);
        if editing {
            let hint = editor["suggested_names"]
                .as_array()
                .and_then(|items| items.first())
                .and_then(|v| v.as_str())
                .unwrap_or("Focus");
            let name = s.draft_name.text.trim();
            let input = rune::text_input(&s.draft_name, TextStyle::new(13.0, 500.0))
                .key("mode-name")
                .label("Mode name")
                .single_line()
                .grow(1.0)
                .color(c(INK))
                .placeholder(format!("Mode name, e.g. {hint}"), c(MUTED))
                .on_edit(|s: &mut State| &mut s.draft_name);
            section = section
                .child(note("Save the current listening settings to a new mode."))
                .child(
                    row()
                        .w_full()
                        .center_y()
                        .gap(8.0)
                        .child(
                            row()
                                .grow(1.0)
                                .min_w(0.0)
                                .h(32.0)
                                .px(8.0)
                                .center_y()
                                .radius(4.0)
                                .border(1.0, c(LINE))
                                .child(input),
                        )
                        .child(button(
                            "save-new-mode",
                            "Save mode",
                            !name.is_empty() && name.len() <= 31 && s.pending.is_none(),
                            Action::Vendor("create_mode".into(), json!(name)),
                        )),
                );
        }
    }
    for profile in profiles {
        let name = profile["name"].as_str()?;
        let revision = profile["revision"].as_str()?;
        let key = format!("update-profile-{revision}");
        let editing = s.expanded.as_ref() == Some(&key);
        let edit = row()
            .key(key.clone())
            .role("button")
            .label(format!("Update {name}"))
            .px(8.0)
            .h(29.0)
            .center()
            .radius(5.0)
            .child(label(
                if editing { "Cancel" } else { "Update" },
                12.0,
                560.0,
                ACCENT,
            ));
        section = section.child(
            row()
                .min_h(32.0)
                .w_full()
                .justify_between()
                .center_y()
                .child(label(name, 13.0, 500.0, INK))
                .child(interactive(edit, s.pending.is_none(), move |s| {
                    s.expanded = if editing { None } else { Some(key.clone()) };
                })),
        );
        if editing {
            section = section
                .child(note(format!(
                    "Replace the sound saved in {name} with your current listening settings?"
                )))
                .child(row().child(button(
                    "save-existing-mode",
                    "Save changes",
                    s.pending.is_none(),
                    Action::Vendor("update_mode".into(), profile.clone()),
                )));
        }
    }
    Some(section)
}

pub(super) fn settings(s: &State) -> El {
    let mut pane = col()
        .w_full()
        .gap(12.0)
        .child(caption("CONNECTION"))
        .child(automatic(s))
        .child(rule());
    if let Some(unavailable) = vendor_status(s) {
        return pane.child(unavailable);
    }
    let mut group = col().child(caption("HEADPHONE PREFERENCES"));
    let mut favorites = col().child(caption("FAVORITE MODES"));
    let mut has_favorites = false;
    for ctl in s
        .headset
        .vendor
        .controls
        .iter()
        .filter(|ctl| ctl.group != "Listening")
    {
        if ctl.id.starts_with("favorite_") {
            has_favorites = true;
            favorites = favorites.child(control(s, ctl, &DeviceId::Bose));
        } else {
            group = group.child(control(s, ctl, &DeviceId::Bose));
        }
    }
    if let Some(editor) = custom_modes(s) {
        pane = pane.child(editor).child(rule());
    }
    if s.headset
        .vendor
        .controls
        .iter()
        .any(|ctl| ctl.group != "Listening" && !ctl.id.starts_with("favorite_"))
    {
        pane = pane.child(group);
    }
    if has_favorites {
        pane = pane.child(favorites);
    }
    pane
}

pub(super) fn device(s: &State) -> El {
    let d = &s.headset;
    let mut pane = col().w_full().gap(10.0).child(
        row()
            .center_y()
            .justify_between()
            .child(caption("BLUETOOTH"))
            .child(connection_button(s)),
    );
    if let Some(error) = &d.bluetooth_error {
        pane = pane.child(note(error));
    }
    let mut rows = col();
    if let Some(name) = &d.name {
        rows = rows.child(detail("Device name", name));
    }
    if let Some(address) = &d.address {
        rows = rows.child(detail("Bluetooth address", address));
    }
    if let Some(codec) = &d.audio.codec {
        rows = rows.child(detail("Codec", codec.to_uppercase()));
    }
    if let Some(profile) = &d.audio.profile {
        rows = rows.child(detail("Audio profile", profile));
    }
    if let Some(firmware) = d.vendor.info["firmware"].as_str() {
        rows = rows.child(detail("Firmware", firmware));
    }
    for (key, title) in [
        ("source", "Active source"),
        ("sources", "Remembered sources"),
        ("active_sense", "Aware mode ActiveSense"),
        ("standby", "Auto-off timer"),
        ("startup_mode", "Startup mode"),
    ] {
        if let Some(value) = d.vendor.info[key].as_str() {
            rows = rows.child(detail(title, value));
        }
    }
    pane = pane.child(rows);
    if d.vendor.error.is_some()
        && let Some(status) = vendor_status(s)
    {
        pane = pane.child(status);
    }
    pane
}
