use super::{Action, Launcher, color, editor, glyphs, hover, select};
use rune::{Cx, El, TextStyle, col, el, row, text};

const CENTER: f32 = 160.;
const HUB: f32 = 47.;
const BUTTON: f32 = 26.;

fn orbit(count: usize) -> f32 {
    if count > 6 { 90. } else { 82. }
}

fn point(index: usize, count: usize, radius: f32) -> (f32, f32) {
    let a = std::f32::consts::TAU * index as f32 / count as f32;
    (CENTER + radius * a.sin(), CENTER - radius * a.cos())
}

fn disc(x: f32, y: f32, r: f32) -> El {
    row()
        .absolute(x - r, y - r)
        .size(2. * r, 2. * r)
        .radius(r)
        .center()
}

pub(super) fn contains_action(s: &Launcher, x: f32, y: f32) -> bool {
    if (x - CENTER).hypot(y - CENTER) <= HUB {
        return true;
    }
    let n = s.entries.len();
    (0..n).any(|i| {
        let (cx, cy) = point(i, n, orbit(n));
        (x - cx).hypot(y - cy) <= BUTTON
    })
}

// Keep labels inside the hub so they never cover the next action or steal hover.
fn hub(s: &Launcher) -> El {
    let mut content = col().center().gap(4.);
    if let Some(entry) = s.hovered.and_then(|i| s.entries.get(i)) {
        let label = entry.label.trim();
        let line = |value: &str| {
            text(value)
                .font(TextStyle::new(
                    if label.chars().count() > 12 {
                        11.5
                    } else {
                        12.5
                    },
                    650.,
                ))
                .color(color("#F5EFFF"))
                .truncate()
        };
        let split = label
            .match_indices(char::is_whitespace)
            .min_by_key(|(i, _)| i.abs_diff(label.len() / 2));
        if label.chars().count() > 12
            && let Some((at, _)) = split
        {
            let (top, bottom) = label.split_at(at);
            content = content.child(
                col()
                    .center()
                    .w_full()
                    .child(line(top))
                    .child(line(bottom.trim())),
            );
        } else {
            content = content.child(line(label));
        }
        if let Action::Shortcut { chord } = &entry.action
            && *chord != entry.label
        {
            content = content.child(
                text(chord)
                    .font(TextStyle::new(10.5, 550.))
                    .color(color("#CCADFF"))
                    .truncate(),
            );
        }
    } else {
        content = content.child(glyphs::edit()).child(
            text("Edit ring")
                .font(TextStyle::new(11.5, 550.))
                .color(color("#CFBFDF")),
        );
    }
    disc(CENTER, CENTER, HUB)
        .key("edit-actions")
        .role("button")
        .label("Edit ring")
        .focusable(true)
        .cursor(rune::Cursor::Pointer)
        .fill(color("#14111D"))
        .border(1., color("#493957"))
        .hover(color("#302442"))
        .child(content.w(83.))
        .on_press(editor::begin)
}

pub(super) fn view(s: &Launcher, _: &mut Cx<Launcher>) -> El {
    if s.editing {
        return editor::view(s);
    }
    let count = s.entries.len();
    let radius = orbit(count);
    let rim = radius + BUTTON + 10.;
    let mut panel = col()
        .size(320., 320.)
        .key("actions-ring")
        .on_press_tx(|s: &mut Launcher, tx| super::dismiss(s, tx))
        .child(disc(CENTER, CENTER, rim + 4.).fill(color("#090610").alpha(0.32)))
        .child(
            disc(CENTER, CENTER, rim)
                .fill(color("#191621").alpha(0.97))
                .border(1., color("#736186")),
        )
        .child(disc(CENTER, CENTER, radius).border(1., color("#453B55")));
    // Small registration marks keep the orbit visible between sparse actions.
    let subdivisions = if count > 4 { 2 } else { 4 };
    for i in 0..count * subdivisions {
        if i % subdivisions == 0 {
            continue;
        }
        let (x, y) = point(i, count * subdivisions, radius);
        panel = panel.child(
            disc(
                x,
                y,
                if i % subdivisions == subdivisions / 2 {
                    2.
                } else {
                    1.25
                },
            )
            .fill(color("#857494")),
        );
    }
    panel = panel.child(hub(s));
    for (i, e) in s.entries.iter().enumerate() {
        let (x, y) = point(i, count, radius);
        let hot = s.hovered == Some(i);
        if hot {
            panel = panel.child(disc(x, y, BUTTON + 5.).fill(color("#A66BFF").alpha(0.24)));
        }
        panel = panel.child(
            disc(x, y, BUTTON)
                .key(format!("action-{i}"))
                .role("button")
                .label(&e.label)
                .focusable(true)
                .cursor(rune::Cursor::Pointer)
                .fill(color(if hot { "#C8A4FF" } else { "#2C2739" }))
                .border(1., color(if hot { "#F2DBFF" } else { "#504860" }))
                .child(glyphs::action(e, hot, if hot { 26. } else { 24. }))
                .on_hover_change(move |s: &mut Launcher, on, _| hover(s, i, on))
                .on_press_tx(move |s: &mut Launcher, tx| select(s, i, tx)),
        );
    }
    if !s.message.is_empty() {
        panel = panel.child(
            el().absolute(12., 276.)
                .w(296.)
                .px(10.)
                .py(5.)
                .radius(8.)
                .fill(color("#241926"))
                .child(
                    text(&s.message)
                        .wrap()
                        .color(color("#FFCBDB"))
                        .font(TextStyle::new(11., 600.)),
                ),
        );
    }
    panel
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ring_targets_stay_separate_at_every_capacity() {
        for n in 1..=8 {
            let mut s = Launcher::default();
            s.entries.resize(n, super::super::Entry::screenshot());
            assert!(contains_action(&s, CENTER, CENTER));
            assert!(!contains_action(&s, 4., 4.));
            for i in 0..n {
                let (x, y) = point(i, n, orbit(n));
                assert!(contains_action(&s, x, y));
                assert!(orbit(n) > HUB + BUTTON);
                if n > 1 {
                    let (u, v) = point((i + 1) % n, n, orbit(n));
                    assert!((x - u).hypot(y - v) > 2. * BUTTON + 5.);
                }
            }
        }
    }
}
