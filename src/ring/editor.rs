use super::{Entry, Launcher, color, config::path};
use periphon::linux::preferences::home;
use rune::{El, ScrollSpec, TextStyle, col, row, text};
use std::{collections::BTreeMap, fs};
pub(super) fn installed() -> Vec<Entry> {
    let mut roots = vec![home("XDG_DATA_HOME", ".local/share")];
    roots.extend(std::env::split_paths(
        &std::env::var_os("XDG_DATA_DIRS").unwrap_or("/usr/local/share:/usr/share".into()),
    ));
    let mut apps = BTreeMap::new();
    for root in roots {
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
        .filter_map(|(desktop, label)| {
            Some(Entry {
                desktop,
                label: label?.chars().take(24).collect(),
            })
        })
        .collect();
    entries.sort_by_key(|e| e.label.to_lowercase());
    entries
}
fn action(label: &str, f: impl Fn(&mut Launcher) + 'static) -> El {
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
        .on_press(f)
}
fn save(s: &mut Launcher, entries: Vec<Entry>) {
    let result = serde_json::to_vec_pretty(&entries)
        .map_err(std::io::Error::other)
        .and_then(|b| periphon::linux::preferences::atomic(&path(), &b));
    match result {
        Ok(()) => {
            s.entries = entries;
            s.slot = None;
            s.message.clear();
        }
        Err(e) => s.message = e.to_string(),
    }
}
pub(super) fn view(s: &Launcher) -> El {
    let mut pane = col()
        .size(320., 320.)
        .padding(14.)
        .gap(6.)
        .radius(12.)
        .fill(color("#191420"))
        .border(1., color("#614C70"));
    let mut items = col().w_full();
    let title = if s.slot.is_some() {
        "Choose an application"
    } else {
        "Edit actions"
    };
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
            .child(action(
                if s.slot.is_some() { "Back" } else { "Done" },
                |s| {
                    if s.slot.is_some() {
                        s.slot = None
                    } else {
                        s.editing = false
                    }
                    s.message.clear()
                },
            )),
    );
    if let Some(i) = s.slot {
        pane = pane.child(
            rune::text_input(&s.search, TextStyle::new(13., 500.))
                .single_line()
                .key("find-app")
                .label("Search installed applications")
                .h(30.)
                .w_full()
                .color(color("#FFFFFF"))
                .placeholder("Search installed apps", color("#B8A7C6"))
                .on_edit(|s: &mut Launcher| &mut s.search),
        );
        let query = s.search.text.to_lowercase();
        for e in s
            .apps
            .iter()
            .filter(|e| e.label.to_lowercase().contains(&query))
        {
            let entry = e.clone();
            items = items.child(action(&e.label, move |s| {
                let mut entries = s.entries.clone();
                if i == entries.len() {
                    entries.push(entry.clone())
                } else if let Some(slot) = entries.get_mut(i) {
                    *slot = entry.clone()
                }
                save(s, entries);
            }));
        }
    } else {
        for (i, e) in s.entries.iter().enumerate() {
            let mut line =
                row()
                    .w_full()
                    .center_y()
                    .justify_between()
                    .child(action(&e.label, move |s| {
                        s.search = Default::default();
                        s.slot = Some(i)
                    }));
            if s.entries.len() > 1 {
                line = line.child(action("Remove", move |s| {
                    let mut entries = s.entries.clone();
                    entries.remove(i);
                    save(s, entries)
                }));
            }
            items = items.child(line);
        }
        if s.entries.len() < 8 {
            items = items.child(action("+ Add action", |s| {
                s.search = Default::default();
                s.slot = Some(s.entries.len())
            }));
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
