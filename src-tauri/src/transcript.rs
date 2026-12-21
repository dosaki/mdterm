//! Claude's replies, read from its JSONL transcripts.

// Used by the agent loop (Task 9).
#![allow(dead_code)]

use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread::JoinHandle;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use notify::{RecursiveMode, Watcher};
use serde::Serialize;

const HISTORY_FILES: usize = 3;
const HISTORY_BLOCKS: usize = 200;
const HISTORY_TAIL: u64 = 4 * 1024 * 1024;
const POLL: Duration = Duration::from_secs(2);
const WAIT_FOR_DIR: Duration = Duration::from_millis(200);

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Reply {
    pub id: String,
    pub text: String,
    pub cwd: String,
    pub agent: &'static str,
}

/// `YYYY-MM-DDTHH:MM:SS(.fff)Z` as a `SystemTime`; anything else is `None`.
fn parse_time(s: &str) -> Option<SystemTime> {
    let b = s.as_bytes();
    let num = |from: usize, to: usize| -> Option<i64> {
        let part = s.get(from..to)?;
        if !part.bytes().all(|c| c.is_ascii_digit()) {
            return None;
        }
        part.parse().ok()
    };
    if b.len() < 20 || b[4] != b'-' || b[7] != b'-' || b[10] != b'T' || b[13] != b':' || b[16] != b':' {
        return None;
    }
    let (y, m, d) = (num(0, 4)?, num(5, 7)?, num(8, 10)?);
    let (hh, mm, ss) = (num(11, 13)?, num(14, 16)?, num(17, 19)?);
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) || hh > 23 || mm > 59 || ss > 60 {
        return None;
    }
    let mut nanos = 0u32;
    let mut i = 19;
    if b[i] == b'.' {
        let start = i + 1;
        i = start;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
        if i == start {
            return None;
        }
        let digits = &s[start..i.min(start + 9)];
        nanos = format!("{digits:0<9}").parse().ok()?;
    }
    if &s[i..] != "Z" {
        return None;
    }
    // Days from the civil date (Howard Hinnant's algorithm).
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe - 719468;
    let secs = days * 86400 + hh * 3600 + mm * 60 + ss;
    let t = if secs >= 0 {
        UNIX_EPOCH + Duration::from_secs(secs as u64)
    } else {
        UNIX_EPOCH - Duration::from_secs(secs.unsigned_abs())
    };
    Some(t + Duration::from_nanos(nanos as u64))
}

/// The text blocks of one assistant entry, as replies with id `uuid:index`.
pub fn parse_line(line: &str, since: Option<SystemTime>) -> Vec<Reply> {
    if !line.contains("\"assistant\"") {
        return vec![]; // most lines are user entries and tool results: skip the JSON parse
    }
    let Ok(v) = serde_json::from_str::<serde_json::Value>(line) else { return vec![] };
    if v["type"] != "assistant" {
        return vec![];
    }
    if let Some(since) = since {
        match v["timestamp"].as_str().and_then(parse_time) {
            Some(t) if t >= since => {}
            _ => return vec![],
        }
    }
    let (Some(uuid), Some(content)) = (v["uuid"].as_str(), v["message"]["content"].as_array()) else {
        return vec![];
    };
    let cwd = v["cwd"].as_str().unwrap_or("");
    content
        .iter()
        .enumerate()
        .filter(|(_, c)| c["type"] == "text")
        .filter_map(|(i, c)| {
            let text = c["text"].as_str()?;
            (!text.trim().is_empty()).then(|| Reply {
                id: format!("{uuid}:{i}"),
                text: text.to_string(),
                cwd: cwd.to_string(),
                agent: "claude",
            })
        })
        .collect()
}

/// Reads transcripts, remembering per file where it stopped (always just after a "\n", so a
/// partial last line is read again once it is complete) and which reply ids it has produced.
#[derive(Default)]
pub struct Reader {
    offsets: HashMap<PathBuf, u64>,
    seen: HashSet<String>,
}

impl Reader {
    pub fn new() -> Self {
        Self::default()
    }

    fn take_new(&mut self, replies: Vec<Reply>) -> Vec<Reply> {
        replies.into_iter().filter(|r| self.seen.insert(r.id.clone())).collect()
    }

    /// Replies appended to `file` since the last call; a line without "\n" waits.
    /// A file not seen before is read from its last 4 MB only (as `history` does).
    pub fn read_new(&mut self, file: &Path, since: Option<SystemTime>) -> Vec<Reply> {
        let Ok(mut f) = File::open(file) else { return vec![] };
        let Ok(len) = f.metadata().map(|m| m.len()) else { return vec![] };
        let known = self.offsets.get(file).copied().filter(|&o| o <= len); // else truncated or replaced
        let from = known.unwrap_or_else(|| len.saturating_sub(HISTORY_TAIL));
        if len == from || f.seek(SeekFrom::Start(from)).is_err() {
            return vec![];
        }
        let mut buf = Vec::new();
        if f.take(len - from).read_to_end(&mut buf).is_err() {
            return vec![];
        }
        let Some(end) = buf.iter().rposition(|&b| b == b'\n') else { return vec![] };
        self.offsets.insert(file.to_path_buf(), from + end as u64 + 1);
        let first = if known.is_none() && from > 0 { buf.iter().position(|&b| b == b'\n').map_or(0, |p| p + 1) } else { 0 };
        if first > end {
            return vec![];
        }
        let found = lines(&buf[first..end]).flat_map(|l| parse_line(l, since)).collect();
        self.take_new(found)
    }

    /// Start `file` at its end, so only later appends are read.
    pub fn skip_existing(&mut self, file: &Path) {
        if let Ok(m) = std::fs::metadata(file) {
            self.offsets.insert(file.to_path_buf(), m.len());
        }
    }

    pub fn knows(&self, file: &Path) -> bool {
        self.offsets.contains_key(file)
    }

    /// The last 200 text blocks of each of the 3 newest transcripts in `dir` (oldest file first),
    /// reading at most the last 4 MB of each. Those files continue from their end in `read_new`.
    pub fn history(&mut self, dir: &Path) -> Vec<Reply> {
        let mut files: Vec<(SystemTime, PathBuf)> = std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.path().extension().is_some_and(|x| x == "jsonl"))
            .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
            .collect();
        files.sort_by(|a, b| b.0.cmp(&a.0));
        files.truncate(HISTORY_FILES);
        files.reverse();
        let mut out = Vec::new();
        for (_, file) in files {
            let replies = self.history_of(&file);
            out.extend(self.take_new(replies));
        }
        out
    }

    fn history_of(&mut self, file: &Path) -> Vec<Reply> {
        let Ok(mut f) = File::open(file) else { return vec![] };
        let Ok(len) = f.metadata().map(|m| m.len()) else { return vec![] };
        let start = len.saturating_sub(HISTORY_TAIL);
        if f.seek(SeekFrom::Start(start)).is_err() {
            return vec![];
        }
        let mut buf = Vec::new();
        if f.take(len - start).read_to_end(&mut buf).is_err() {
            return vec![];
        }
        // Complete lines only: drop a partial first line when starting mid-file, and a last line without "\n".
        let first = if start > 0 { buf.iter().position(|&b| b == b'\n').map_or(buf.len(), |p| p + 1) } else { 0 };
        let end = buf.iter().rposition(|&b| b == b'\n').map_or(first, |p| p + 1).max(first);
        self.offsets.insert(file.to_path_buf(), start + end as u64);
        let mut replies: Vec<Reply> = lines(&buf[first..end]).flat_map(|l| parse_line(l, None)).collect();
        let skip = replies.len().saturating_sub(HISTORY_BLOCKS);
        replies.drain(..skip);
        replies
    }
}

fn lines(buf: &[u8]) -> impl Iterator<Item = &str> {
    buf.split(|&b| b == b'\n').filter_map(|l| std::str::from_utf8(l).ok()).filter(|l| !l.trim().is_empty())
}

/// A running watcher; dropping it stops its thread and waits for it to finish.
/// That wait includes a callback that is running: do not drop a `Watch` while holding a lock
/// the callback takes, or the two wait on each other.
pub struct Watch {
    stop: mpsc::Sender<Msg>,
    thread: Option<JoinHandle<()>>,
}

enum Msg {
    Changed,
    Stop,
}

impl Drop for Watch {
    fn drop(&mut self) {
        let _ = self.stop.send(Msg::Stop);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// Calls `on_replies` with replies written to `dir`'s transcripts at or after `since`.
/// Pass the `Reader` that ran `history`, so replies it sent are not sent again. Waits for `dir` to appear. A filesystem watcher wakes it; a 2 s poll is the backstop.
pub fn watch(dir: PathBuf, since: SystemTime, reader: Reader, on_replies: impl Fn(Vec<Reply>) + Send + 'static) -> Watch {
    let (tx, rx) = mpsc::channel();
    let events = tx.clone();
    let thread = std::thread::spawn(move || {
        let mut reader = reader;
        let mut watcher: Option<notify::RecommendedWatcher> = None;
        loop {
            if watcher.is_none() && dir.is_dir() {
                let events = events.clone();
                watcher = notify::recommended_watcher(move |_| {
                    let _ = events.send(Msg::Changed);
                })
                .ok()
                .and_then(|mut w| w.watch(&dir, RecursiveMode::NonRecursive).is_ok().then_some(w));
            }
            scan(&dir, since, &mut reader, &on_replies);
            // Without a filesystem watcher (dir not there yet, or watching failed) look more often.
            let wait = if watcher.is_some() { POLL } else { WAIT_FOR_DIR };
            match rx.recv_timeout(wait) {
                Ok(Msg::Stop) | Err(RecvTimeoutError::Disconnected) => return,
                Ok(Msg::Changed) => {
                    // Coalesce a burst of events into one scan.
                    while let Ok(m) = rx.try_recv() {
                        if matches!(m, Msg::Stop) {
                            return;
                        }
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
            }
        }
    });
    Watch { stop: tx, thread: Some(thread) }
}

fn scan(dir: &Path, since: SystemTime, reader: &mut Reader, on_replies: &impl Fn(Vec<Reply>)) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    let mut out = Vec::new();
    for e in entries.flatten() {
        let path = e.path();
        if path.extension().is_none_or(|x| x != "jsonl") {
            continue;
        }
        if !reader.knows(&path) && e.metadata().and_then(|m| m.modified()).is_ok_and(|t| t < since) {
            reader.skip_existing(&path); // written wholly before `since`: nothing in it can count
            continue;
        }
        out.extend(reader.read_new(&path, Some(since)));
    }
    if !out.is_empty() {
        on_replies(out);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::time::Instant;

    fn line(uuid: &str, ts: &str, blocks: &[&str]) -> String {
        let content: Vec<String> = blocks
            .iter()
            .map(|b| match b.strip_prefix("tool:") {
                Some(_) => r#"{"type":"tool_use","id":"t","name":"Bash","input":{}}"#.to_string(),
                None => format!(r#"{{"type":"text","text":{}}}"#, serde_json::to_string(b).unwrap()),
            })
            .collect();
        format!(
            r#"{{"type":"assistant","uuid":"{uuid}","timestamp":"{ts}","cwd":"/work/x","sessionId":"s","message":{{"content":[{}]}}}}"#,
            content.join(",")
        )
    }

    const TS: &str = "2026-12-19T21:53:55.836Z";

    fn append(file: &Path, s: &str) {
        let mut f = std::fs::OpenOptions::new().create(true).append(true).open(file).unwrap();
        f.write_all(s.as_bytes()).unwrap();
    }

    #[test]
    fn parse_line_takes_text_blocks() {
        let l = line("u", TS, &["A", "tool:x", "B"]);
        let r = parse_line(&l, None);
        let got: Vec<_> = r.iter().map(|r| (r.id.as_str(), r.text.as_str(), r.cwd.as_str(), r.agent)).collect();
        assert_eq!(got, vec![("u:0", "A", "/work/x", "claude"), ("u:2", "B", "/work/x", "claude")]);
        assert_eq!(
            serde_json::to_value(&r[0]).unwrap(),
            serde_json::json!({"id":"u:0","text":"A","cwd":"/work/x","agent":"claude"})
        );
    }

    #[test]
    fn parse_line_skips_users_blanks_and_old() {
        let user = r#"{"type":"user","uuid":"u","timestamp":"2026-12-19T21:53:55.836Z","message":{"content":"hi"}}"#;
        assert!(parse_line(user, None).is_empty());
        assert!(parse_line(&line("u", TS, &["  \n", "tool:x"]), None).is_empty());
        assert!(parse_line("not json", None).is_empty());
        let t = parse_time(TS).unwrap();
        assert_eq!(parse_line(&line("u", TS, &["A"]), Some(t)).len(), 1);
        assert!(parse_line(&line("u", TS, &["A"]), Some(t + Duration::from_millis(1))).is_empty());
    }

    #[test]
    fn parse_time_reads_rfc3339() {
        let secs = |s: &str| parse_time(s).unwrap().duration_since(UNIX_EPOCH).unwrap();
        assert_eq!(secs("1970-01-01T00:00:00Z"), Duration::ZERO);
        assert_eq!(secs("2026-12-19T21:53:55.836Z"), Duration::from_millis(1_797_717_235_836));
        assert_eq!(secs("2024-02-29T00:00:00.5Z"), Duration::from_millis(1_709_164_800_500));
        assert!(parse_time("2026-12-19T21:53:55+01:00").is_none());
        assert!(parse_time("garbage").is_none());
    }

    #[test]
    fn partial_lines_wait() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.jsonl");
        let l = line("u", TS, &["A"]);
        let (a, b) = l.split_at(l.len() / 2);
        let mut r = Reader::new();
        append(&file, a);
        assert!(r.read_new(&file, None).is_empty());
        append(&file, &format!("{b}\n"));
        assert_eq!(r.read_new(&file, None).len(), 1);
        assert!(r.read_new(&file, None).is_empty());
    }

    fn set_mtime(file: &Path, secs_ago: u64) {
        let f = File::options().write(true).open(file).unwrap();
        f.set_modified(SystemTime::now() - Duration::from_secs(secs_ago)).unwrap();
    }

    #[test]
    fn history_takes_three_newest() {
        let dir = tempfile::tempdir().unwrap();
        for (n, ago) in [(1, 400), (2, 300), (3, 200), (4, 100)] {
            let file = dir.path().join(format!("f{n}.jsonl"));
            let count = if n == 4 { 250 } else { 1 };
            for i in 0..count {
                append(&file, &format!("{}\n", line(&format!("f{n}-{i}"), TS, &[&format!("f{n}")])));
            }
            set_mtime(&file, ago);
        }
        append(&dir.path().join("note.txt"), "x");
        let mut r = Reader::new();
        let got = r.history(dir.path());
        let ids: Vec<_> = got.iter().map(|r| r.id.clone()).collect();
        assert_eq!(got.len(), 202);
        assert!(!ids.iter().any(|i| i.starts_with("f1-")));
        assert_eq!(ids[0], "f2-0:0");
        assert_eq!(ids[1], "f3-0:0");
        assert_eq!(ids[2], "f4-50:0"); // the last 200 of 250
        assert_eq!(ids[201], "f4-249:0");
        // Continues from the end: nothing twice, then only what is appended.
        assert!(r.read_new(&dir.path().join("f4.jsonl"), None).is_empty());
        append(&dir.path().join("f4.jsonl"), &format!("{}\n", line("later", TS, &["Z"])));
        assert_eq!(r.read_new(&dir.path().join("f4.jsonl"), None)[0].id, "later:0");
    }

    #[test]
    fn history_reads_only_the_tail_of_a_large_file() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("big.jsonl");
        {
            let mut f = std::io::BufWriter::new(File::create(&file).unwrap());
            let pad = format!(r#"{{"type":"user","uuid":"p","message":{{"content":"{}"}}}}"#, "x".repeat(9_000));
            for _ in 0..(30 * 1024 * 1024 / (pad.len() + 1)) {
                writeln!(f, "{pad}").unwrap();
            }
            writeln!(f, "{}", line("last", TS, &["the end"])).unwrap();
        }
        let mut r = Reader::new();
        let t = Instant::now();
        let got = r.history(dir.path());
        assert!(t.elapsed() < Duration::from_millis(300), "took {:?}", t.elapsed());
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].id, "last:0");
        assert!(r.read_new(&file, None).is_empty());
    }

    #[test]
    fn history_drops_a_partial_first_line() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.jsonl");
        // The first reply straddles the 4 MB cut; it must not be read as a broken line or twice.
        let big = "y".repeat(HISTORY_TAIL as usize);
        append(&file, &format!("{}\n", line("cut", TS, &[&big])));
        append(&file, &format!("{}\n", line("kept", TS, &["ok"])));
        let mut r = Reader::new();
        let got = r.history(dir.path());
        assert_eq!(got.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(), vec!["kept:0"]);
    }

    #[test]
    fn watch_sends_new_replies() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("slug");
        let (tx, rx) = mpsc::channel();
        let since = parse_time(TS).unwrap();
        let w = watch(dir.clone(), since, Reader::new(), move |r| {
            let _ = tx.send(r);
        });
        std::thread::sleep(Duration::from_millis(300));
        std::fs::create_dir(&dir).unwrap();
        let file = dir.join("s.jsonl");
        append(&file, &format!("{}\n", line("old", "2026-12-19T21:53:55.000Z", &["old"])));
        append(&file, &format!("{}\n", line("new", TS, &["fresh"])));
        let got = rx.recv_timeout(Duration::from_secs(3)).unwrap();
        assert_eq!(got.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(), vec!["new:0"]);
        let t = Instant::now();
        drop(w);
        assert!(t.elapsed() < Duration::from_millis(500), "drop took {:?}", t.elapsed());
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn watch_continues_after_history_without_repeats() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().to_path_buf();
        let file = dir.join("s.jsonl");
        append(&file, &format!("{}\n", line("one", TS, &["1"])));
        append(&file, &format!("{}\n", line("two", TS, &["2"])));
        let mut reader = Reader::new();
        assert_eq!(reader.history(&dir).len(), 2);
        let (tx, rx) = mpsc::channel();
        let _w = watch(dir.clone(), parse_time(TS).unwrap(), reader, move |r| {
            let _ = tx.send(r);
        });
        std::thread::sleep(Duration::from_millis(300));
        append(&file, &format!("{}\n", line("three", TS, &["3"])));
        let got = rx.recv_timeout(Duration::from_secs(3)).unwrap();
        assert_eq!(got.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(), vec!["three:0"]);
        assert!(rx.recv_timeout(Duration::from_millis(300)).is_err());
    }

    #[test]
    fn read_new_of_an_unseen_large_file_reads_only_the_tail() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("big.jsonl");
        {
            let mut f = std::io::BufWriter::new(File::create(&file).unwrap());
            let pad = format!(r#"{{"type":"user","uuid":"p","message":{{"content":"{}"}}}}"#, "x".repeat(9_000));
            for _ in 0..(30 * 1024 * 1024 / (pad.len() + 1)) {
                writeln!(f, "{pad}").unwrap();
            }
            writeln!(f, "{}", line("last", TS, &["the end"])).unwrap();
        }
        let mut r = Reader::new();
        let t = Instant::now();
        let got = r.read_new(&file, Some(parse_time(TS).unwrap()));
        assert!(t.elapsed() < Duration::from_millis(300), "took {:?}", t.elapsed());
        assert_eq!(got.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(), vec!["last:0"]);
    }
}
