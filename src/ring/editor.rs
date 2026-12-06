use super::{
    Action, Entry, Launcher, color,
    config::{ProfileMode, Profiles, app_id, roots},
};
use rune::{El, ScrollSpec, TextStyle, col, row, text};
use std::{collections::BTreeMap, fs};
pub(super) fn begin(s: &mut Launcher) {
    s.held = false;
    s.hovered = None;
    s.editing = true;
    s.slot = None;
    s.search = Default::default();
    s.apps = installed();
    s.message.clear();
}
fn installed() -> Vec<Entry> {
    let mut apps = BTreeMap::new();
    for root in roots() {
        let Ok(files) = fs::read_dir(root.join("applications")) else {
            continue;
        };
        for f in files.flatten() {
            let id = f.file_name().to_string_lossy().into_owned();
            if !id.ends_with(".desktop") || apps.contains_key(&id) {
                continue;
            }
            let Ok(body) = fs::read_to_string(f.path()) else {
                continue;
            };
            let group = body
                .lines()
                .skip_while(|l| l.trim() != "[Desktop Entry]")
                .skip(1)
                .take_while(|l| !l.starts_with('['))
                .collect::<Vec<_>>();
            let get = |prefix: &str| group.iter().find_map(|s| s.strip_prefix(prefix));
            let name = get("Name=").filter(|_| {
                get("Type=") == Some("Application")
                    && get("Hidden=") != Some("true")
                    && get("NoDisplay=") != Some("true")
            });
            apps.insert(id, name.map(str::to_string));
        }
    }
    let mut entries: Vec<_> = apps
        .into_iter()
        .filter_map(|(desktop, label)| Some(Entry::app(label?.chars().take(24).collect(), desktop)))
        .collect();
    entries.sort_by_key(|e| e.label.to_lowercase());
    entries
}
fn button(label: &str) -> El {
    row()
        .role("button")
        .label(label)
        .focusable(true)
        .h(32.)
        .px(8.)
        .center_y()
        .radius(5.)
        .hover(color("#392A46"))
        .child(
            text(label)
                .truncate()
                .color(color("#F1E9F7"))
                .font(TextStyle::new(13., 550.)),
        )
}
fn action(label: &str, f: impl Fn(&mut Launcher) + 'static) -> El {
    button(label).on_press(f)
}
fn profile(s: &mut Launcher, id: Option<String>) {
    s.entries = s.profiles.entries(id.as_deref()).to_vec();
    s.profile = id;
    s.slot = None;
    s.choose_profile = false;
    s.shortcut_form = false;
    s.folder_input = None;
    s.recording = None;
    s.message.clear();
    s.search = Default::default();
}
fn use_active(s: &mut Launcher) {
    let selected = s.profiles.active(s.target.as_ref().map(|w| w.app.as_str()));
    profile(s, selected);
}
fn select_mode(s: &mut Launcher, mode: ProfileMode) {
    match Profiles::set_mode(mode) {
        Ok(profiles) => {
            s.profiles = profiles;
            use_active(s);
        }
        Err(e) => s.message = e.to_string(),
    }
}
fn save(s: &mut Launcher, entries: Option<Vec<Entry>>) {
    match s.profiles.update(s.profile.as_deref(), entries) {
        Ok(next) => {
            s.profiles = next;
            profile(s, s.profile.clone());
        }
        Err(e) => s.message = e.to_string(),
    }
}
fn assign(s: &mut Launcher, entry: Entry) {
    let Some(i) = s.slot else { return };
    let mut entries = s.entries.clone();
    if i == entries.len() {
        entries.push(entry)
    } else if let Some(slot) = entries.get_mut(i) {
        *slot = entry
    } else {
        return;
    }
    save(s, Some(entries));
}
fn edit_slot(s: &mut Launcher, i: usize) {
    s.slot = Some(i);
    s.shortcut_form = false;
    s.folder_input = None;
    s.recording = None;
    s.search = Default::default();
    s.caption = Default::default();
    s.chord = Default::default();
    if let Some(Entry {
        label,
        action: Action::Shortcut { chord },
    }) = s.entries.get(i)
    {
        s.caption = rune::TextEdit::new(label);
        s.chord = chord.clone();
    }
}
fn edit_folder(s: &mut Launcher, index: usize) {
    edit_slot(s, index);
    if let Action::Application { folder, .. } = &s.entries[index].action {
        s.folder_input = Some(rune::TextEdit::new(folder.as_deref().unwrap_or("")));
    }
}

fn save_folder(s: &mut Launcher) {
    let (Some(index), Some(input)) = (s.slot, &s.folder_input) else {
        return;
    };
    let value = &input.text;
    if !value.is_empty()
        && let Err(e) = super::folder::directory(value)
    {
        s.message = e.to_string();
        return;
    }
    let mut entry = s.entries[index].clone();
    if let Action::Application { folder, .. } = &mut entry.action {
        *folder = (!value.is_empty()).then(|| value.clone());
        assign(s, entry);
    }
}
fn field(
    value: &rune::TextEdit,
    id: &'static str,
    hint: &'static str,
    edit: fn(&mut Launcher) -> &mut rune::TextEdit,
) -> El {
    rune::text_input(value, TextStyle::new(13., 500.))
        .single_line()
        .key(id)
        .label(hint)
        .h(32.)
        .w_full()
        .color(color("#FFFFFF"))
        .placeholder(hint, color("#B8A7C6"))
        .on_edit(edit)
}
fn app_key(entry: &Entry) -> Option<String> {
    match &entry.action {
        Action::Application { desktop, .. } => Some(app_id(desktop)),
        _ => None,
    }
}
fn profile_label(s: &Launcher, id: &str) -> String {
    s.apps
        .iter()
        .find(|e| app_key(e).as_deref() == Some(id))
        .map(|e| e.label.clone())
        .unwrap_or_else(|| id.to_owned())
}
pub(super) fn view(s: &Launcher) -> El {
    let mut pane = col()
        .size(320., 320.)
        .padding(14.)
        .gap(5.)
        .radius(12.)
        .fill(color("#191420"))
        .border(1., color("#614C70"));
    let mut items = col().w_full();
    let title = if s.folder_input.is_some() {
        "Starting folder"
    } else if s.choose_profile {
        "Choose a profile"
    } else if s.shortcut_form {
        "Keyboard shortcut"
    } else if s.slot.is_some() {
        "Choose an action"
    } else {
        "Edit Actions Ring"
    };
    let back = s.slot.is_some() || s.choose_profile;
    pane = pane.child(
        row()
            .w_full()
            .center_y()
            .justify_between()
            .child(
                text(title)
                    .color(color("#E8CCFF"))
                    .font(TextStyle::new(16., 650.)),
            )
            .child(action(if back { "Back" } else { "Done" }, |s| {
                if s.folder_input.take().is_some() {
                    s.slot = None;
                } else if s.shortcut_form {
                    s.shortcut_form = false
                } else if s.slot.is_some() {
                    s.slot = None
                } else if s.choose_profile {
                    s.choose_profile = false
                } else {
                    use_active(s);
                    s.editing = false;
                }
                s.search = Default::default();
                s.message.clear()
            })),
    );
    if let Some(input) = &s.folder_input {
        pane = pane
            .child(
                button("Browse…")
                    .key("browse-folder")
                    .on_press_tx(super::folder::browse),
            )
            .child(field(input, "starting-folder", "Folder path", |s| {
                s.folder_input.as_mut().expect("folder editor open")
            }))
            .child(
                text("Leave blank for the application’s default folder.")
                    .wrap()
                    .color(color("#B8A7C6")),
            )
            .child(action("Save folder", save_folder));
    } else if s.shortcut_form {
        pane = pane
            .child(field(
                &s.caption,
                "shortcut-label",
                "Label, e.g. Find",
                |s| &mut s.caption,
            ))
            .child(super::recorder::view(s))
            .child(action("Save shortcut", |s| {
                let chord = s.chord.clone();
                if let Err(e) = super::shortcut::keys(&chord) {
                    s.message = e.to_string();
                    return;
                }
                let name = s.caption.text.trim();
                assign(
                    s,
                    Entry {
                        label: if name.is_empty() {
                            chord.clone()
                        } else {
                            name.into()
                        },
                        action: Action::Shortcut { chord },
                    },
                );
            }));
    } else if s.choose_profile || s.slot.is_some() {
        if s.choose_profile {
            for (label, mode) in [
                ("Default ring", ProfileMode::DefaultOnly),
                ("Follow active app", ProfileMode::FollowApp),
            ] {
                let mut option = action(label, move |s| select_mode(s, mode));
                if s.profiles.mode == mode {
                    option = option.gap(8.).child(text("✓").color(color("#E8CCFF")));
                }
                items = items.child(option);
            }
            items = items.child(
                text("Edit app profiles")
                    .color(color("#B8A7C6"))
                    .font(TextStyle::new(12., 500.)),
            );
            if let Some(w) = &s.target {
                let id = w.app.clone();
                items = items.child(action(
                    &format!("Current app · {}", profile_label(s, &id)),
                    move |s| profile(s, Some(id.clone())),
                ));
            }
        } else {
            items = items
                .child(
                    button("Keyboard shortcut…").on_press_tx(|s: &mut Launcher, tx| {
                        s.shortcut_form = true;
                        super::recorder::arm(s, tx);
                    }),
                )
                .child(action("Capture a region", |s| {
                    assign(s, Entry::screenshot())
                }));
        }
        pane = pane.child(field(
            &s.search,
            "ring-search",
            "Search applications",
            |s| &mut s.search,
        ));
        let query = s.search.text.to_lowercase();
        let mut seen = std::collections::BTreeSet::new();
        if s.choose_profile {
            for id in s.profiles.apps.keys() {
                let name = profile_label(s, id);
                if name.to_lowercase().contains(&query) || id.contains(&query) {
                    seen.insert(id.clone());
                    let id = id.clone();
                    items = items.child(action(&format!("{name} · custom"), move |s| {
                        profile(s, Some(id.clone()))
                    }));
                }
            }
        }
        for e in s
            .apps
            .iter()
            .filter(|e| e.label.to_lowercase().contains(&query))
        {
            if s.choose_profile {
                let Some(id) = app_key(e) else { continue };
                if seen.contains(&id) {
                    continue;
                }
                items = items.child(action(&e.label, move |s| profile(s, Some(id.clone()))));
            } else {
                let entry = e.clone();
                items = items.child(action(&e.label, move |s| assign(s, entry.clone())));
            }
        }
    } else {
        let label = s
            .profile
            .as_ref()
            .map(|id| profile_label(s, id))
            .unwrap_or_else(|| "Default ring".into());
        pane = pane.child(action(&format!("Profile · {label}  ▾"), |s| {
            s.choose_profile = true;
            s.search = Default::default()
        }));
        for (i, e) in s.entries.iter().enumerate() {
            let label = match &e.action {
                Action::Shortcut { chord } if e.label != *chord => format!("{} · {chord}", e.label),
                _ => e.label.clone(),
            };
            let mut line = row()
                .w_full()
                .center_y()
                .justify_between()
                .child(action(&label, move |s| edit_slot(s, i)));
            if let Action::Application { desktop, .. } = &e.action
                && super::folder::supported(desktop).is_some()
            {
                line = line.child(action("Folder…", move |s| edit_folder(s, i)));
            }
            if s.entries.len() > 1 {
                line = line.child(action("Remove", move |s| {
                    let mut entries = s.entries.clone();
                    entries.remove(i);
                    save(s, Some(entries))
                }));
            }
            items = items.child(line);
        }
        if s.entries.len() < 8 {
            items = items.child(action("+ Add action", |s| edit_slot(s, s.entries.len())))
        }
        if s.profile
            .as_ref()
            .is_some_and(|id| s.profiles.apps.contains_key(id))
        {
            items = items.child(action("Remove app override", |s| save(s, None)));
        }
    }
    pane = pane.child(
        col()
            .min_h(0.)
            .grow(1.)
            .scroll(ScrollSpec::default())
            .child(items),
    );
    if !s.message.is_empty() {
        pane = pane.child(text(&s.message).wrap().color(color("#FFCBDB")))
    }
    pane
}
