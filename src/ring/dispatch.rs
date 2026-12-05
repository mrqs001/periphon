use super::{
    config::{Action, desktop_file},
    focus::Window,
    shortcut,
};
use std::{io, process::Command};

pub(super) fn run(
    action: Action,
    target: Option<Window>,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let mut command = match action {
        Action::Application { desktop } => {
            let file = desktop_file(&desktop)
                .ok_or_else(|| io::Error::other("Application is no longer installed"))?;
            let mut c = periphon::linux::command("gio")?;
            c.arg("launch").arg(file);
            c
        }
        Action::Shortcut { chord } => {
            let window = target.ok_or_else(|| {
                io::Error::other(
                    "Open the ring over an application on KDE Plasma to send a shortcut",
                )
            })?;
            return shortcut::run(&chord, &window);
        }
        Action::RegionScreenshot => {
            for (name, arg) in [
                ("flameshot", "gui"),
                ("spectacle", "--region"),
                ("gnome-screenshot", "--area"),
                ("xfce4-screenshooter", "--region"),
            ] {
                match Command::new(name).arg(arg).status() {
                    Ok(status) if status.success() => return Ok(()),
                    Ok(_) => {
                        return Err(io::Error::other(format!(
                            "{name} did not complete the capture"
                        ))
                        .into());
                    }
                    Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
                    Err(e) => return Err(e.into()),
                }
            }
            return Err(
                io::Error::other("Install Flameshot or a supported region capture tool").into(),
            );
        }
    };
    if !command.status()?.success() {
        return Err(io::Error::other("Application could not be opened").into());
    }
    Ok(())
}
pub(super) fn execute(action: Action, target: Option<Window>) {
    if let Err(reason) = run(action, target) {
        let message = reason.to_string();
        eprintln!("Periphon Actions Ring: {message}");
        if let Ok(conn) = zbus::blocking::Connection::session() {
            let _ = conn.call_method(
                Some("org.freedesktop.Notifications"),
                "/org/freedesktop/Notifications",
                Some("org.freedesktop.Notifications"),
                "Notify",
                &(
                    "Periphon",
                    0u32,
                    "",
                    "Actions Ring",
                    &message,
                    Vec::<String>::new(),
                    std::collections::HashMap::<String, zbus::zvariant::Value>::new(),
                    5000i32,
                ),
            );
        }
    }
}
