//! Read only the application ID and window ID when the ring needs them.
//! KWin exposes activeWindow through its scripting API on both Wayland and X11.
use std::{
    io::{self, Write},
    sync::mpsc,
    time::Duration,
};
use zbus::{
    blocking::{Proxy, connection::Builder, fdo::DBusProxy},
    message::Header,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Window {
    pub app: String,
    id: String,
}
struct Reply {
    owner: String,
    sender: mpsc::SyncSender<Option<Window>>,
}
#[zbus::interface(name = "io.github.periphon.Focus")]
impl Reply {
    fn snapshot(&self, app: &str, id: &str, #[zbus(header)] header: Header<'_>) {
        if header.sender().is_some_and(|s| s.as_str() == self.owner) {
            let window = (!app.is_empty() && !id.is_empty()).then(|| Window {
                app: super::config::app_id(app),
                id: id.into(),
            });
            let _ = self.sender.try_send(window);
        }
    }
}
pub(super) fn current() -> Option<Window> {
    query().ok().flatten()
}
fn query() -> Result<Option<Window>, Box<dyn std::error::Error>> {
    let conn = Builder::session()?
        .method_timeout(Duration::from_millis(450))
        .build()?;
    let owner = DBusProxy::new(&conn)?.get_name_owner("org.kde.KWin".try_into()?)?;
    let (sender, recv) = mpsc::sync_channel(1);
    conn.object_server().at(
        "/Ring",
        Reply {
            owner: owner.to_string(),
            sender,
        },
    )?;
    let bus = conn
        .unique_name()
        .ok_or_else(|| io::Error::other("No session bus name"))?;
    let runtime = std::env::var_os("XDG_RUNTIME_DIR")
        .ok_or_else(|| io::Error::other("No runtime directory"))?;
    let mut file = tempfile::Builder::new()
        .prefix("periphon-focus-")
        .suffix(".js")
        .tempfile_in(runtime)?;
    writeln!(
        file,
        "const w=workspace.activeWindow; callDBus('{bus}', '/Ring', 'io.github.periphon.Focus', 'Snapshot', w ? String(w.desktopFileName || w.resourceClass || '') : '', w ? String(w.internalId) : '');"
    )?;
    let scripts = Proxy::new(
        &conn,
        "org.kde.KWin",
        "/Scripting",
        "org.kde.kwin.Scripting",
    )?;
    let plugin = format!("periphon-focus-{bus}");
    let id: i32 = scripts.call("loadScript", &(file.path().to_str().unwrap_or(""), &plugin))?;
    if id < 0 {
        return Err(io::Error::other("Cannot load focus query").into());
    }
    let path = format!("/Scripting/Script{id}");
    let result = (|| {
        let script = Proxy::new(&conn, "org.kde.KWin", path.as_str(), "org.kde.kwin.Script")?;
        script.call::<_, _, ()>("run", &())?;
        Ok(recv.recv_timeout(Duration::from_millis(450))?)
    })();
    let _ = scripts.call::<_, _, bool>("unloadScript", &plugin);
    result
}

#[cfg(test)]
mod tests {
    #[test]
    #[ignore = "requires a focused application on a running KWin test desktop"]
    fn reads_kwin_application_and_window() {
        let w = super::query()
            .unwrap()
            .expect("expected a focused test window");
        assert!(!w.app.is_empty() && !w.id.is_empty());
        assert_eq!(super::query().unwrap(), Some(w));
    }
}
