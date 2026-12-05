use super::{Launcher, color, editor, glyphs, hover, select};
use rune::{Cx, El, TextStyle, col, row, text};
fn orbit(count: usize) -> f32 {
    if count > 6 { 88. } else { 73. }
}
fn bubble_center(index: usize, count: usize) -> (f32, f32) {
    let a = std::f32::consts::TAU * index as f32 / count as f32 - std::f32::consts::FRAC_PI_2;
    (160. + orbit(count) * a.cos(), 160. + orbit(count) * a.sin())
}
fn bubble_radius(active: bool) -> f32 {
    if active { 26. } else { 24. }
}
pub(super) fn contains_action(s: &Launcher, x: f32, y: f32) -> bool {
    if (x - 160.).hypot(y - 160.) <= 15. {
        return true;
    }
    (0..s.entries.len()).any(|i| {
        let (cx, cy) = bubble_center(i, s.entries.len());
        (x - cx).hypot(y - cy) <= bubble_radius(s.hovered == Some(i))
    })
}
pub(super) fn view(s: &Launcher, _: &mut Cx<Launcher>) -> El {
    if s.editing {
        return editor::view(s);
    }
    // The transparent space between bubbles leaves the underlying document visible.
    let mut panel = col()
        .size(320., 320.)
        .key("actions-ring")
        .on_press_tx(|s: &mut Launcher, tx| super::dismiss(s, tx));
    let radius = orbit(s.entries.len());
    panel = panel.child(
        rune::el()
            .absolute(160. - radius, 160. - radius)
            .size(radius * 2., radius * 2.)
            .radius(radius)
            .border(1., color("#B29FC4").alpha(0.38)),
    );
    let hub = row()
        .key("edit-actions")
        .role("button")
        .label("Edit ring")
        .focusable(true)
        .absolute(145., 145.)
        .size(30., 30.)
        .radius(15.)
        .center()
        .gap(2.5)
        .fill(color("#211D29"))
        .border(1., color("#786389"))
        .hover(color("#503466"))
        .children((0..3).map(|_| rune::el().size(3., 3.).radius(1.5).fill(color("#DEC9EF"))))
        .on_press(|s: &mut Launcher| {
            s.held = false;
            s.hovered = None;
            s.editing = true;
            s.slot = None;
            s.search = Default::default();
            s.apps = editor::installed();
            s.message.clear();
        });
    panel = panel.child(hub);
    for (i, e) in s.entries.iter().enumerate() {
        let (x, y) = bubble_center(i, s.entries.len());
        let hot = s.hovered == Some(i);
        let r = bubble_radius(hot);
        panel = panel.child(
            row()
                .key(format!("action-{i}"))
                .role("button")
                .label(&e.label)
                .focusable(true)
                .cursor(rune::Cursor::Pointer)
                .absolute(x - r, y - r)
                .size(r * 2., r * 2.)
                .radius(r)
                .center()
                .fill(color(if hot { "#694493" } else { "#211E28" }))
                .border(
                    if hot { 1.75 } else { 1.0 },
                    color(if hot { "#E0BEFF" } else { "#706979" }),
                )
                .child(glyphs::action(e, hot))
                .on_hover_change(move |s: &mut Launcher, on, _| hover(s, i, on))
                .on_press_tx(move |s: &mut Launcher, tx| select(s, i, tx)),
        );
        if hot {
            panel = panel.child(
                row()
                    .absolute((x - 65.).max(0.), y + 29.)
                    .w(130.)
                    .h(23.)
                    .center()
                    .child(
                        row()
                            .px(9.)
                            .h(21.)
                            .center()
                            .radius(10.5)
                            .fill(color("#221D2A"))
                            .child(
                                text(&e.label)
                                    .truncate()
                                    .color(color("#F5EFFA"))
                                    .font(TextStyle::new(11., 550.)),
                            ),
                    ),
            );
        }
    }
    if !s.message.is_empty() {
        panel = panel.child(
            text(&s.message)
                .absolute(12., 280.)
                .w(296.)
                .wrap()
                .color(color("#FFCBDB"))
                .font(TextStyle::new(11., 600.)),
        )
    }
    panel
}
