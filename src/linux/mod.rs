pub mod headset;
pub mod playback;
pub mod preferences;
use std::{io, process::Command};
pub fn command(name: &str) -> io::Result<Command> {
    let exe = std::env::current_exe()?;
    let parent = exe
        .parent()
        .ok_or_else(|| io::Error::other("Missing executable directory"))?;
    for dir in [parent.join("_internal"), parent.join("runtime/_internal")] {
        let path = dir.join("bin").join(name);
        if path.is_file() {
            // gio launches user applications. Scope bundled library resolution to the
            // client process so its child receives the desktop's normal environment.
            #[cfg(all(target_os = "linux", target_arch = "x86_64", target_env = "gnu"))]
            if name == "gio" {
                let mut c = Command::new("/lib64/ld-linux-x86-64.so.2");
                c.arg("--library-path").arg(dir).arg(path);
                return Ok(c);
            }
            let mut c = Command::new(path);
            c.env("LD_LIBRARY_PATH", dir);
            return Ok(c);
        }
    }
    Ok(Command::new(name))
}
pub fn client(name: &str, args: &[&str]) -> io::Result<Vec<u8>> {
    let mut cmd = command(name)?;
    let result = cmd.env("LC_ALL", "C").args(args).output()?;
    if result.status.success() {
        Ok(result.stdout)
    } else {
        Err(io::Error::other(format!(
            "{name} could not complete the request"
        )))
    }
}
