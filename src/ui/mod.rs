//! Device header, navigation and the shared window shell.

mod bose;
mod header;
mod icons;
mod peripherals;
mod picker;
mod theme;
mod widgets;

use self::theme::{ACCENT, MUTED, SURFACE, WASH, c, label, note, rule};
use self::widgets::interactive;
use crate::protocol::Action;
use crate::state::{DeviceRef, Page, State};
use rune::{Color, Cx, El, ScrollSpec, col, el, icon, row};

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
        Some(DeviceRef::Peripheral(p)) if p.has_actions() => &[
            (Page::Listen, "Controls"),
            (Page::Actions, "Actions"),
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
            .h(36.0)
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
                "Discovery complete"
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
                    "In sync"
                },
                p.connected,
                Action::RefreshPeripherals,
            )
        }
        (false, Some(DeviceRef::Bose)) => {
            let page = match s.page {
                Page::Listen | Page::Actions => bose::listen(s),
                Page::Settings => bose::settings(s),
                Page::Device => bose::device(s),
            };
            (
                page,
                if !s.headset.connected {
                    "Headset offline"
                } else if s.headset.vendor.ready {
                    "In sync"
                } else {
                    "Bluetooth connected"
                },
                s.headset.connected,
                Action::Refresh,
            )
        }
        (false, None) => unreachable!("empty device selection always opens the picker"),
    };
    let waiting = !choosing && s.waiting();
    let content = if waiting {
        content.disabled(true).opacity(0.65)
    } else {
        content
    };
    let status = if !s.headset_loaded && s.notice.is_some() {
        "Service offline"
    } else if s.pending.is_some() {
        "Waiting for confirmation…"
    } else if waiting {
        "Showing last readings"
    } else {
        status
    };
    let refresh_title = if !s.headset_loaded && s.notice.is_some() {
        "Retry"
    } else {
        "Refresh"
    };
    let refresh_button = row()
        .key("refresh")
        .role("button")
        .label(refresh_title)
        .center()
        .gap(5.)
        .px(8.)
        .h(30.)
        .radius(6.)
        .child(icon(&icons::REFRESH, 15.).color(c(ACCENT)))
        .child(label(refresh_title, 12., 570., ACCENT));
    let footer = row()
        .key("status-bar")
        .w_full()
        .h(39.0)
        .center_y()
        .justify_between()
        .px(20.0)
        .fill(c("#17151F"))
        .child(
            row()
                .center_y()
                .gap(7.0)
                .child(
                    el().size(6.0, 6.0)
                        .radius(3.0)
                        .fill(c(if connected && !waiting { ACCENT } else { MUTED })),
                )
                .child(label(status, 11.5, 530.0, MUTED)),
        )
        .child(interactive(refresh_button, s.pending.is_none(), move |s| {
            s.act(refresh.clone())
        }));
    let mut root = col()
        .key("headset")
        .w_full()
        .h_full()
        .min_h(0.0)
        .fill(c(SURFACE))
        .child(header::view(s));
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
            .child(col().w_full().px(20.0).py(10.0).child(content)),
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::Message;
    use rune::{Env, Runtime};
    use serde_json::json;
    use std::{cell::RefCell, rc::Rc};

    fn click(rt: &mut Runtime<State>, key: &str) {
        let (x, y) = rt.find(key).unwrap_or_else(|| panic!("missing {key}"));
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.);
    }

    #[test]
    fn switch_devices_and_step_the_selected_range() {
        let log = Rc::new(RefCell::new(Vec::new()));
        let requests = log.clone();
        let mut s = State::default();
        s.forward = Some(Box::new(move |action| {
            requests.borrow_mut().push(action.request(1))
        }));
        s.apply(serde_json::from_value(json!({"event":"peripherals","devices":[
            {"id":"mouse","kind":"mouse","name":"Mouse","connected":true,
             "info":{"Actions Ring":"Ready"},"controls":[
             {"type":"range","id":"dpi","label":"Sensitivity","group":"Pointer","min":200,"max":8000,"step":50,"value":1600}]},
            {"id":"keys","kind":"keyboard","name":"Keys","connected":true,"controls":[
             {"type":"range","id":"timeout","label":"Timeout","group":"Lighting","min":5,"max":600,"step":5,"value":45}]}
        ]})).unwrap());
        let mut rt = Runtime::new(s, view, (420., 550.), Env::new(true, 1.));
        rt.frame(0.);
        click(&mut rt, "dpi-Increase");
        assert_eq!(
            log.borrow()[0],
            json!({"action":"setPeripheral","device":"mouse","key":"dpi","value":1650,"id":1})
        );
        rt.state.apply(Message::Reply {
            id: 0,
            ok: true,
            error: None,
        });
        rt.frame(0.);
        click(&mut rt, "nav-Actions");
        assert!(rt.find("configure-actions-ring").is_some());
        click(&mut rt, "quick-1");
        assert!(rt.find("nav-Actions").is_none());
        click(&mut rt, "timeout-Decrease");
        assert_eq!(
            log.borrow()[1],
            json!({"action":"setPeripheral","device":"keys","key":"timeout","value":40,"id":1})
        );
    }
}
