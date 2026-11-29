use crate::bridge::{Action, Control};
use crate::{Page, State};
use rune::{Color, Cursor, Cx, El, Icon, Phase, ScrollSpec, TextStyle, col, el, icon, row, text};
use serde_json::json;

const SURFACE: &str = "#111018";
const INK: &str = "#EFEAF6";
const MUTED: &str = "#B0A8BF";
const LINE: &str = "#34303F";
const ACCENT: &str = "#BD9AF5";
const WASH: &str = "#32253F";

fn c(value: &str) -> Color {
    rune::color::hex(value).expect("palette colour")
}
fn label(value: impl Into<String>, size: f32, weight: f32, color: &str) -> El {
    text(value)
        .font(TextStyle::new(size, weight))
        .color(c(color))
}
fn caption(value: impl Into<String>) -> El {
    text(value)
        .font(TextStyle::new(10.5, 600.0).mono().tracking(1.05))
        .color(c(MUTED))
}
fn rule() -> El {
    el().w_full().h(1.0).fill(c(LINE))
}

const HEADPHONES: Icon = Icon {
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
const QUIET: Icon = Icon {
    name: "mode-quiet",
    view: 24.0,
    body: r#"<g stroke="currentColor" stroke-width="1.65" stroke-linecap="round"><path d="M3 12h3m3-3v6m3-9v12m3-9v6m3-3h3"/></g>"#,
};
const AWARE: Icon = Icon {
    name: "mode-aware",
    view: 24.0,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="1.65" stroke-linecap="round"><path d="M5.5 4.5a10 10 0 0 0 0 15m13-15a10 10 0 0 1 0 15M8.5 8a5.5 5.5 0 0 0 0 8m7-8a5.5 5.5 0 0 1 0 8"/><circle cx="12" cy="12" r="1.5"/></g>"#,
};
const IMMERSION: Icon = Icon {
    name: "mode-immersion",
    view: 24.0,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="1.55" transform="rotate(-26 12 12)"><ellipse cx="12" cy="12" rx="10" ry="4.3"/><ellipse cx="12" cy="12" rx="5.2" ry="8.5"/></g>"#,
};
const CINEMA: Icon = Icon {
    name: "mode-cinema",
    view: 24.0,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="1.65" stroke-linejoin="round"><path d="M3 8l17-4 1 4-17 4zM4 12h16v8H4zM8 7l3 3M14 5.7l3 3"/></g>"#,
};
const OTHER_MODE: Icon = Icon {
    name: "mode-custom",
    view: 24.0,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="1.65"><circle cx="12" cy="12" r="8"/><circle cx="12" cy="12" r="3"/></g>"#,
};
const CHEVRON: Icon = Icon {
    name: "chevron",
    view: 16.0,
    body: r#"<path d="M4 6l4 4 4-4" stroke="currentColor" stroke-width="1.6" fill="none" stroke-linecap="round" stroke-linejoin="round"/>"#,
};
fn battery_meter(level: u64) -> El {
    row()
        .center_y()
        .gap(1.0)
        .child(
            row()
                .size(16.0, 9.0)
                .padding(2.0)
                .radius(2.0)
                .border(1.0, c("#DAC9EB"))
                .child(
                    el().w_frac(level.min(100) as f32 / 100.0)
                        .h_full()
                        .radius(0.5)
                        .fill(c("#CEB4EA")),
                ),
        )
        .child(el().size(1.5, 3.0).radius(1.0).fill(c("#DAC9EB")))
}

fn interactive(node: El, enabled: bool, f: impl Fn(&mut State) + 'static) -> El {
    if enabled {
        node.focusable(true)
            .cursor(Cursor::Pointer)
            .hover(c(ACCENT).alpha(0.075))
            .press(c(ACCENT).alpha(0.13))
            .on_press(f)
    } else {
        node.disabled(true).opacity(0.62)
    }
}

fn button(key: &str, title: &str, enabled: bool, action: Action) -> El {
    let node = row()
        .key(key)
        .role("button")
        .label(title)
        .h(30.0)
        .px(12.0)
        .center()
        .radius(6.0)
        .border(1.0, c(LINE))
        .child(label(title, 12.0, 570.0, INK));
    interactive(node, enabled, move |s| s.act(action.clone()))
}

fn header(s: &State) -> El {
    let d = &s.device;
    let status = match d.reconnect_status.as_str() {
        "connecting" => "Connecting",
        "disconnecting" => "Disconnecting",
        _ if d.connected => "Connected",
        _ if s.loaded => "Disconnected",
        _ if s.notice.is_some() => "Service offline",
        _ => "Checking connection",
    };
    let mut connection = row()
        .gap(7.0)
        .center_y()
        .child(el().size(7.0, 7.0).radius(4.0).fill(c(if d.connected {
            "#C29AFF"
        } else {
            "#948B9F"
        })))
        .child(label(status, 12.0, 550.0, "#E9DEF8"));
    if d.connected
        && let Some(battery) = d
            .battery
            .map(u64::from)
            .or_else(|| d.vendor.info["battery"].as_u64())
    {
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
        .py(20.0)
        .gap(15.0)
        .center_y()
        .child(icon(&HEADPHONES, 67.0).color(c("#C5A4F2")))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(5.0)
                .child(
                    text("BOSE  /  2ND GEN")
                        .font(TextStyle::new(10.5, 600.0).mono().tracking(1.3))
                        .color(c("#C7AADF")),
                )
                .child(
                    text("QuietComfort Ultra")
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
        .label("Quietcoil sections")
        .w_full()
        .px(20.0)
        .gap(6.0)
        .fill(c(SURFACE));
    for (page, title) in [
        (Page::Listen, "Listening"),
        (Page::Settings, "Settings"),
        (Page::Device, "Device"),
    ] {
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

fn mode_panel(s: &State, control: &Control) -> El {
    let mut heading = row()
        .justify_between()
        .center_y()
        .child(caption("LISTENING MODE"));
    if control.value == 255 {
        heading = heading.child(label("Adjusted settings", 12.0, 540.0, ACCENT));
    }
    let mut pane = col().gap(10.0).py(7.0).child(heading);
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
                .h(61.0)
                .center()
                .gap(4.0)
                .radius(5.0)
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

fn toggle(s: &State, key: &str, name: &str, checked: bool, enabled: bool, action: Action) -> El {
    let node = row()
        .key(key)
        .role("switch")
        .label(name)
        .checked(checked)
        .size(38.0, 23.0)
        .radius(12.0)
        .fill(c(if checked { ACCENT } else { "#4A4556" }))
        .child(
            el().key(format!("{key}-thumb"))
                .size(17.0, 17.0)
                .radius(9.0)
                .absolute(if checked { 18.0 } else { 3.0 }, 3.0)
                .fill(c(if checked { "#271C3A" } else { "#D2CBDB" })),
        );
    interactive(node, enabled && s.pending.is_none(), move |s| {
        s.act(action.clone())
    })
}

fn value_slider(
    s: &State,
    key: &str,
    name: &str,
    observed: i32,
    min: i32,
    max: i32,
    percent: bool,
) -> El {
    let current = s
        .slider
        .as_ref()
        .filter(|(k, _)| k == key)
        .map_or(observed, |v| v.1);
    let displayed = if percent {
        format!("{current}%")
    } else {
        format!("{current} / {max}")
    };
    let ratio = ((current - min) as f32 / (max - min).max(1) as f32).clamp(0.0, 1.0);
    let id = key.to_string();
    let update = move |s: &mut State, value| {
        if percent {
            s.act(Action::Volume(value));
        } else {
            s.act(Action::Vendor(id.clone(), json!(value)));
        }
    };
    let for_step = update.clone();
    let for_access = update.clone();
    let drag_id = key.to_string();
    let track = row()
        .key(key)
        .role("slider")
        .label(name)
        .range_value(current.into(), min.into(), max.into())
        .range_step(1.0)
        .focusable(true)
        .w_full()
        .h(22.0)
        .px(6.5)
        .center_y()
        .cursor(Cursor::Pointer)
        .child(
            row().w_full().h(6.0).radius(3.0).fill(c("#36303F")).child(
                el().w_frac(ratio).h(6.0).radius(3.0).fill(c(ACCENT)).child(
                    el().size(13.0, 13.0)
                        .radius(7.0)
                        .pin(None, Some(-3.5), Some(-6.5), None)
                        .fill(c("#E6CEFF"))
                        .border(1.5, c("#8968A9")),
                ),
            ),
        )
        .on_step(move |s: &mut State, step, _| for_step(s, (observed + step).clamp(min, max)))
        .on_set_value(move |s: &mut State, value, _| {
            for_access(s, (value.round() as i32).clamp(min, max))
        })
        .on_drag(move |s: &mut State, d, tx| {
            tx.instant();
            let v = min
                + (((d.x - 6.5) / (d.w - 13.0).max(1.0)).clamp(0.0, 1.0) * (max - min) as f32)
                    .round() as i32;
            match d.phase {
                Phase::Down | Phase::Move => s.slider = Some((drag_id.clone(), v)),
                Phase::Up => {
                    s.slider = None;
                    if !d.cancelled() && v != observed {
                        update(s, v);
                    }
                }
            }
        })
        .disabled(s.pending.is_some());
    col()
        .key(format!("{key}-row"))
        .w_full()
        .py(5.0)
        .child(
            row()
                .center_y()
                .justify_between()
                .child(label(name, 13.5, 540.0, INK))
                .child(label(displayed, 12.0, 600.0, ACCENT)),
        )
        .child(track)
}

fn control(s: &State, ctl: &Control) -> El {
    let id = ctl.id.clone();
    let mut block = col().key(format!("row-{id}")).w_full();
    let left = label(&ctl.label, 13.5, 520.0, INK)
        .shrink()
        .min_w(0.0)
        .wrap();
    let line = row()
        .w_full()
        .min_h(40.0)
        .gap(12.0)
        .center_y()
        .justify_between()
        .child(left);
    match ctl.kind.as_str() {
        "toggle" => {
            let v = ctl.value.as_bool().unwrap_or(false);
            block = block.child(line.child(toggle(
                s,
                &id,
                &ctl.label,
                v,
                true,
                Action::Vendor(id.clone(), json!(!v)),
            )));
        }
        "range" => {
            if let (Some(min), Some(max), Some(v)) = (ctl.min, ctl.max, ctl.value.as_i64()) {
                block = block.child(value_slider(s, &id, &ctl.label, v as i32, min, max, false));
            }
        }
        "choice" => {
            let open = s.expanded.as_deref() == Some(&id);
            let selector = line
                .key(format!("select-{id}"))
                .role("button")
                .label(format!("{}: {}", ctl.label, ctl.displayed()))
                .expanded(open)
                .child(
                    row()
                        .center_y()
                        .gap(6.0)
                        .child(label(ctl.displayed(), 12.5, 560.0, ACCENT).truncate())
                        .child(icon(&CHEVRON, 13.0).color(c(ACCENT))),
                );
            let key = id.clone();
            block = block.child(interactive(selector, s.pending.is_none(), move |s| {
                s.expanded = if s.expanded.as_deref() == Some(&key) {
                    None
                } else {
                    Some(key.clone())
                };
            }));
            if open {
                let mut options = col().radius(6.0).fill(c("#26212F")).px(10.0).py(3.0);
                for opt in &ctl.options {
                    let checked = opt.value == ctl.value;
                    let choice = row()
                        .key(format!("option-{id}-{}", opt.value))
                        .h(30.0)
                        .role("radio")
                        .checked(checked)
                        .label(&opt.label)
                        .center_y()
                        .gap(8.0)
                        .child(el().size(9.0, 9.0).radius(5.0).border(1.0, c(ACCENT)).fill(
                            if checked {
                                c(ACCENT)
                            } else {
                                Color::TRANSPARENT
                            },
                        ))
                        .child(label(&opt.label, 12.5, 520.0, INK));
                    let set = Action::Vendor(id.clone(), opt.value.clone());
                    options = options.child(interactive(choice, true, move |s| s.act(set.clone())));
                }
                block = block.child(options);
            }
        }
        _ => block = block.child(line.child(label(ctl.displayed(), 12.0, 500.0, MUTED))),
    }
    block.child(rule())
}

fn note(value: impl Into<String>) -> El {
    label(value, 12.3, 450.0, MUTED).w_full().wrap()
}

fn vendor_status(s: &State) -> Option<El> {
    if s.device.vendor.ready {
        return None;
    }
    let message = if !s.loaded {
        if s.notice.is_some() {
            "Headset service unavailable."
        } else {
            "Reading the device connection…"
        }
    } else if !s.device.connected {
        "Connect the headphones to read their settings."
    } else {
        s.device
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
    let connected = s.device.connected;
    button(
        "change-connection",
        if connected { "Disconnect" } else { "Connect" },
        s.loaded && s.device.available && s.device.paired && s.pending.is_none(),
        if connected {
            Action::Disconnect
        } else {
            Action::Connect
        },
    )
}

fn listen(s: &State) -> El {
    let d = &s.device;
    let mut page = col().gap(6.0).w_full();
    if let Some(unavailable) = vendor_status(s) {
        page = page.child(unavailable);
        if s.loaded && !d.connected {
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
            options = options.child(control(s, ctl));
        }
        page = page.child(options);
    }
    let mut audio = col()
        .key("audio-section")
        .gap(4.0)
        .py(9.0)
        .child(caption("OUTPUT"));
    if d.audio.available && d.connected {
        if let Some(v) = d.audio.volume {
            audio = audio.child(value_slider(s, "output-volume", "Volume", v, 0, 100, true));
        }
        if let Some(mute) = d.audio.muted {
            audio = audio.child(rule()).child(
                row()
                    .min_h(36.0)
                    .center_y()
                    .justify_between()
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
    page.child(audio)
}

fn automatic(s: &State) -> El {
    let d = &s.device;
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
                    s.loaded && d.address.is_some(),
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
    let editor = s.device.vendor.info.get("mode_editor")?;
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

fn settings(s: &State) -> El {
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
        .device
        .vendor
        .controls
        .iter()
        .filter(|ctl| ctl.group != "Listening")
    {
        if ctl.id.starts_with("favorite_") {
            has_favorites = true;
            favorites = favorites.child(control(s, ctl));
        } else {
            group = group.child(control(s, ctl));
        }
    }
    if let Some(editor) = custom_modes(s) {
        pane = pane.child(editor).child(rule());
    }
    pane = pane.child(group);
    if has_favorites {
        pane = pane.child(favorites);
    }
    pane
}

fn detail(name: &str, value: impl Into<String>) -> El {
    col()
        .child(
            row()
                .min_h(35.0)
                .center_y()
                .justify_between()
                .gap(14.0)
                .child(label(name, 12.5, 470.0, MUTED))
                .child(label(value, 12.5, 570.0, INK).shrink().wrap()),
        )
        .child(rule())
}

fn device(s: &State) -> El {
    let d = &s.device;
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
    pane = pane
        .child(rows)
        .child(caption("RECONNECTION"))
        .child(automatic(s));
    if d.vendor.error.is_some()
        && let Some(status) = vendor_status(s)
    {
        pane = pane.child(status);
    }
    pane
}

pub fn view(s: &State, _: &mut Cx<State>) -> El {
    let content = match s.page {
        Page::Listen => listen(s),
        Page::Settings => settings(s),
        Page::Device => device(s),
    };
    let status = if s.pending.is_some() {
        "Waiting for confirmation…"
    } else if !s.loaded && s.notice.is_none() {
        "Reading device…"
    } else if s.device.connected && s.device.vendor.ready {
        "Headset in sync"
    } else if s.device.connected {
        "Bluetooth connected"
    } else if s.loaded {
        "Headset offline"
    } else {
        "Service offline"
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
                .child(
                    el().size(6.0, 6.0)
                        .radius(3.0)
                        .fill(c(if s.device.connected { ACCENT } else { MUTED })),
                )
                .child(label(status, 11.5, 530.0, MUTED)),
        )
        .child(button(
            "refresh",
            if !s.loaded && s.notice.is_some() {
                "Retry"
            } else {
                "Refresh"
            },
            s.pending.is_none(),
            Action::Refresh,
        ));
    let mut root = col()
        .key("headset")
        .w_full()
        .h_full()
        .min_h(0.0)
        .fill(c(SURFACE))
        .child(header(s))
        .child(tabs(s))
        .child(rule())
        .child(
            col()
                .key(format!("scroll-{}", s.page as u8))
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
