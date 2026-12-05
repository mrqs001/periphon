use std::cell::RefCell;

use crate::state::{self, State};

use rune::{App, AppSpec, Tray, TrayEvent, TrayIcon, TrayItem, TraySpec};

const APP_ID: &str = "io.github.headset.Control";
thread_local! {
    // The shell and its poll hook run on the window thread.
    static POPUP: RefCell<Option<rune::OverlayHandle<State>>> = const { RefCell::new(None) };
    static FALLBACK: RefCell<Option<rune::AppHandle<State>>> = const { RefCell::new(None) };
    static TRAY: RefCell<Option<(Tray, String)>> = const { RefCell::new(None) };
}

pub fn poll(s: &mut State, clock: f64, tx: &mut rune::Tx) -> bool {
    let changed = state::poll(s, clock, tx);
    if changed {
        POPUP.with_borrow(|slot| {
            if let Some(p) = slot {
                let state = s.headset.clone();
                let devices = s.peripherals.clone();
                let error = s.peripheral_error.clone();
                let pending = s.pending;
                let notice = s.notice.clone();
                let playback = s.playback.clone();
                let loaded = (s.headset_loaded, s.peripherals_loaded);
                p.update(move |panel, _| {
                    panel.apply(crate::protocol::Message::Observation(
                        crate::protocol::Observation::Headset {
                            state: Box::new(state),
                        },
                    ));
                    panel.apply(crate::protocol::Message::Observation(
                        crate::protocol::Observation::Devices { devices, error },
                    ));
                    panel.headset_loaded = loaded.0;
                    panel.peripherals_loaded = loaded.1;
                    panel.pending = pending;
                    panel.notice = notice;
                    panel.playback = playback;
                });
            }
        });
        TRAY.with_borrow_mut(|slot| {
            let Some((icon, previous)) = slot else { return };
            let mut lines = vec!["Periphon".to_string()];
            if s.knows_headset() {
                let mut parts = vec!["QuietComfort Ultra".to_string()];
                if s.headset.connected {
                    if let Some(level) = s
                        .headset
                        .battery
                        .map(u64::from)
                        .or_else(|| s.headset.vendor.info["battery"].as_u64())
                    {
                        parts.push(format!("{level}%"));
                    }
                    if let Some(mode) = s
                        .headset
                        .vendor
                        .controls
                        .iter()
                        .find(|c| c.id == "mode")
                        .and_then(|c| c.options.iter().find(|o| o.value == c.value))
                    {
                        parts.push(mode.label.clone());
                    }
                    if parts.len() == 1 {
                        parts.push("Connected".into());
                    }
                } else {
                    parts.push("Offline".into());
                }
                lines.push(parts.join(" · "));
            }
            for p in &s.peripherals {
                let status = if !p.connected {
                    "Offline".into()
                } else {
                    p.battery
                        .map_or_else(|| "Connected".into(), |v| format!("{v}%"))
                };
                lines.push(format!("{} · {status}", p.name));
            }
            if lines.len() == 1 {
                lines.push(
                    if s.headset_loaded && s.peripherals_loaded {
                        "No devices found"
                    } else {
                        "Finding devices…"
                    }
                    .into(),
                );
            }
            let tooltip = lines.join("\n");
            if tooltip != *previous {
                icon.set_tooltip(tooltip.clone());
                *previous = tooltip;
            }
        });
    }
    changed
}

const ICON: &[u8] = include_bytes!("../assets/periphon.svg");

// Rune registers a StatusNotifierItem even if no panel currently consumes it.
// Keep a windowless app only while the desktop actually offers a tray.
fn bus_flag(args: &[&str]) -> bool {
    let Ok(mut command) = periphon::linux::command("busctl") else {
        return false;
    };
    command
        .args(["--user", "--timeout=1s", "--no-pager"])
        .args(args)
        .output()
        .is_ok_and(|result| result.status.success() && result.stdout.trim_ascii() == b"b true")
}

fn panel_has_tray() -> bool {
    bus_flag(&[
        "get-property",
        "org.kde.StatusNotifierWatcher",
        "/StatusNotifierWatcher",
        "org.kde.StatusNotifierWatcher",
        "IsStatusNotifierHostRegistered",
    ])
}

fn already_running() -> bool {
    bus_flag(&[
        "call",
        "org.freedesktop.DBus",
        "/org/freedesktop/DBus",
        "org.freedesktop.DBus",
        "NameHasOwner",
        "s",
        APP_ID,
    ])
}

fn hide_popup() {
    POPUP.with_borrow(|slot| {
        if let Some(popup) = slot {
            popup.hide();
        }
    });
}

fn controls_popup(s: &State, cx: &mut rune::Cx<State>) -> rune::El {
    let content = crate::ui::view(s, cx)
        .size(420., 550.)
        .on_press(|_: &mut State| {});
    let content = if let Some((x, y)) = s.popup_anchor {
        content.absolute(x, y)
    } else {
        content.pin(None, None, Some(14.), Some(56.))
    };
    crate::popup::viewport(
        content,
        |s: &mut State, p| {
            if s.popup_anchor.is_none() {
                let above = p.y > p.h / 2.;
                let y = if above { p.y - 558. } else { p.y + 8. };
                s.popup_anchor = Some((
                    crate::popup::clamp_origin(p.x, 210., 420., p.w),
                    crate::popup::clamp_origin(y, 0., 550., p.h),
                ));
            }
        },
        |_, _| true,
        |_, _| hide_popup(),
    )
}
fn register(app: &App<State>, popup: rune::OverlayHandle<State>) -> Result<Tray, String> {
    let (width, height, rgba) = rune::image::svg_rgba(ICON, 64).map_err(|e| e.to_string())?;
    let spec = TraySpec::new(APP_ID, "Periphon", TrayIcon::rgba(width, height, rgba))
        .tooltip("Periphon · Finding devices…")
        .menu(vec![
            TrayItem::action("show", "Show Periphon"),
            TrayItem::action("ring", "Actions Ring"),
            TrayItem::Separator,
            TrayItem::action("quit", "Quit"),
        ]);
    let window = app.handle();
    Tray::new(spec, move |event| match event {
        TrayEvent::Activate { token } => {
            if popup.availability() == rune::Availability::Unavailable {
                if let Some(t) = token {
                    window.activate(t)
                } else {
                    window.open()
                }
            } else {
                popup.update(|s, _| s.popup_anchor = None);
                popup.show();
                popup.request_keys();
            }
        }
        TrayEvent::Menu(action) if action == "ring" => window.update(|s, _| {
            crate::ring::open(
                s.peripherals
                    .iter()
                    .find(|p| p.info["Actions Ring"] == "Ready")
                    .map(|p| p.id.clone()),
                false,
            )
        }),
        TrayEvent::Menu(action) if action == "show" => window.open(),
        TrayEvent::Menu(action) if action == "quit" => window.quit(),
        _ => {}
    })
    .map_err(|err| err.to_string())
}

pub fn run(spec: AppSpec<State>) {
    rune::set_app_id(APP_ID);
    let mut app = App::new(spec);
    if rune::is_headless() {
        app.run();
        return;
    }
    let tray_only = std::env::args_os().skip(1).any(|arg| arg == "--tray");
    // A login activation must not raise an existing window. Normal launcher
    // activations still use Rune's single-instance forwarding to show it.
    if (tray_only && already_running()) || !rune::single_instance(APP_ID) {
        return;
    }
    // Rune's StatusNotifierItem registers again when the panel becomes ready.
    // At login, it can start before Plasma has announced its watcher.
    crate::ring::register(&mut app);
    if !tray_only && !panel_has_tray() {
        app.run();
        return;
    }
    let main = app.handle();
    let mut panel = State::default();
    panel.forward = Some(Box::new(move |action| {
        main.update(move |s, _| s.act(action))
    }));
    let popup = app.overlay(
        rune::OverlaySpec {
            name: "Periphon device controls",
            size: (420., 550.),
            edge: rune::ScreenEdge::Bottom,
            margin: 56.,
            align: rune::Align::End,
            inset: 14.,
            interactive: true,
            view: controls_popup,
        }
        .options(rune::OverlayOptions {
            placement: Some(rune::OverlayPlacement::FullScreen),
            input: rune::OverlayInput::All,
            level: rune::OverlayLevel::AboveStatus,
            keys: rune::KeyPolicy::OnDemand,
            display: rune::DisplayTarget::UnderPointer,
            ..Default::default()
        })
        .release_gpu_when_hidden()
        .on_key(|_, e, _| {
            if e.key == rune::Key::Escape {
                hide_popup();
                true
            } else {
                false
            }
        })
        .on_focus(|s, focused, _| {
            if !focused && s.panel_focused {
                hide_popup()
            }
            s.panel_focused = focused
        })
        .on_availability(|_, v, _| {
            if v == rune::Availability::Unavailable {
                FALLBACK.with_borrow(|h| {
                    if let Some(h) = h {
                        h.open()
                    }
                })
            }
        }),
        panel,
    );
    FALLBACK.with_borrow_mut(|s| *s = Some(app.handle()));
    POPUP.with_borrow_mut(|s| *s = Some(popup.clone()));
    match register(&app, popup) {
        Ok(tray) => {
            TRAY.with_borrow_mut(|slot| *slot = Some((tray, String::new())));
            let app = if tray_only { app.windowless() } else { app };
            app.keep_running()
                .release_gpu_when_closed()
                .on_close(|_, tx| {
                    if !panel_has_tray() {
                        tx.quit();
                    }
                })
                .run();
            TRAY.with_borrow_mut(|slot| *slot = None);
        }
        Err(err) => {
            eprintln!("Periphon: unable to register the system tray icon: {err}");
            if !tray_only {
                app.run();
            }
        }
    }
}
