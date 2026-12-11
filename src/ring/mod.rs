//! A device can request this launcher without knowing about desktop applications.
mod config;
mod dispatch;
mod editor;
mod focus;
mod folder;
mod recorder;
mod shortcut;
mod view;
use config::{Action, Entry, Profiles, load};
use view::view;
mod glyphs;

use rune::{
    Align, App, Cx, DisplayTarget, El, KeyPolicy, OverlayHandle, OverlayOptions, OverlaySpec,
    ScreenEdge,
};

use std::{cell::RefCell, process::Command};
thread_local! {static STANDALONE_ACTION:RefCell<Option<(Action,Option<focus::Window>)>>=const{RefCell::new(None)};}
#[derive(Default)]
struct Launcher {
    entries: Vec<Entry>,
    profiles: Profiles,
    profile: Option<String>,
    target: Option<focus::Window>,
    choose_profile: bool,
    removing: Option<usize>,
    shortcut_form: bool,
    folder_input: Option<rune::TextEdit>,
    picking_folder: bool,
    chord: String,
    recording: Option<rune::Mods>,
    caption: rune::TextEdit,
    anchor: Option<(f32, f32)>,
    hovered: Option<usize>,
    origin: Option<String>,
    held: bool,
    host: Option<rune::AppHandle<crate::state::State>>,
    message: String,
    focused: bool,
    editing: bool,
    slot: Option<usize>,
    search: rune::TextEdit,
    apps: Vec<Entry>,
}
thread_local! {static RING:RefCell<Option<OverlayHandle<Launcher>>>=const{RefCell::new(None)};}
fn initial() -> Launcher {
    let mut s = Launcher::default();
    refresh(
        &mut s,
        if rune::is_headless() {
            None
        } else {
            focus::current()
        },
    );
    if std::env::args_os().any(|a| a == "--edit-actions-ring") {
        editor::begin(&mut s)
    }
    s
}
fn refresh(s: &mut Launcher, target: Option<focus::Window>) {
    s.target = target;
    s.choose_profile = false;
    s.removing = None;
    s.shortcut_form = false;
    s.folder_input = None;
    s.recording = None;
    match load() {
        Ok(profiles) => {
            s.profile = profiles.active(s.target.as_ref().map(|w| w.app.as_str()));
            s.entries = profiles.entries(s.profile.as_deref()).to_vec();
            s.profiles = profiles;
        }
        Err(e) => {
            s.entries.clear();
            s.message = e.to_string();
        }
    }
}
pub fn standalone() {
    let app = App::new(rune::AppSpec {
        min_size: Some((320., 320.)),
        ..rune::AppSpec::new("Periphon Actions Ring", (320., 320.), initial, view)
    })
    .modifier_keys()
    .window_options(rune::WindowOptions {
        borderless: true,
        transparent: true,
        always_on_top: true,
        resizable: false,
        ..Default::default()
    })
    .on_focus(|s, focused, tx| {
        if !focused && s.focused && !s.picking_folder {
            tx.quit()
        }
        s.focused = focused
    });
    if !rune::is_headless() && !rune::single_instance("io.github.periphon.ActionsRing") {
        return;
    }
    app.run();
    if let Some((action, target)) = STANDALONE_ACTION.take() {
        dispatch::execute(action, target)
    }
}
fn standalone_fallback(editing: bool) {
    if let Ok(mut child) = std::env::current_exe().and_then(|exe| {
        Command::new(exe)
            .arg(if editing {
                "--edit-actions-ring"
            } else {
                "--actions-ring"
            })
            .spawn()
    }) {
        std::thread::spawn(move || {
            let _ = child.wait();
        });
    }
}
fn color(s: &str) -> rune::Color {
    rune::color::hex(s).unwrap()
}
fn dismiss(s: &mut Launcher, tx: &mut rune::Tx) {
    s.held = false;
    s.hovered = None;
    if s.host.is_some() {
        // Rune manages an overlay's lifetime through its handle.
        RING.with_borrow(|slot| {
            if let Some(ring) = slot {
                ring.hide();
            }
        });
    } else {
        tx.close_window();
    }
}
fn select(s: &mut Launcher, index: usize, tx: &mut rune::Tx) {
    s.held = false;
    let Some(entry) = s.entries.get(index) else {
        return;
    };
    let action = entry.action.clone();
    if matches!(action, Action::Shortcut { .. }) && s.target.is_none() {
        s.message = "Open the ring over an application on KDE Plasma to send a shortcut.".into();
        return;
    }
    let target = s.target.clone();
    if s.host.is_some() {
        RING.with_borrow(|slot| {
            if let Some(r) = slot {
                r.after_hidden(move |_, _| {
                    std::thread::spawn(move || dispatch::execute(action, target));
                });
            }
        });
    } else {
        STANDALONE_ACTION.set(Some((action, target)));
    }
    dismiss(s, tx);
}
fn hover(s: &mut Launcher, index: usize, inside: bool) {
    if !inside {
        if s.hovered == Some(index) {
            s.hovered = None
        }
        return;
    }
    if s.hovered == Some(index) {
        return;
    }
    s.hovered = Some(index);
    if s.anchor.is_some()
        && let (Some(host), Some(id)) = (&s.host, s.origin.clone())
    {
        host.update(move |app, _| app.hover_feedback(id));
    }
}
fn overlay_view(s: &Launcher, cx: &mut Cx<Launcher>) -> El {
    let panel = view(s, cx);
    let panel = if let Some((x, y)) = s.anchor {
        panel.absolute(x, y)
    } else {
        panel
    };
    crate::popup::viewport(
        panel,
        |s: &mut Launcher, p| {
            if s.anchor.is_none() {
                s.anchor = Some((
                    crate::popup::clamp_origin(p.x, 160., 320., p.w),
                    crate::popup::clamp_origin(p.y, 160., 320., p.h),
                ));
            }
        },
        |s, p| s.editing || view::contains_action(s, p.x, p.y),
        dismiss,
    )
}
pub fn register(app: &mut App<crate::state::State>) {
    let spec = OverlaySpec {
        name: "Periphon Actions Ring",
        size: (320., 320.),
        edge: ScreenEdge::Bottom,
        margin: 66.,
        align: Align::Center,
        inset: 0.,
        interactive: true,
        view: overlay_view,
    }
    .options(OverlayOptions {
        placement: Some(rune::OverlayPlacement::FullScreen),
        input: rune::OverlayInput::All,
        level: rune::OverlayLevel::AboveStatus,
        keys: KeyPolicy::OnDemand,
        display: DisplayTarget::UnderPointer,
        ..Default::default()
    })
    .modifier_keys()
    .release_gpu_when_hidden()
    .on_availability(|_, v, _| {
        if v == rune::Availability::Unavailable {
            standalone_fallback(false)
        }
    })
    .on_key(|s, e, tx| {
        if e.key == rune::Key::Escape && s.recording.is_none() {
            dismiss(s, tx);
            true
        } else {
            false
        }
    })
    .on_focus(|s, focused, tx| {
        if !focused && s.focused && !s.picking_folder {
            dismiss(s, tx);
        }
        s.focused = focused
    });
    let state = Launcher {
        host: Some(app.handle()),
        ..Default::default()
    };
    RING.with_borrow_mut(|r| *r = Some(app.overlay(spec, state)));
}
pub fn open(device: Option<String>, held: bool) {
    show(device, held, false);
}
pub fn configure(device: String) {
    show(Some(device), false, true);
}
fn show(device: Option<String>, held: bool, editing: bool) {
    RING.with_borrow(|slot| {
        if let Some(r) = slot {
            if r.availability() == rune::Availability::Unavailable {
                standalone_fallback(editing);
                return;
            }
            let target = focus::current();
            let handle = r.clone();
            r.update(move |s, _| {
                if s.picking_folder {
                    return;
                }
                s.held = held;
                s.origin = device;
                s.hovered = None;
                s.anchor = None;
                s.editing = false;
                s.slot = None;
                s.message.clear();
                refresh(s, target);
                if editing {
                    editor::begin(s)
                }
                handle.show();
                handle.request_keys();
            });
        }
    })
}

pub fn release(device: &str) {
    let device = device.to_owned();
    RING.with_borrow(|slot| {
        if let Some(r) = slot {
            r.update(move |s, tx| {
                if s.origin.as_ref() != Some(&device) || !std::mem::take(&mut s.held) {
                    return;
                }
                if !s.editing
                    && tx.window_visible()
                    && let Some(i) = s.hovered
                {
                    select(s, i, tx)
                }
            });
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pointer_leave_from_previous_action_preserves_current_selection() {
        let mut s = Launcher::default();
        hover(&mut s, 0, true);
        hover(&mut s, 0, true);
        assert_eq!(s.hovered, Some(0));
        hover(&mut s, 2, true);
        hover(&mut s, 0, false);
        assert_eq!(s.hovered, Some(2));
        hover(&mut s, 2, false);
        assert_eq!(s.hovered, None);
    }
}
