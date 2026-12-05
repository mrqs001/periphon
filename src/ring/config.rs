use super::Entry;
use periphon::linux::preferences::home;
use std::{fs, io, path::PathBuf};
pub(super) fn path() -> PathBuf {
    home("XDG_CONFIG_HOME", ".config").join("periphon/actions.json")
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
    let mut roots = vec![home("XDG_DATA_HOME", ".local/share")];
    roots.extend(
        std::env::split_paths(
            &std::env::var_os("XDG_DATA_DIRS").unwrap_or("/usr/local/share:/usr/share".into()),
        )
        .filter(|p| p.is_absolute()),
    );
    roots
        .into_iter()
        .map(|p| p.join("applications").join(id))
        .find(|p| p.is_file())
}
fn defaults() -> Vec<Entry> {
    [
        (
            "Files",
            &[
                "org.kde.dolphin.desktop",
                "org.gnome.Nautilus.desktop",
                "thunar.desktop",
            ][..],
        ),
        (
            "Terminal",
            &[
                "org.kde.konsole.desktop",
                "org.gnome.Ptyxis.desktop",
                "Alacritty.desktop",
                "org.gnome.Terminal.desktop",
            ][..],
        ),
        (
            "Screenshot",
            &[
                "org.kde.spectacle.desktop",
                "org.gnome.Screenshot.desktop",
                "org.xfce.screenshooter.desktop",
            ][..],
        ),
        (
            "Settings",
            &[
                "systemsettings.desktop",
                "org.gnome.Settings.desktop",
                "xfce-settings-manager.desktop",
            ][..],
        ),
    ]
    .iter()
    .map(|(label, ids)| Entry {
        label: (*label).into(),
        desktop: ids
            .iter()
            .find(|i| desktop_file(i).is_some())
            .unwrap_or(&ids[0])
            .to_string(),
    })
    .collect()
}
pub(super) fn load() -> io::Result<Vec<Entry>> {
    let p = path();
    if !p.exists() {
        fs::create_dir_all(p.parent().unwrap())?;
        let mut f = tempfile::NamedTempFile::new_in(p.parent().unwrap())?;
        serde_json::to_writer_pretty(&mut f, &defaults())?;
        if let Err(e) = f.persist_noclobber(&p)
            && e.error.kind() != io::ErrorKind::AlreadyExists
        {
            return Err(e.error);
        }
    }
    let entries: Vec<Entry> = serde_json::from_slice(&fs::read(p)?)?;
    if !(1..=8).contains(&entries.len())
        || entries
            .iter()
            .any(|e| e.label.trim().is_empty() || e.label.chars().count() > 24)
    {
        return Err(io::Error::other(
            "Use 1–8 actions with labels up to 24 characters",
        ));
    }
    Ok(entries)
}
