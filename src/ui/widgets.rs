//! Accessible controls. A DeviceId binds each descriptor to its write destination.

use super::icons::CHEVRON;
use super::theme::{ACCENT, INK, LINE, MUTED, c, label, rule};
use crate::protocol::{Action, Control};
use crate::state::{DeviceId, State};
use rune::{Color, Cursor, El, Phase, col, el, icon, row};
use serde_json::json;

pub(super) fn battery_meter(level: u64) -> El {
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

pub(super) fn interactive(node: El, enabled: bool, f: impl Fn(&mut State) + 'static) -> El {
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

pub(super) fn button(key: &str, title: &str, enabled: bool, action: Action) -> El {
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

pub(super) fn toggle(
    s: &State,
    key: &str,
    name: &str,
    checked: bool,
    enabled: bool,
    action: Action,
) -> El {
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

pub(super) struct Scale<'a> {
    pub(super) min: i32,
    pub(super) max: i32,
    pub(super) step: i32,
    pub(super) unit: Option<&'a str>,
}

pub(super) fn value_slider(
    s: &State,
    key: &str,
    name: &str,
    observed: i32,
    scale: Scale<'_>,
    write: impl Fn(i32) -> Action + Clone + 'static,
) -> El {
    let Scale {
        min,
        max,
        step,
        unit,
    } = scale;
    let step = step.max(1);
    let current = s
        .slider
        .as_ref()
        .filter(|(k, _)| k == key)
        .map_or(observed, |v| v.1);
    let displayed = match unit {
        Some("%") => format!("{current}%"),
        Some("") => current.to_string(),
        Some(unit) => format!("{current} {unit}"),
        None => format!("{current} / {max}"),
    };
    let ratio = ((current - min) as f32 / (max - min).max(1) as f32).clamp(0.0, 1.0);
    let snap = move |value: f64| -> i32 {
        let steps = ((value - f64::from(min)) / f64::from(step)).round();
        (f64::from(min) + steps * f64::from(step)).clamp(f64::from(min), f64::from(max)) as i32
    };
    let nudge = |direction: &str, symbol: &str, delta: i32| {
        let value = snap(f64::from(observed) + f64::from(delta) * f64::from(step));
        let write = write.clone();
        let node = row()
            .key(format!("{key}-{direction}"))
            .role("button")
            .label(format!("{direction} {name}"))
            .size(24., 24.)
            .radius(6.)
            .center()
            .child(label(symbol, 17., 500., ACCENT));
        interactive(node, s.pending.is_none() && value != observed, move |s| {
            s.act(write(value))
        })
    };
    let minus = nudge("Decrease", "−", -1);
    let plus = nudge("Increase", "+", 1);
    let for_step = write.clone();
    let for_access = write.clone();
    let drag_id = key.to_string();
    let track = row()
        .key(key)
        .role("slider")
        .label(name)
        .range_value(current.into(), min.into(), max.into())
        .range_step(step.into())
        .focusable(true)
        .grow(1.)
        .min_w(0.)
        .h(24.0)
        .px(6.5)
        .center_y()
        .cursor(Cursor::Pointer)
        .child(
            row().w_full().h(4.0).radius(2.0).fill(c("#36303F")).child(
                el().w_frac(ratio).h(4.0).radius(2.0).fill(c(ACCENT)).child(
                    el().size(13.0, 13.0)
                        .radius(7.0)
                        .pin(None, Some(-4.5), Some(-6.5), None)
                        .fill(c("#E6CEFF"))
                        .border(1.5, c("#8968A9")),
                ),
            ),
        )
        .on_step(move |s: &mut State, delta, _| {
            s.act(for_step(snap(
                f64::from(observed) + f64::from(delta) * f64::from(step),
            )))
        })
        .on_set_value(move |s: &mut State, value, _| s.act(for_access(snap(value))))
        .on_drag(move |s: &mut State, d, tx| {
            tx.instant();
            let position = ((d.x - 6.5) / (d.w - 13.0).max(1.0)).clamp(0.0, 1.0);
            let v = snap(f64::from(min) + f64::from(position) * f64::from(max - min));
            match d.phase {
                Phase::Down | Phase::Move => s.slider = Some((drag_id.clone(), v)),
                Phase::Up => {
                    s.slider = None;
                    if !d.cancelled() && v != observed {
                        s.act(write(v));
                    }
                }
            }
        })
        .disabled(s.pending.is_some());
    col()
        .key(format!("{key}-row"))
        .w_full()
        .py(3.0)
        .child(
            row()
                .center_y()
                .justify_between()
                .gap(6.)
                .child(label(name, 13.5, 540.0, INK).shrink().min_w(0.).wrap())
                .child(label(displayed, 12.0, 600.0, ACCENT)),
        )
        .child(
            row()
                .center_y()
                .w_full()
                .child(minus)
                .child(track)
                .child(plus),
        )
}

pub(super) fn control(s: &State, ctl: &Control, target: &DeviceId) -> El {
    let id = ctl.id.clone();
    let mut block = col().key(format!("row-{id}")).w_full();
    let left = label(&ctl.label, 13.5, 520.0, INK)
        .shrink()
        .min_w(0.0)
        .wrap();
    let line = row()
        .w_full()
        .min_h(38.0)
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
                target.set(&id, json!(!v)),
            )));
        }
        "range" => {
            if let (Some(min), Some(max), Some(v)) = (ctl.min, ctl.max, ctl.value.as_i64()) {
                let target = target.clone();
                let setting = id.clone();
                block = block.child(value_slider(
                    s,
                    &id,
                    &ctl.label,
                    v as i32,
                    Scale {
                        min,
                        max,
                        step: ctl.step.unwrap_or(1),
                        unit: ctl.unit.as_deref(),
                    },
                    move |v| target.set(&setting, json!(v)),
                ));
            }
        }
        "choice"
            if ctl.options.len() == 2
                && ctl.options.iter().all(|o| o.label.chars().count() <= 10) =>
        {
            let mut segment = row()
                .role("radiogroup")
                .label(&ctl.label)
                .gap(2.)
                .padding(2.)
                .radius(7.)
                .fill(c("#211E2B"));
            for opt in &ctl.options {
                let set = target.set(&id, opt.value.clone());
                let selected = ctl.value == opt.value;
                let node = row()
                    .key(format!("option-{id}-{}", opt.value))
                    .role("radio")
                    .checked(selected)
                    .label(&opt.label)
                    .center()
                    .h(25.)
                    .px(10.)
                    .radius(5.)
                    .fill(if selected {
                        c("#493464")
                    } else {
                        Color::TRANSPARENT
                    })
                    .child(label(
                        &opt.label,
                        12.,
                        570.,
                        if selected { INK } else { MUTED },
                    ));
                segment = segment.child(interactive(node, s.pending.is_none(), move |s| {
                    if !selected {
                        s.act(set.clone())
                    }
                }));
            }
            block = block.child(line.child(segment));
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
                        .shrink()
                        .min_w(0.)
                        .child(
                            label(ctl.displayed(), 12.5, 560.0, ACCENT)
                                .shrink()
                                .min_w(0.)
                                .truncate(),
                        )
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
                    let set = target.set(&id, opt.value.clone());
                    options = options.child(interactive(choice, s.pending.is_none(), move |s| {
                        s.act(set.clone())
                    }));
                }
                block = block.child(options);
            }
        }
        _ => block = block.child(line.child(label(ctl.displayed(), 12.0, 500.0, MUTED))),
    }
    block.child(rule())
}

pub(super) fn detail(name: &str, value: impl Into<String>) -> El {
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
