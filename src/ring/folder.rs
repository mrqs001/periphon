//! Starting directories for file managers and terminals offered by the ring.
use super::config::desktop_file;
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
    fn validates_directory_without_evaluating_shell_syntax() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("folder with spaces & $variables");
        std::fs::create_dir(&dir).unwrap();
        assert_eq!(directory(dir.to_str().unwrap()).unwrap(), dir);
        assert!(directory("relative").is_err());
        assert!(directory(temp.path().join("missing").to_str().unwrap()).is_err());
    }
}
