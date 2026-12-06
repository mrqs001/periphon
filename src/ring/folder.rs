//! Starting directories for file managers and terminals offered by the ring.
use super::{Launcher, RING, config::desktop_file};
use std::{
    io,
    path::{Path, PathBuf},
    process::Command,
};

#[derive(Clone, Copy)]
pub(super) enum FolderLaunch {
    Files,
    Terminal(&'static str, &'static str),
}

pub(super) fn supported(desktop: &str) -> Option<FolderLaunch> {
    match desktop {
        "org.kde.dolphin.desktop"
        | "org.gnome.Nautilus.desktop"
        | "thunar.desktop"
        | "nemo.desktop" => Some(FolderLaunch::Files),
        "org.kde.konsole.desktop" => Some(FolderLaunch::Terminal("konsole", "--workdir")),
        "Alacritty.desktop" => Some(FolderLaunch::Terminal("alacritty", "--working-directory")),
        "org.gnome.Terminal.desktop" => Some(FolderLaunch::Terminal(
            "gnome-terminal",
            "--working-directory",
        )),
        "org.gnome.Ptyxis.desktop" => Some(FolderLaunch::Terminal("ptyxis", "--working-directory")),
        _ => None,
    }
}

pub(super) fn directory(value: &str) -> io::Result<PathBuf> {
    let path = Path::new(value);
    let path = if let Ok(rest) = path.strip_prefix("~") {
        std::env::var_os("HOME")
            .map(PathBuf::from)
            .ok_or_else(|| io::Error::other("Home folder unavailable"))?
            .join(rest)
    } else {
        path.to_owned()
    };
    if !path.is_absolute() {
        return Err(io::Error::other(
            "Enter an absolute folder path or a path starting with ~/",
        ));
    }
    if !path.is_dir() {
        return Err(io::Error::other(
            "The selected folder is missing or inaccessible",
        ));
    }
    Ok(path)
}

fn finish_picker(s: &mut Launcher, result: rune::FileDialogResult) {
    s.picking_folder = false;
    let Some(input) = s.folder_input.as_mut() else {
        return;
    };
    match result {
        Ok(Some(path)) => match path.to_str() {
            Some(path) => *input = rune::TextEdit::new(path),
            None => s.message = "This folder name cannot be displayed as text.".into(),
        },
        Ok(None) => {}
        Err(e) => s.message = format!("Could not open the folder picker. {e}"),
    }
}

pub(super) fn browse(s: &mut Launcher, tx: &mut rune::Tx) {
    let Some(input) = s.folder_input.as_ref() else {
        return;
    };
    if s.picking_folder {
        return;
    }
    let options = rune::FileDialogOptions {
        title: "Choose a starting folder".into(),
        directory: directory(&input.text).ok().or_else(|| {
            std::env::var_os("HOME")
                .map(PathBuf::from)
                .filter(|p| p.is_dir())
        }),
        ..Default::default()
    };
    s.message.clear();
    s.picking_folder = true;
    let overlay = RING.with_borrow(Clone::clone);
    if let Some(overlay) = overlay {
        // The ring takes pointer input over the full display. Unmap it before
        // opening the desktop chooser, then return to this same editor.
        let handle = overlay.clone();
        overlay.after_hidden(move |_, _| {
            std::thread::spawn(move || {
                let result = futures_lite::future::block_on(
                    rune::FileDialogs::native().open_folder(options),
                );
                let editor = handle.clone();
                handle.update(move |s, _| {
                    finish_picker(s, result);
                    editor.show();
                    editor.request_keys();
                });
            });
        });
        overlay.hide();
    } else {
        tx.open_folder(options, |s, result, _| finish_picker(s, result));
    }
}

pub(super) fn launch(desktop: &str, folder: Option<&str>) -> io::Result<Command> {
    let file = desktop_file(desktop)
        .ok_or_else(|| io::Error::other("Application is no longer installed"))?;
    let directory = folder.map(directory).transpose()?;
    if let Some(dir) = &directory {
        match supported(desktop).ok_or_else(|| {
            io::Error::other("This application does not support a starting folder")
        })? {
            FolderLaunch::Terminal(program, flag) => {
                let mut command = Command::new(program);
                command.arg(flag).arg(dir);
                return Ok(command);
            }
            FolderLaunch::Files => {}
        }
    }
    let mut command = periphon::linux::command("gio")?;
    command.arg("launch").arg(file).args(directory);
    Ok(command)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn picker_only_updates_the_folder_draft_on_selection() {
        let mut s = Launcher {
            picking_folder: true,
            folder_input: Some(rune::TextEdit::new("/original draft")),
            ..Default::default()
        };
        finish_picker(&mut s, Ok(None));
        assert!(!s.picking_folder);
        assert_eq!(s.folder_input.as_ref().unwrap().text, "/original draft");
        finish_picker(
            &mut s,
            Err(rune::FileDialogError("portal unavailable".into())),
        );
        assert!(s.message.contains("portal unavailable"));
        assert_eq!(s.folder_input.as_ref().unwrap().text, "/original draft");
        finish_picker(&mut s, Ok(Some("/chosen & selected".into())));
        assert_eq!(s.folder_input.unwrap().text, "/chosen & selected");
    }

    #[test]
    fn validates_directory_without_evaluating_shell_syntax() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("folder with spaces & $variables");
        std::fs::create_dir(&dir).unwrap();
        assert_eq!(directory(dir.to_str().unwrap()).unwrap(), dir);
        assert!(directory("relative").is_err());
        assert!(directory(temp.path().join("missing").to_str().unwrap()).is_err());
    }
}
