//! Capture a logical chord in the focused editor control. Playback uses keysyms.
use super::{Launcher, color, shortcut};
use rune::{El, Key, KeyEvent, Mods, TextStyle, Tx, row, text};

const FIELD: &str = "shortcut-chord";

pub(super) fn arm(s: &mut Launcher, tx: &mut Tx) {
    s.recording = Some(Mods::default());
    s.message.clear();
    tx.focus(FIELD, true);
}

fn modifiers(m: Mods) -> Vec<&'static str> {
    [
        (m.ctrl || m.cmd, "Ctrl"),
        (m.alt, "Alt"),
        (m.shift, "Shift"),
        (m.logo, "Super"),
    ]
    .into_iter()
    .filter_map(|(held, name)| held.then_some(name))
    .collect()
}

fn character(c: char) -> Option<String> {
    match c {
        ' ' => Some("Space".into()),
        '+' => Some("Plus".into()),
        c if c.is_ascii_graphic() => Some(c.to_ascii_uppercase().to_string()),
        _ => None,
    }
}

fn chord(event: &KeyEvent, base: Option<char>) -> Option<String> {
    let name = match &event.key {
        Key::Command(c) => character(base.unwrap_or(*c))?,
        Key::Text(s) => {
            let mut chars = s.chars();
            let c = chars.next()?;
            if chars.next().is_some() {
                return None;
            }
            character(base.unwrap_or(c))?
        }
        Key::Function(n) => format!("F{n}"),
        Key::Enter => "Enter".into(),
        Key::Escape => "Escape".into(),
        Key::Tab => "Tab".into(),
        Key::Backspace => "Backspace".into(),
        Key::Delete => "Delete".into(),
        Key::Insert => "Insert".into(),
        Key::Home => "Home".into(),
        Key::End => "End".into(),
        Key::PageUp => "PageUp".into(),
        Key::PageDown => "PageDown".into(),
        Key::Left => "Left".into(),
        Key::Right => "Right".into(),
        Key::Up => "Up".into(),
        Key::Down => "Down".into(),
        _ => return None,
    };
    let mut parts = modifiers(event.mods);
    parts.push(&name);
    let value = parts.join("+");
    shortcut::keys(&value).ok().map(|_| value)
}

fn capture(s: &mut Launcher, event: &KeyEvent, tx: &mut Tx) -> bool {
    if tx.key_repeat() {
        return true;
    }
    if s.recording.is_none() {
        return false;
    }
    match event.key {
        Key::Modifier { .. } => s.recording = Some(event.mods),
        Key::Escape if modifiers(event.mods).is_empty() => {
            s.recording = None;
            s.message.clear();
        }
        _ => match chord(event, tx.key_base()) {
            Some(value) => {
                s.chord = value;
                s.recording = None;
                s.message.clear();
            }
            None => s.message = "That key is unsupported. Press another combination.".into(),
        },
    }
    true
}

pub(super) fn view(s: &Launcher) -> El {
    let label = match s.recording {
        Some(m) => {
            let parts = modifiers(m);
            if parts.is_empty() {
                "Press your shortcut…".into()
            } else {
                format!("{} + …", parts.join("+"))
            }
        }
        None if s.chord.is_empty() => "Record shortcut".into(),
        None => format!("{}   ·   Record again", s.chord),
    };
    let active = s.recording.is_some();
    row()
        .key(FIELD)
        .role("button")
        .label(&label)
        .focusable(true)
        .w_full()
        .h(38.)
        .px(10.)
        .center_y()
        .radius(6.)
        .fill(color(if active { "#392943" } else { "#231D2A" }))
        .border(1., color(if active { "#BE90DD" } else { "#705980" }))
        .child(
            text(&label)
                .truncate()
                .color(color("#F1E9F7"))
                .font(TextStyle::new(13., 600.)),
        )
        .on_press_tx(arm)
        .on_focus_change(|s: &mut Launcher, focused, _| {
            if !focused {
                s.recording = None;
            }
        })
        .on_key_preview(capture)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Env, Runtime};

    #[test]
    fn captures_before_shortcut_dispatch_and_preserves_a_cancelled_edit() {
        let mut rt = Runtime::new(
            Launcher::default(),
            |s, _| {
                rune::col()
                    .child(view(s))
                    .child(rune::el().key("other").size(30., 30.).focusable(true))
            },
            (320., 200.),
            Env::new(true, 1.),
        );
        rt.frame(0.);
        let (x, y) = rt.find(FIELD).unwrap();
        let click = |rt: &mut Runtime<Launcher>, x, y| {
            rt.pointer_down(x, y);
            rt.pointer_up(x, y);
            rt.frame(0.);
        };
        click(&mut rt, x, y);
        let mods = Mods {
            ctrl: true,
            cmd: true,
            shift: true,
            ..Default::default()
        };
        rt.key(KeyEvent {
            key: Key::Command('t'),
            mods,
        });
        rt.frame(0.);
        assert_eq!(rt.state.chord, "Ctrl+Shift+T");
        assert!(rt.state.recording.is_none());
        click(&mut rt, x, y);
        rt.key(KeyEvent {
            key: Key::Escape,
            mods: Default::default(),
        });
        rt.frame(0.);
        assert_eq!(rt.state.chord, "Ctrl+Shift+T");
        assert!(rt.state.recording.is_none());
        click(&mut rt, x, y);
        let (ox, oy) = rt.find("other").unwrap();
        click(&mut rt, ox, oy);
        rt.key(KeyEvent {
            key: Key::Text("x".into()),
            mods: Default::default(),
        });
        rt.frame(0.);
        assert_eq!(rt.state.chord, "Ctrl+Shift+T");
        assert!(rt.state.recording.is_none());
    }
    #[test]
    fn captured_keys_round_trip_to_playback() {
        for (key, base, mods, expected) in [
            (
                Key::Text("?".into()),
                Some('/'),
                Mods {
                    shift: true,
                    ..Default::default()
                },
                "Shift+/",
            ),
            (
                Key::Command(' '),
                None,
                Mods {
                    ctrl: true,
                    ..Default::default()
                },
                "Ctrl+Space",
            ),
            (Key::Function(12), None, Mods::default(), "F12"),
            (
                Key::Tab,
                None,
                Mods {
                    alt: true,
                    ..Default::default()
                },
                "Alt+Tab",
            ),
            (Key::Text("+".into()), None, Mods::default(), "Plus"),
        ] {
            let value = chord(&KeyEvent { key, mods }, base).unwrap();
            assert_eq!(value, expected);
            assert!(shortcut::keys(&value).is_ok());
        }
    }
}
