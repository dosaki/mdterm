//! One pty per tab: the Tauri-free core (`spawn`) and the frames it streams.

use std::io::{self, Read, Write};
use std::sync::Mutex;

use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use portable_pty::{native_pty_system, Child, CommandBuilder, MasterPty, PtySize};
use serde::Serialize;

/// What a tab streams to the window.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum TabFrame {
    /// The pty's output, bytes as base64.
    Output { data: String },
    /// The shell ended.
    Exit,
    /// The program in front changed (Task 9 sends it).
    #[allow(dead_code)]
    Agent { agent: Option<String>, cwd: Option<String> },
}

/// A running tab. It keeps the pty's master, so later code can ask it for
/// the foreground process (`MasterPty::process_group_leader`).
pub struct Tab {
    pub master: Mutex<Box<dyn MasterPty + Send>>,
    writer: Mutex<Box<dyn Write + Send>>,
    child: Mutex<Box<dyn Child + Send + Sync>>,
}

fn io_err(e: impl std::fmt::Display) -> io::Error {
    io::Error::other(e.to_string())
}

fn size(rows: u16, cols: u16) -> PtySize {
    PtySize { rows, cols, pixel_width: 0, pixel_height: 0 }
}

/// Starts `cmd` on a new pty. A reader thread sends `Output` frames, then
/// `Exit` when the program ends.
pub fn spawn(
    cmd: CommandBuilder,
    rows: u16,
    cols: u16,
    on_frame: impl Fn(TabFrame) + Send + 'static,
) -> io::Result<Tab> {
    let pair = native_pty_system().openpty(size(rows, cols)).map_err(io_err)?;
    let child = pair.slave.spawn_command(cmd).map_err(io_err)?;
    drop(pair.slave);
    let mut reader = pair.master.try_clone_reader().map_err(io_err)?;
    let writer = pair.master.take_writer().map_err(io_err)?;
    std::thread::spawn(move || {
        let mut buf = [0u8; 16 * 1024];
        loop {
            match reader.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => on_frame(TabFrame::Output { data: STANDARD.encode(&buf[..n]) }),
            }
        }
        on_frame(TabFrame::Exit);
    });
    Ok(Tab {
        master: Mutex::new(pair.master),
        writer: Mutex::new(writer),
        child: Mutex::new(child),
    })
}

impl Tab {
    pub fn write(&self, bytes: &[u8]) -> io::Result<()> {
        let mut w = self.writer.lock().unwrap();
        w.write_all(bytes)?;
        w.flush()
    }

    pub fn resize(&self, rows: u16, cols: u16) {
        let _ = self.master.lock().unwrap().resize(size(rows, cols));
    }

    pub fn close(&self) {
        let _ = self.child.lock().unwrap().kill();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::Duration;

    #[cfg(unix)]
    #[test]
    fn spawn_streams_output_and_exit() {
        let (tx, rx) = mpsc::channel();
        let mut cmd = CommandBuilder::new("/bin/sh");
        cmd.args(["-c", "printf hello"]);
        let tab = spawn(cmd, 24, 80, move |f| {
            let _ = tx.send(f);
        })
        .unwrap();
        let mut text = Vec::new();
        loop {
            match rx.recv_timeout(Duration::from_secs(10)).unwrap() {
                TabFrame::Output { data } => text.extend(STANDARD.decode(data).unwrap()),
                TabFrame::Exit => break,
                TabFrame::Agent { .. } => {}
            }
        }
        assert_eq!(String::from_utf8_lossy(&text), "hello");
        tab.close();
    }
}
