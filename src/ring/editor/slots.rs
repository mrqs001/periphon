//! Editable ring slots, with a second click required to remove an action.
use super::{Action, Launcher, action, color, edit_folder, edit_slot, save};
use crate::ring::{folder, glyphs};
use rune::{El, TextStyle, col, row, text};

pub(super) fn view(s: &Launcher) -> El {
    let mut items = col().w_full();
    for (i, e) in s.entries.iter().enumerate() {
        let label = match &e.action {
            Action::Shortcut { chord } if e.label != *chord => format!("{} · {chord}", e.label),
            _ => e.label.clone(),
        };
        if s.removing == Some(i) {
            items = items.child(
                row()
                    .w_full()
                    .h(37.)
                    .center_y()
                    .child(
                        text(format!("Remove {}?", e.label))
                            .font(TextStyle::new(12., 550.))
                            .color(color("#FFD2D9"))
                            .grow(1.)
                            .min_w(0.)
                            .truncate(),
                    )
                    .child(action("Cancel", |s| s.removing = None))
                    .child(
                        action("Remove", move |s| {
                            let mut entries = s.entries.clone();
                            entries.remove(i);
                            save(s, Some(entries))
                        })
                        .fill(color("#5B2B40")),
                    ),
            );
            continue;
        }
        let edit = row()
            .key(format!("edit-{i}"))
            .role("button")
            .label(&label)
            .focusable(true)
            .cursor(rune::Cursor::Pointer)
            .h(33.)
            .gap(8.)
            .px(5.)
            .center_y()
            .grow(1.)
            .min_w(0.)
            .radius(6.)
            .hover(color("#30273C"))
            .child(glyphs::action(e, false, 18.))
            .child(
                text(label)
                    .font(TextStyle::new(13., 550.))
                    .color(color("#F3EDFB"))
                    .min_w(0.)
                    .shrink()
                    .truncate(),
            )
            .on_press(move |s| edit_slot(s, i));
        let mut line = row().w_full().h(37.).center_y().gap(4.).child(edit);
        if let Action::Application { desktop, .. } = &e.action
            && folder::supported(desktop).is_some()
        {
            line = line.child(
                action("Folder…", move |s| edit_folder(s, i))
                    .h(27.)
                    .fill(color("#272131")),
            );
        }
        if s.entries.len() > 1 {
            line = line.child(
                row()
                    .key(format!("remove-{i}"))
                    .role("button")
                    .label(format!("Remove {}", e.label))
                    .focusable(true)
                    .cursor(rune::Cursor::Pointer)
                    .size(30., 30.)
                    .radius(6.)
                    .center()
                    .hover(color("#522A3B"))
                    .child(glyphs::remove())
                    .on_press(move |s: &mut Launcher| s.removing = Some(i)),
            );
        }
        items = items.child(line);
    }
    if s.entries.len() < 8 {
        items = items.child(
            action("+ Add action", |s| edit_slot(s, s.entries.len()))
                .center()
                .w_full()
                .fill(color("#302441")),
        )
    }
    if s.profile
        .as_ref()
        .is_some_and(|id| s.profiles.apps.contains_key(id))
    {
        items = items.child(action("Remove app override", |s| save(s, None)));
    }

    items
}
