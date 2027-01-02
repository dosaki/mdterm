//! One pty per tab: the Tauri-free core (`spawn`), the frames it streams,
//! and the agent loop that recognises Claude in front and sends its replies.

use std::io::{self, Read, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use portable_pty::{native_pty_system, ChildKiller, CommandBuilder, MasterPty, PtySize};
use serde::Serialize;

use crate::transcript::{self, Reply, Watch};
use crate::{agent, procinfo};

/// How often the agent loop looks at the tab.
const TICK: Duration = Duration::from_millis(100);
/// How long output must be quiet before the program in front is checked.
const QUIET: Duration = Duration::from_millis(300);
/// The least time between two checks.
const EVERY: Duration = Duration::from_secs(1);
/// The most bytes the writer puts into the pty in one go, so that it looks
/// for a cancel (see `Input::interrupt`) between pieces of a long paste.
const PIECE: usize = 256;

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
/// The pty's master; None once it is closed (on Windows, when the program ends).
type Master = Arc<Mutex<Option<Box<dyn MasterPty + Send>>>>;

/// A running tab. It keeps the pty's master, which the agent loop asks for
/// the foreground process (`MasterPty::process_group_leader`).
pub struct Tab {
    pub master: Master,
    input: Input,
    killer: Mutex<Box<dyn ChildKiller + Send + Sync>>,
    stop: Arc<AtomicBool>,
}

/// What is typed or pasted into a tab, on its way to the pty. A writer
/// thread empties the queue, so a write never waits for the program to
/// read: a pty takes only about 1 KB that the program has not read.
struct Input {
    tx: mpsc::Sender<(u64, Vec<u8>)>,
    /// Bytes queued or being written.
    pending: Arc<AtomicUsize>,
    /// Bumped by a cancel: the writer drops what was queued before it.
    epoch: Arc<AtomicU64>,
}

impl Input {
    fn start(mut writer: Box<dyn Write + Send>, master: Master) -> Input {
        let (tx, rx) = mpsc::channel::<(u64, Vec<u8>)>();
        let pending = Arc::new(AtomicUsize::new(0));
        let epoch = Arc::new(AtomicU64::new(0));
        let (left, now) = (pending.clone(), epoch.clone());
        #[cfg(target_os = "macos")]
        let fd = master.lock().ok().and_then(|m| m.as_ref()?.as_raw_fd());
        #[cfg(not(target_os = "macos"))]
        let _ = master;
        std::thread::spawn(move || {
            for (at, bytes) in rx {
                let mut done = 0;
                while done < bytes.len() && at == now.load(Ordering::SeqCst) {
                    let end = (done + PIECE).min(bytes.len());
                    if writer.write_all(&bytes[done..end]).and_then(|_| writer.flush()).is_err() {
                        break;
                    }
                    left.fetch_sub(end - done, Ordering::SeqCst);
                    done = end;
                    // A cancel came while this piece waited: it may have
                    // landed after the cancel's flush, so flush again.
                    #[cfg(target_os = "macos")]
                    if at != now.load(Ordering::SeqCst) {
                        if let Some(fd) = fd {
                            unsafe { libc::tcflush(fd, libc::TCIFLUSH) };
                        }
                    }
                }
                left.fetch_sub(bytes.len() - done, Ordering::SeqCst);
            }
        });
        Input { tx, pending, epoch }
    }

    /// Queues `bytes` and returns at once.
    fn push(&self, bytes: &[u8]) -> io::Result<()> {
        self.pending.fetch_add(bytes.len(), Ordering::SeqCst);
        let at = self.epoch.load(Ordering::SeqCst);
        self.tx.send((at, bytes.to_vec())).map_err(|_| {
            self.pending.fetch_sub(bytes.len(), Ordering::SeqCst);
            io::Error::new(io::ErrorKind::BrokenPipe, "the tab is closed")
        })
    }

    /// Drops what is queued, as a terminal's line discipline flushes its
    /// input on Ctrl+C.
    fn cancel(&self) {
        self.epoch.fetch_add(1, Ordering::SeqCst);
    }
}

/// The signal a lone byte stands for, as the line discipline would send it:
/// only with `ISIG` on, for the terminal's own interrupt, quit and suspend
/// characters. Also whether the input is flushed with it (no `NOFLSH`).
#[cfg(unix)]
fn signal_of(bytes: &[u8], t: &libc::termios) -> Option<(libc::c_int, bool)> {
    let [b] = bytes else { return None };
    if t.c_lflag & libc::ISIG == 0 || *b == libc::_POSIX_VDISABLE as u8 {
        return None;
    }
    let sig = [(libc::VINTR, libc::SIGINT), (libc::VQUIT, libc::SIGQUIT), (libc::VSUSP, libc::SIGTSTP)]
        .into_iter()
        .find(|&(i, _)| t.c_cc[i] == *b)?
        .1;
    Some((sig, t.c_lflag & libc::NOFLSH == 0))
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
    let mut child = pair.slave.spawn_command(cmd).map_err(io_err)?;
    let shell = child.process_id();
    let killer = child.clone_killer();
    drop(pair.slave);
    let mut reader = pair.master.try_clone_reader().map_err(io_err)?;
    let writer = pair.master.take_writer().map_err(io_err)?;
    let master: Master = Arc::new(Mutex::new(Some(pair.master)));
    let input = Input::start(writer, master.clone());
    {
        let master = master.clone();
        std::thread::spawn(move || {
            let _ = child.wait();
            // A Windows pseudo console outlives its program, and the reader
            // sees no end until it closes: close it once the program ends.
            #[cfg(windows)]
            if let Ok(mut m) = master.lock() {
                m.take();
            }
            let _ = master;
        });
    }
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
        std::thread::spawn(move || agent_loop(master, shell, activity, stop, on_frame));
    }
    Ok(Tab { master, input, killer: Mutex::new(killer), stop })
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
///
/// The program in front is the pty's foreground process group on Unix. On
/// Windows, which has none, it is the nearest Claude under the shell
/// (`shell`, its pid), else the shell itself, whose working folder our
/// PowerShell prompt keeps where the shell is.
fn agent_loop(master: Master, shell: Option<u32>, activity: Arc<Mutex<Activity>>, stop: Arc<AtomicBool>, on_frame: OnFrame) {
    let home = PathBuf::from(std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).unwrap_or_else(|| "/".into()));
    #[cfg(windows)]
    let mut procs = procinfo::Procs::new();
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
        #[cfg(unix)]
        let info = {
            let _ = shell;
            master.lock().ok().and_then(|m| m.as_ref()?.process_group_leader()).and_then(procinfo::proc_info)
        };
        #[cfg(windows)]
        let info = {
            let _ = &master;
            shell.zip(procs.as_mut()).and_then(|(sh, p)| p.find_under(sh, agent::is_claude).or_else(|| p.get(sh)))
        };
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
    /// Queues `bytes` for the program and returns at once. While earlier
    /// input still waits for the program to read it, Ctrl+C (or the quit or
    /// suspend key) cannot get through the pty, so it is done here as the
    /// line discipline would: the foreground group gets the signal and the
    /// unread input is dropped.
    pub fn write(&self, bytes: &[u8]) -> io::Result<()> {
        #[cfg(unix)]
        if self.input.pending.load(Ordering::SeqCst) > 0 && self.interrupt(bytes) {
            return Ok(());
        }
        self.input.push(bytes)
    }

    /// Sends the signal `bytes` stands for, if any; true when it did.
    #[cfg(unix)]
    fn interrupt(&self, bytes: &[u8]) -> bool {
        let m = self.master.lock().unwrap();
        let Some(m) = m.as_ref() else { return false };
        let (Some(fd), Some(pgrp)) = (m.as_raw_fd(), m.process_group_leader()) else { return false };
        let mut t: libc::termios = unsafe { std::mem::zeroed() };
        if unsafe { libc::tcgetattr(fd, &mut t) } != 0 {
            return false;
        }
        let Some((sig, flush)) = signal_of(bytes, &t) else { return false };
        if flush {
            self.input.cancel();
            // On macOS the master and the program's end share one tty, so
            // this drops what the program has not read yet.
            #[cfg(target_os = "macos")]
            unsafe {
                libc::tcflush(fd, libc::TCIFLUSH)
            };
        }
        unsafe { libc::kill(-pgrp, sig) };
        true
    }

    pub fn resize(&self, rows: u16, cols: u16) {
        if let Some(m) = self.master.lock().unwrap().as_ref() {
            let _ = m.resize(size(rows, cols));
        }
    }

    pub fn close(&self) {
        self.stop.store(true, Ordering::Relaxed);
        self.input.cancel();
        let _ = self.killer.lock().unwrap().kill();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::Duration;

    #[test]
    fn spawn_streams_output_and_exit() {
        let (tx, rx) = mpsc::channel();
        #[cfg(unix)]
        let cmd = {
            let mut cmd = CommandBuilder::new("/bin/sh");
            cmd.args(["-c", "printf hello"]);
            cmd
        };
        #[cfg(windows)]
        let cmd = {
            let mut cmd = CommandBuilder::new("cmd.exe");
            cmd.args(["/c", "echo hello"]);
            cmd
        };
        let tab = spawn(cmd, 24, 80, move |f| {
            let _ = tx.send(f);
        })
        .unwrap();
        let mut text = Vec::new();
        let mut answered = false;
        loop {
            match rx.recv_timeout(Duration::from_secs(10)).expect("no Exit frame") {
                TabFrame::Output { data } => text.extend(STANDARD.decode(data).unwrap()),
                TabFrame::Exit => break,
                _ => {}
            }
            // A Windows pseudo console asks where the cursor is, and runs
            // nothing until it is told; xterm answers it in the app.
            if !answered && text.windows(4).any(|w| w == b"\x1b[6n") {
                answered = true;
                tab.write(b"\x1b[1;1R").unwrap();
            }
        }
        assert!(String::from_utf8_lossy(&text).contains("hello"), "{}", String::from_utf8_lossy(&text));
        tab.close();
    }

    /// Collects the tab's output until `want` shows after `from`, or `wait` passes.
    fn wait_for(rx: &mpsc::Receiver<TabFrame>, text: &mut Vec<u8>, want: &str, wait: Duration) -> bool {
        let deadline = std::time::Instant::now() + wait;
        loop {
            if String::from_utf8_lossy(text).contains(want) {
                return true;
            }
            let left = deadline.saturating_duration_since(std::time::Instant::now());
            match rx.recv_timeout(left) {
                Ok(TabFrame::Output { data }) => text.extend(STANDARD.decode(data).unwrap()),
                Ok(_) => {}
                Err(_) => return false,
            }
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_write_returns_at_once_while_the_program_does_not_read() {
        let mut cmd = CommandBuilder::new("/bin/sleep");
        cmd.arg("5");
        let tab = spawn(cmd, 24, 80, |_| {}).unwrap();
        let start = std::time::Instant::now();
        // Whole lines: a pty in cooked mode drops an over-long line rather than wait.
        let _ = tab.write(format!("{}\n", "x".repeat(63)).repeat(1024).as_bytes());
        let took = start.elapsed();
        assert!(took < Duration::from_millis(100), "write took {took:?}");
        let start = std::time::Instant::now();
        tab.close();
        let took = start.elapsed();
        assert!(took < Duration::from_secs(1), "close took {took:?}");
    }

    #[cfg(unix)]
    #[test]
    fn ctrl_c_gets_past_a_paste_the_program_does_not_read() {
        let mut cmd = CommandBuilder::new("/bin/sh");
        cmd.args(["-c", "stty -echo; trap 'echo INT' INT; echo READY; sleep 10; echo AFTER; exec cat"]);
        let (tx, rx) = mpsc::channel();
        let tab = spawn(cmd, 24, 80, move |f| {
            let _ = tx.send(f);
        })
        .unwrap();
        let mut text = Vec::new();
        assert!(wait_for(&rx, &mut text, "READY", Duration::from_secs(5)));
        let start = std::time::Instant::now();
        let _ = tab.write("echo a pasted line of a script\n".repeat(60).as_bytes());
        std::thread::sleep(Duration::from_millis(200));
        let _ = tab.write(&[3]);
        assert!(wait_for(&rx, &mut text, "AFTER", Duration::from_secs(3)), "no AFTER: {}", String::from_utf8_lossy(&text));
        assert!(start.elapsed() < Duration::from_secs(3), "Ctrl+C waited for the paste");
        let _ = tab.write(b"marker\n");
        assert!(wait_for(&rx, &mut text, "marker", Duration::from_secs(3)));
        let out = String::from_utf8_lossy(&text).into_owned();
        let after = out.split("AFTER").nth(1).unwrap();
        // macOS drops what the program had not read, as a terminal does on Ctrl+C.
        #[cfg(target_os = "macos")]
        assert!(!after.contains("pasted"), "the paste reached the program after Ctrl+C: {after}");
        let _ = after;
        tab.close();
    }

    #[cfg(unix)]
    #[test]
    fn only_a_lone_signal_key_with_isig_is_a_signal() {
        let mut t: libc::termios = unsafe { std::mem::zeroed() };
        t.c_lflag = libc::ISIG;
        t.c_cc[libc::VINTR] = 3;
        t.c_cc[libc::VQUIT] = 0x1c;
        t.c_cc[libc::VSUSP] = 0x1a;
        assert_eq!(signal_of(&[3], &t), Some((libc::SIGINT, true)));
        assert_eq!(signal_of(&[0x1c], &t), Some((libc::SIGQUIT, true)));
        assert_eq!(signal_of(&[0x1a], &t), Some((libc::SIGTSTP, true)));
        assert_eq!(signal_of(b"a", &t), None);
        assert_eq!(signal_of(&[3, 3], &t), None);
        t.c_lflag = libc::ISIG | libc::NOFLSH;
        assert_eq!(signal_of(&[3], &t), Some((libc::SIGINT, false)));
        t.c_lflag = 0;
        assert_eq!(signal_of(&[3], &t), None);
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

    /// Claude found under the shell: a copy of ping named claude.exe, run by cmd.
    #[cfg(windows)]
    #[test]
    fn agent_loop_reports_claude_under_the_shell() {
        let dir = tempfile::tempdir().unwrap();
        let ping = std::path::Path::new(&std::env::var("SystemRoot").unwrap()).join(r"System32\PING.EXE");
        std::fs::copy(ping, dir.path().join("claude.exe")).unwrap();
        let mut cmd = CommandBuilder::new("cmd.exe");
        cmd.args(["/c", "echo hi & claude.exe -n 8 127.0.0.1"]);
        // Keeps the loop off the real ~/.claude/projects.
        cmd.env("CLAUDE_CONFIG_DIR", dir.path());
        cmd.cwd(dir.path());
        // Where Claude keeps this folder's transcript: its slug is made
        // from the folder as Node gives it, with no trailing backslash.
        let projects = dir.path().join("projects").join(agent::slug(dir.path()));
        std::fs::create_dir_all(&projects).unwrap();
        std::fs::write(
            projects.join("s.jsonl"),
            "{\"type\":\"assistant\",\"uuid\":\"u\",\"timestamp\":\"2026-01-01T00:00:00Z\",\"cwd\":\"x\",\"message\":{\"content\":[{\"type\":\"text\",\"text\":\"hello\"}]}}\n",
        )
        .unwrap();
        let (tx, rx) = mpsc::channel();
        let tab = spawn(cmd, 24, 80, move |f| {
            let _ = tx.send(f);
        })
        .unwrap();
        let deadline = std::time::Instant::now() + Duration::from_secs(6);
        let mut seen = String::new();
        let mut cwd = None;
        let reply = loop {
            let left = deadline.saturating_duration_since(std::time::Instant::now());
            match rx.recv_timeout(left) {
                Ok(TabFrame::Agent { agent: Some(a), cwd: c }) => {
                    assert_eq!(a, "claude");
                    cwd = c;
                }
                Ok(TabFrame::Reply { reply }) => break reply,
                Ok(TabFrame::Output { data }) => {
                    let text = String::from_utf8_lossy(&STANDARD.decode(data).unwrap()).into_owned();
                    // ConPTY shows nothing until its cursor query is
                    // answered, as the window's terminal does in the app.
                    if text.contains("\x1b[6n") {
                        tab.write(b"\x1b[1;1R").unwrap();
                    }
                    seen.push_str(&text);
                }
                Ok(_) => {}
                Err(_) => panic!("no reply from Claude's transcript within 6 s; folder {cwd:?}; output: {seen:?}"),
            }
        };
        assert_eq!(reply.text, "hello");
        let cwd = cwd.expect("Claude's folder");
        assert!(!cwd.ends_with(['\\', '/']), "{cwd}");
        let want = dir.path().canonicalize().unwrap();
        assert_eq!(std::path::PathBuf::from(cwd).canonicalize().unwrap(), want);
        tab.close();
    }

    /// With no Claude, the folder is the shell's own, and follows a `cd`.
    #[cfg(windows)]
    #[test]
    fn agent_loop_reports_the_shells_folder() {
        let dir = tempfile::tempdir().unwrap();
        let sub = dir.path().join("sub");
        std::fs::create_dir(&sub).unwrap();
        let mut cmd = CommandBuilder::new("powershell.exe");
        cmd.args(["-NoLogo", "-NoProfile"]);
        cmd.args(crate::integration::powershell_args(None));
        cmd.cwd(dir.path());
        let (tx, rx) = mpsc::channel();
        let tab = spawn(cmd, 24, 80, move |f| {
            let _ = tx.send(f);
        })
        .unwrap();
        let want = sub.canonicalize().unwrap();
        let deadline = std::time::Instant::now() + Duration::from_secs(20);
        let mut seen = String::new();
        let mut folders = Vec::new();
        loop {
            let left = deadline.saturating_duration_since(std::time::Instant::now());
            match rx.recv_timeout(left) {
                Ok(TabFrame::Agent { agent: None, cwd: Some(c) }) => {
                    if std::path::Path::new(&c).canonicalize().is_ok_and(|c| c == want) {
                        break;
                    }
                    folders.push(c);
                }
                Ok(TabFrame::Output { data }) => {
                    let text = String::from_utf8_lossy(&STANDARD.decode(data).unwrap()).into_owned();
                    if text.contains("\x1b[6n") {
                        tab.write(b"\x1b[1;1R").unwrap();
                        tab.write(b"cd sub\r").unwrap();
                    }
                    seen.push_str(&text);
                }
                Ok(_) => {}
                Err(_) => panic!("the folder never became {want:?}; it was {folders:?}; output: {seen:?}"),
            }
        }
        tab.close();
    }
}
