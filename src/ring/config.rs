use periphon::linux::preferences::{atomic, home};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, io, path::PathBuf};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub(super) struct Entry {
    pub label: String,
    #[serde(flatten)]
    pub action: Action,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub(super) enum Action {
    Application {
        desktop: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        folder: Option<String>,
    },
    Shortcut {
        chord: String,
    },
    RegionScreenshot,
}
impl Entry {
    pub fn app(label: String, desktop: String) -> Self {
        Self {
            label,
            action: Action::Application {
                desktop,
                folder: None,
            },
        }
    }
    pub fn screenshot() -> Self {
        Self {
            label: "Screenshot".into(),
            action: Action::RegionScreenshot,
        }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum ProfileMode {
    #[default]
    FollowApp,
    DefaultOnly,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub(super) struct Profiles {
    #[serde(default)]
    pub mode: ProfileMode,
    pub default: Vec<Entry>,
    #[serde(default)]
    pub apps: BTreeMap<String, Vec<Entry>>,
}
impl Profiles {
    pub fn active(&self, app: Option<&str>) -> Option<String> {
        match self.mode {
            ProfileMode::DefaultOnly => None,
            ProfileMode::FollowApp => app
                .filter(|id| self.apps.contains_key(*id))
                .map(str::to_owned),
        }
    }

    pub fn set_mode(mode: ProfileMode) -> io::Result<Self> {
        let _lock = periphon::linux::preferences::lock("actions.lock")?;
        let mut next = load()?;
        if next.mode != mode {
            next.mode = mode;
            next.persist()?;
        }
        Ok(next)
    }
    fn persist(&self) -> io::Result<()> {
        self.validate()?;
        atomic(&path(), &serde_json::to_vec_pretty(self)?)
    }
    pub fn entries(&self, app: Option<&str>) -> &[Entry] {
        app.and_then(|id| self.apps.get(id))
            .unwrap_or(&self.default)
    }
    pub fn update(&self, app: Option<&str>, entries: Option<Vec<Entry>>) -> io::Result<Self> {
        let _lock = periphon::linux::preferences::lock("actions.lock")?;
        let mut next = load()?;
        if self.entries(app) != next.entries(app) {
            return Err(io::Error::other(
                "This ring changed in another editor. Reopen it to edit the latest version.",
            ));
        }
        match (app, entries) {
            (Some(id), Some(entries)) => {
                next.apps.insert(id.to_owned(), entries);
            }
            (None, Some(entries)) => next.default = entries,
            (Some(id), None) => {
                next.apps.remove(id);
            }
            (None, None) => return Err(io::Error::other("The default ring is required")),
        }
        next.persist()?;
        Ok(next)
    }
    fn validate(&self) -> io::Result<()> {
        for ring in std::iter::once(&self.default).chain(self.apps.values()) {
            if !(1..=8).contains(&ring.len())
                || ring
                    .iter()
                    .any(|e| e.label.trim().is_empty() || e.label.chars().count() > 24)
            {
                return Err(io::Error::other(
                    "Use 1–8 actions with labels up to 24 characters",
                ));
            }
            for e in ring {
                if let Action::Shortcut { chord } = &e.action {
                    super::shortcut::keys(chord)?;
                }
            }
        }
        Ok(())
    }
}
fn path() -> PathBuf {
    home("XDG_CONFIG_HOME", ".config").join("periphon/actions.json")
}
pub(super) fn app_id(s: &str) -> String {
    s.rsplit('/')
        .next()
        .unwrap_or(s)
        .trim_end_matches(".desktop")
        .to_lowercase()
}
pub(super) fn roots() -> Vec<PathBuf> {
    let mut roots = vec![home("XDG_DATA_HOME", ".local/share")];
    roots.extend(
        std::env::split_paths(
            &std::env::var_os("XDG_DATA_DIRS").unwrap_or("/usr/local/share:/usr/share".into()),
        )
        .filter(|p| p.is_absolute()),
    );
    roots
}
pub(super) fn desktop_file(id: &str) -> Option<PathBuf> {
    if id.starts_with('.')
        || !id.ends_with(".desktop")
        || !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b".-_".contains(&b))
    {
        return None;
    }
    roots()
        .into_iter()
        .map(|p| p.join("applications").join(id))
        .find(|p| p.is_file())
}
impl Default for Profiles {
    fn default() -> Self {
        let app = |label: &str, ids: &[&str]| {
            Entry::app(
                label.into(),
                ids.iter()
                    .find(|i| desktop_file(i).is_some())
                    .unwrap_or(&ids[0])
                    .to_string(),
            )
        };
        Self {
            mode: ProfileMode::default(),
            default: vec![
                app(
                    "Files",
                    &[
                        "org.kde.dolphin.desktop",
                        "org.gnome.Nautilus.desktop",
                        "thunar.desktop",
                    ],
                ),
                app(
                    "Terminal",
                    &[
                        "org.kde.konsole.desktop",
                        "org.gnome.Ptyxis.desktop",
                        "Alacritty.desktop",
                        "org.gnome.Terminal.desktop",
                    ],
                ),
                Entry::screenshot(),
                app(
                    "Settings",
                    &[
                        "systemsettings.desktop",
                        "org.gnome.Settings.desktop",
                        "xfce-settings-manager.desktop",
                    ],
                ),
            ],
            apps: BTreeMap::new(),
        }
    }
}
#[derive(Deserialize)]
struct Legacy {
    label: String,
    desktop: String,
}
fn decode(bytes: &[u8]) -> io::Result<Profiles> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Stored {
        Profiles(Profiles),
        Legacy(Vec<Legacy>),
    }
    let profiles = match serde_json::from_slice(bytes)? {
        Stored::Profiles(p) => p,
        Stored::Legacy(entries) => Profiles {
            mode: ProfileMode::default(),
            default: entries
                .into_iter()
                .map(|e| {
                    if e.label == "Screenshot"
                        && [
                            "org.kde.spectacle.desktop",
                            "org.gnome.Screenshot.desktop",
                            "org.xfce.screenshooter.desktop",
                            "org.flameshot.Flameshot.desktop",
                        ]
                        .contains(&e.desktop.as_str())
                    {
                        Entry::screenshot()
                    } else {
                        Entry::app(e.label, e.desktop)
                    }
                })
                .collect(),
            apps: BTreeMap::new(),
        },
    };
    profiles.validate()?;
    Ok(profiles)
}
pub(super) fn load() -> io::Result<Profiles> {
    match fs::read(path()) {
        Ok(b) => decode(&b),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Profiles::default()),
        Err(e) => Err(e),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn migrates_stock_screenshot_and_preserves_custom_apps() {
        let p=decode(br#"[{"label":"Screenshot","desktop":"org.kde.spectacle.desktop"},{"label":"My capture","desktop":"org.kde.spectacle.desktop"}]"#).unwrap();
        assert_eq!(p.default[0], Entry::screenshot());
        assert!(matches!(p.default[1].action, Action::Application { .. }));
    }
    #[test]
    fn default_selection_survives_reload_with_a_matching_app() {
        let bytes = br#"{"default":[{"label":"Capture","type":"region_screenshot"}],"apps":{"browser":[{"label":"Find","type":"shortcut","chord":"Ctrl+F"}]}}"#;
        let mut p = decode(bytes).unwrap();
        assert_eq!(p.active(Some("browser")).as_deref(), Some("browser"));
        p.mode = ProfileMode::DefaultOnly;
        let mut reopened = decode(&serde_json::to_vec(&p).unwrap()).unwrap();
        for app in [Some("browser"), None, Some("editor"), Some("browser")] {
            assert_eq!(reopened.entries(reopened.active(app).as_deref()), p.default);
        }
        reopened.mode = ProfileMode::FollowApp;
        assert_eq!(
            reopened.entries(reopened.active(Some("browser")).as_deref())[0].label,
            "Find"
        );
        assert_eq!(reopened.active(Some("editor")), None);
    }
    #[test]
    fn app_override_and_fallback_survive_round_trip() {
        let mut p = Profiles::default();
        let ring = vec![Entry {
            label: "Find".into(),
            action: Action::Shortcut {
                chord: "Ctrl+F".into(),
            },
        }];
        p.apps.insert(app_id("org.kde.Kate.desktop"), ring.clone());
        let p = decode(&serde_json::to_vec(&p).unwrap()).unwrap();
        assert_eq!(p.entries(Some("org.kde.kate")), ring);
        assert_eq!(p.entries(Some("unknown")), p.default);
    }
}
