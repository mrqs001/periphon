use std::cell::RefCell;
use std::process::Command;

use crate::state::{self, State};

use rune::{App, AppSpec, Tray, TrayEvent, TrayIcon, TrayItem, TraySpec};

const APP_ID: &str = "io.github.headset.Control";
thread_local! {
    // The shell and its poll hook run on the window thread.
    static TRAY: RefCell<Option<(Tray, String)>> = const { RefCell::new(None) };
}

pub fn poll(s: &mut State, clock: f64, tx: &mut rune::Tx) -> bool {
    let changed = state::poll(s, clock, tx);
    if changed {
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
    let runtime = std::env::current_exe()
        .ok()
        .map(|exe| exe.with_file_name("runtime").join("_internal"))
        .filter(|dir| dir.is_dir());
    let mut command = if let Some(dir) = runtime {
        let mut cmd = Command::new(dir.join("bin/busctl"));
        cmd.env("LD_LIBRARY_PATH", dir);
        cmd
    } else {
        Command::new("busctl")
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

fn register<S: 'static>(app: &App<S>) -> Result<Tray, String> {
    let (width, height, rgba) = rune::image::svg_rgba(ICON, 64).map_err(|e| e.to_string())?;
    let spec = TraySpec::new(APP_ID, "Periphon", TrayIcon::rgba(width, height, rgba))
        .tooltip("Periphon · Finding devices…")
        .menu(vec![
            TrayItem::action("show", "Show Periphon"),
            TrayItem::Separator,
            TrayItem::action("quit", "Quit"),
        ]);
    let window = app.handle();
    Tray::new(spec, move |event| match event {
        TrayEvent::Activate { token: Some(token) } => window.activate(token),
        TrayEvent::Activate { token: None } => window.open(),
        TrayEvent::Menu(action) if action == "show" => window.open(),
        TrayEvent::Menu(action) if action == "quit" => window.quit(),
        _ => {}
    })
    .map_err(|err| err.to_string())
}

pub fn run<S: 'static>(spec: AppSpec<S>) {
    rune::set_app_id(APP_ID);
    let app = App::new(spec);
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
    if !tray_only && !panel_has_tray() {
        app.run();
        return;
    }
    match register(&app) {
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
