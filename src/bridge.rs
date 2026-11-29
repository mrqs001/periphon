//! Starts the local worker, transports requests, and wakes the UI when reports arrive.

use std::io::{self, BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver};

use crate::protocol::{Action, Message};
use rune::Waker;

pub fn worker_path() -> io::Result<PathBuf> {
    let exe = std::env::current_exe()?;
    let adjacent = exe.with_file_name("backend").join("worker.py");
    if adjacent.is_file() {
        return Ok(adjacent);
    }
    // A normal Cargo build lives in target/{debug,release}, optionally
    // under a target triple. Derive the checkout from the running binary.
    if let Some(profile) = exe.parent()
        && matches!(
            profile.file_name().and_then(|n| n.to_str()),
            Some("debug" | "release")
        )
        && let Some(target) = profile
            .ancestors()
            .skip(1)
            .take(2)
            .find(|dir| dir.file_name().is_some_and(|name| name == "target"))
        && let Some(project) = target.parent()
    {
        let source = project.join("backend/worker.py");
        if project.join("Cargo.toml").is_file() && source.is_file() {
            return Ok(source);
        }
    }
    Err(io::Error::new(
        io::ErrorKind::NotFound,
        "Run the Periphon installer or keep the backend directory next to the executable.",
    ))
}

pub struct Bridge {
    child: Child,
    input: Option<ChildStdin>,
    pub messages: Receiver<Result<Message, String>>,
}

impl Bridge {
    pub fn start(wake: Waker) -> io::Result<Self> {
        let mut child = Command::new("/usr/bin/python3")
            .args(["-B", "-u"])
            .arg(worker_path()?)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let input = child.stdin.take().expect("piped stdin");
        let output = child.stdout.take().expect("piped stdout");
        let (send, messages) = mpsc::channel();
        std::thread::spawn(move || {
            let mut reason = String::from("The device service stopped. Select Retry to reconnect.");
            for line in BufReader::new(output).lines() {
                let result = line.map_err(|e| e.to_string()).and_then(|line| {
                    serde_json::from_str::<Message>(&line).map_err(|e| e.to_string())
                });
                match result {
                    Ok(message) => {
                        if send.send(Ok(message)).is_err() {
                            return;
                        }
                    }
                    Err(error) => {
                        reason = format!("Could not read the device service response. {error}");
                        break;
                    }
                }
                wake();
            }
            let _ = send.send(Err(reason));
            wake();
        });
        Ok(Self {
            child,
            input: Some(input),
            messages,
        })
    }

    pub fn send(&mut self, action: Action, id: u64) -> io::Result<()> {
        let input = self.input.as_mut().expect("worker stdin before shutdown");
        writeln!(input, "{}", action.request(id))?;
        input.flush()
    }
}

impl Drop for Bridge {
    fn drop(&mut self) {
        self.input.take();
        for _ in 0..15 {
            if matches!(self.child.try_wait(), Ok(Some(_))) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
