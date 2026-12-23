//! For the Windows check (.github/workflows/windows.yml): plays a recorded Claude session through the same
//! pseudo-terminal the app opens (ConPTY on Windows, a pty elsewhere) and
//! records what comes out of it, in the recording's own format.
//!
//! `cargo run -p mdterm --example conpty_replay -- <in.jsonl> <out.jsonl>`
//!
//! The program inside the terminal is `node scripts/conpty/emit.mjs`, which
//! writes the recording's output as Claude (a Node program) would. At each
//! resize it asks for one through a file in a sync folder and waits until
//! this side has resized the terminal.

use portable_pty::{native_pty_system, CommandBuilder, PtySize};
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

fn size(cols: u16, rows: u16) -> PtySize {
    PtySize { rows, cols, pixel_width: 0, pixel_height: 0 }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (input, output) = (PathBuf::from(&args[1]), PathBuf::from(&args[2]));
    let events: Vec<Value> = std::fs::read_to_string(&input)
        .unwrap()
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    // The spike opened its terminals at 100x30; a resize that comes before
    // any output is the size the session started at.
    let first = events.iter().find(|e| e["type"] != "reply").unwrap();
    let (cols, rows) = if first["type"] == "resize" {
        (first["cols"].as_u64().unwrap() as u16, first["rows"].as_u64().unwrap() as u16)
    } else {
        (100, 30)
    };

    let sync = std::env::temp_dir().join(format!("conpty-replay-{}", std::process::id()));
    std::fs::create_dir_all(&sync).unwrap();
    let pair = native_pty_system().openpty(size(cols, rows)).unwrap();
    let emit = std::env::current_dir().unwrap().join("scripts").join("conpty").join("emit.mjs");
    let mut cmd = CommandBuilder::new("node");
    cmd.arg(&emit);
    cmd.arg(&input);
    cmd.arg(&sync);
    cmd.cwd(std::env::current_dir().unwrap());
    let mut child = pair.slave.spawn_command(cmd).unwrap();
    drop(pair.slave);

    let start = Instant::now();
    let out: Arc<Mutex<Vec<Value>>> = Arc::new(Mutex::new(vec![json!({"t": 0, "type": "resize", "cols": cols, "rows": rows})]));
    let mut reader = pair.master.try_clone_reader().unwrap();
    let sink = out.clone();
    let reading = std::thread::spawn(move || {
        let mut buf = [0u8; 16384];
        let mut held: Vec<u8> = Vec::new();
        while let Ok(n) = reader.read(&mut buf) {
            if n == 0 {
                break;
            }
            held.extend_from_slice(&buf[..n]);
            // Keep a character split across two reads for the next one.
            let ok = match std::str::from_utf8(&held) {
                Ok(_) => held.len(),
                Err(e) if e.error_len().is_none() => e.valid_up_to(),
                Err(_) => held.len(),
            };
            let d = String::from_utf8_lossy(&held[..ok]).into_owned();
            held.drain(..ok);
            let t = start.elapsed().as_millis() as u64;
            sink.lock().unwrap().push(json!({"t": t, "type": "out", "d": d}));
        }
    });
    // ConPTY asks where the cursor is (ESC[6n) before it shows anything;
    // a terminal answers, so this side answers too. (Not on Unix: there the
    // pty would echo the answer, as the emitter reads no input.)
    let mut writer = pair.master.take_writer().unwrap();
    let mut answered = 0;

    let mut asked = 0;
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            eprintln!("emitter exited: {status:?}");
            break;
        }
        let queries = out.lock().unwrap().iter().filter(|e| e["d"].as_str().is_some_and(|d| d.contains("\x1b[6n"))).count();
        while cfg!(windows) && answered < queries {
            let _ = writer.write_all(b"\x1b[1;1R");
            let _ = writer.flush();
            answered += 1;
        }
        let want = sync.join(format!("resize-{asked}"));
        if let Ok(s) = std::fs::read_to_string(&want) {
            if let Some((c, r)) = s.trim().split_once(' ') {
                // Let the output before the resize come through first.
                std::thread::sleep(Duration::from_millis(300));
                let (c, r): (u16, u16) = (c.parse().unwrap(), r.parse().unwrap());
                pair.master.resize(size(c, r)).unwrap();
                let t = start.elapsed().as_millis() as u64;
                out.lock().unwrap().push(json!({"t": t, "type": "resize", "cols": c, "rows": r}));
                std::fs::write(sync.join(format!("ack-{asked}")), "").unwrap();
                asked += 1;
            }
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    // ConPTY keeps the reader open until the pseudoconsole closes.
    std::thread::sleep(Duration::from_millis(1000));
    drop(writer);
    drop(pair.master);
    let _ = reading.join();

    let mut lines: Vec<String> = out.lock().unwrap().iter().map(|e| e.to_string()).collect();
    let t = start.elapsed().as_millis() as u64;
    for e in events.iter().filter(|e| e["type"] == "reply") {
        let mut r = e.clone();
        r["t"] = json!(t);
        lines.push(r.to_string());
    }
    std::fs::write(&output, lines.join("\n") + "\n").unwrap();
    let _ = std::fs::remove_dir_all(&sync);
    eprintln!("wrote {} events to {}", lines.len(), output.display());
}
