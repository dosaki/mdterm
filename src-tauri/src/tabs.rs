//! One pty per tab: the Tauri-free core (`spawn`), the frames it streams,
//! and the agent loop that recognises Claude in front and sends its replies.

use std::io::{self, Read, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use portable_pty::{native_pty_system, Child, CommandBuilder, MasterPty, PtySize};
use serde::Serialize;

use crate::transcript::{self, Reply, Watch};
use crate::{agent, procinfo};

/// How often the agent loop looks at the tab.
const TICK: Duration = Duration::from_millis(100);
/// How long output must be quiet before the program in front is checked.
const QUIET: Duration = Duration::from_millis(300);
/// The least time between two checks.
const EVERY: Duration = Duration::from_secs(1);

/// What a tab streams to the window.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum TabFrame {
    /// The pty's output, bytes as base64.
    Output { data: String },
    /// The shell ended.
    Exit,
    /// The program in front and its folder, after each check.
    Agent { agent: Option<String>, cwd: Option<String> },
    /// A finished reply of the agent in front.
    Reply { reply: Reply },
}

type OnFrame = Arc<dyn Fn(TabFrame) + Send + Sync>;
type Master = Arc<Mutex<Box<dyn MasterPty + Send>>>;

/// A running tab. It keeps the pty's master, which the agent loop asks for
/// the foreground process (`MasterPty::process_group_leader`).
pub struct Tab {
    pub master: Master,
    writer: Mutex<Box<dyn Write + Send>>,
    child: Mutex<Box<dyn Child + Send + Sync>>,
    stop: Arc<AtomicBool>,
}

fn io_err(e: impl std::fmt::Display) -> io::Error {
    io::Error::other(e.to_string())
}

fn size(rows: u16, cols: u16) -> PtySize {
    PtySize { rows, cols, pixel_width: 0, pixel_height: 0 }
}

/// When output last arrived, and whether any arrived since the last check.
struct Activity {
    last: Instant,
    fresh: bool,
}

/// Starts `cmd` on a new pty. A reader thread sends `Output` frames, then
/// `Exit` when the program ends; the agent loop sends `Agent` and `Reply`.
pub fn spawn(
    cmd: CommandBuilder,
    rows: u16,
    cols: u16,
    on_frame: impl Fn(TabFrame) + Send + Sync + 'static,
) -> io::Result<Tab> {
    let on_frame: OnFrame = Arc::new(on_frame);
    let pair = native_pty_system().openpty(size(rows, cols)).map_err(io_err)?;
    let child = pair.slave.spawn_command(cmd).map_err(io_err)?;
    drop(pair.slave);
    let mut reader = pair.master.try_clone_reader().map_err(io_err)?;
    let writer = pair.master.take_writer().map_err(io_err)?;
    let master: Master = Arc::new(Mutex::new(pair.master));
    let stop = Arc::new(AtomicBool::new(false));
    let activity = Arc::new(Mutex::new(Activity { last: Instant::now(), fresh: false }));
    {
        let (on_frame, stop, activity) = (on_frame.clone(), stop.clone(), activity.clone());
        std::thread::spawn(move || {
            let mut buf = [0u8; 16 * 1024];
            loop {
                match reader.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        if let Ok(mut a) = activity.lock() {
                            *a = Activity { last: Instant::now(), fresh: true };
                        }
                        on_frame(TabFrame::Output { data: STANDARD.encode(&buf[..n]) })
                    }
                }
            }
            stop.store(true, Ordering::Relaxed);
            on_frame(TabFrame::Exit);
        });
    }
    {
        let (master, stop) = (master.clone(), stop.clone());
        std::thread::spawn(move || agent_loop(master, activity, stop, on_frame));
    }
    Ok(Tab { master, writer: Mutex::new(writer), child: Mutex::new(child), stop })
}

/// The Claude being watched: which process, and its transcript watcher.
struct Watched {
    pid: i32,
    start: SystemTime,
    _watch: Option<Watch>,
}

/// Every tick: once output has been quiet for `QUIET`, at most once per
/// `EVERY` and only after new output, checks the program in front. A new
/// Claude gets its history sent, then a watch on its transcripts; anything
/// else drops the watch. Ends with the tab, dropping the watch.
fn agent_loop(master: Master, activity: Arc<Mutex<Activity>>, stop: Arc<AtomicBool>, on_frame: OnFrame) {
    let home = PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| "/".into()));
    let mut last_check: Option<Instant> = None;
    let mut watched: Option<Watched> = None;
    while !stop.load(Ordering::Relaxed) {
        std::thread::sleep(TICK);
        let now = Instant::now();
        let due = activity.lock().map(|mut a| {
            let due = a.fresh && now.duration_since(a.last) >= QUIET && last_check.is_none_or(|t| now.duration_since(t) >= EVERY);
            if due {
                a.fresh = false;
            }
            due
        });
        if !due.unwrap_or(false) {
            continue;
        }
        last_check = Some(now);
        let pid = master.lock().ok().and_then(|m| m.process_group_leader());
        let info = pid.and_then(procinfo::proc_info);
        let cwd = info.as_ref().and_then(|p| p.cwd.clone());
        let cwd_text = cwd.as_ref().map(|c| c.to_string_lossy().into_owned());
        let Some(claude) = info.filter(agent::is_claude) else {
            // Dropped here, with no lock held: the watch's callback may be running.
            watched = None;
            on_frame(TabFrame::Agent { agent: None, cwd: cwd_text });
            continue;
        };
        on_frame(TabFrame::Agent { agent: Some("claude".into()), cwd: cwd_text });
        if watched.as_ref().is_some_and(|w| w.pid == claude.pid && w.start == claude.start) {
            continue;
        }
        // The previous Claude's watch stops before the new one's history is sent.
        drop(watched.take());
        let watch = cwd.map(|cwd| {
            let dir = agent::projects_dir(&claude, &home).join(agent::slug(&cwd));
            let mut reader = transcript::Reader::new();
            for reply in reader.history(&dir) {
                on_frame(TabFrame::Reply { reply });
            }
            let on_frame = on_frame.clone();
            transcript::watch(dir, claude.start, reader, move |replies| {
                for reply in replies {
                    on_frame(TabFrame::Reply { reply });
                }
            })
        });
        watched = Some(Watched { pid: claude.pid, start: claude.start, _watch: watch });
    }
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
        self.stop.store(true, Ordering::Relaxed);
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
                _ => {}
            }
        }
        assert_eq!(String::from_utf8_lossy(&text), "hello");
        tab.close();
    }

    #[cfg(unix)]
    #[test]
    fn agent_loop_reports_claude() {
        let dir = tempfile::tempdir().unwrap();
        let claude = dir.path().join("claude");
        std::os::unix::fs::symlink("/bin/sleep", &claude).unwrap();
        let mut cmd = CommandBuilder::new("/bin/sh");
        cmd.args(["-c", "echo hi; exec \"$0\" 5", claude.to_str().unwrap()]);
        // Keeps the loop off the real ~/.claude/projects.
        cmd.env("CLAUDE_CONFIG_DIR", dir.path());
        cmd.cwd(dir.path());
        let (tx, rx) = mpsc::channel();
        let tab = spawn(cmd, 24, 80, move |f| {
            let _ = tx.send(f);
        })
        .unwrap();
        let deadline = std::time::Instant::now() + Duration::from_secs(2);
        let agent = loop {
            let left = deadline.saturating_duration_since(std::time::Instant::now());
            match rx.recv_timeout(left) {
                Ok(TabFrame::Agent { agent: Some(a), .. }) => break a,
                Ok(_) => {}
                Err(_) => panic!("no Agent frame naming Claude within 2 s"),
            }
        };
        assert_eq!(agent, "claude");
        tab.close();
    }
}
