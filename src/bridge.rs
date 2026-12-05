//! Starts the local worker, transports requests, and wakes the UI when reports arrive.

use std::io::{self, BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver};

use crate::protocol::{Action, Message};
use rune::Waker;

pub fn worker_path() -> io::Result<PathBuf> {
    let exe = std::env::current_exe()?;
    let adjacent = exe.with_file_name("runtime").join("periphon-worker");
    if adjacent.is_file() {
        return Ok(adjacent);
    }
    let sibling = exe.with_file_name("periphon-worker");
    if sibling.is_file() {
        return Ok(sibling);
    }
    Err(io::Error::new(
        io::ErrorKind::NotFound,
        "Build both Rust binaries or install the Periphon bundle.",
    ))
}

pub struct Bridge {
    child: Option<Child>,
    input: Option<ChildStdin>,
    pub messages: Receiver<Result<Message, String>>,
}

impl Bridge {
    pub fn start(wake: Waker) -> io::Result<Self> {
        let mut child = Command::new(worker_path()?)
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
            child: Some(child),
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
        // EOF asks the worker to release the ring diversion before exiting. Keep
        // the UI responsive while a Bluetooth read already in flight finishes.
        if let Some(mut child) = self.child.take() {
            std::thread::spawn(move || {
                let _ = child.wait();
            });
        }
    }
}
