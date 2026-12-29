//! A process's path, arguments, environment, working directory and start time.
//!
//! macOS: `KERN_PROCARGS2`, `proc_pidinfo` (`PROC_PIDVNODEPATHINFO` for the
//! cwd, `PROC_PIDTBSDINFO` for the start time: it holds the same
//! `p_starttime` as `kinfo_proc`, and libc exposes it). Linux: `/proc/<pid>`;
//! the start time is `/proc/<pid>/stat` field 22 (clock ticks since boot)
//! divided by `sysconf(_SC_CLK_TCK)`, plus `btime` from `/proc/stat`. Reading another user's process fails and gives None.
//! Windows has no foreground process group, so `Procs` (the `sysinfo` crate)
//! looks through the processes under the shell instead.


use std::path::PathBuf;
use std::time::SystemTime;

#[derive(Debug, Clone)]
pub struct ProcInfo {
    pub pid: i32,
    pub path: PathBuf,
    pub argv: Vec<String>,
    pub env: Vec<(String, String)>,
    pub cwd: Option<PathBuf>,
    pub start: SystemTime,
}

/// `KERN_PROCARGS2`'s layout: `argc` as a native int, the executable's path,
/// NUL padding, `argc` NUL-terminated arguments, then the environment
/// (NUL-terminated `K=V` strings, ending at an empty one or the end).
/// None for a buffer too short to hold the header, path or arguments.
pub fn parse_procargs2(buf: &[u8]) -> Option<(PathBuf, Vec<String>, Vec<(String, String)>)> {
    let n = std::mem::size_of::<i32>();
    let argc = i32::from_ne_bytes(buf.get(..n)?.try_into().ok()?);
    if argc < 0 {
        return None;
    }
    let rest = &buf[n..];
    let end = rest.iter().position(|&c| c == 0)?;
    let path = PathBuf::from(String::from_utf8_lossy(&rest[..end]).into_owned());
    let mut at = end;
    while rest.get(at) == Some(&0) {
        at += 1;
    }
    let next = |at: &mut usize| -> Option<String> {
        let s = rest.get(*at..)?;
        if s.is_empty() {
            return None;
        }
        let e = s.iter().position(|&c| c == 0).unwrap_or(s.len());
        *at += e + 1;
        Some(String::from_utf8_lossy(&s[..e]).into_owned())
    };
    let mut argv = Vec::new();
    for _ in 0..argc {
        argv.push(next(&mut at)?);
    }
    let mut env = Vec::new();
    while let Some(s) = next(&mut at) {
        if s.is_empty() {
            break;
        }
        if let Some((k, v)) = s.split_once('=') {
            env.push((k.to_string(), v.to_string()));
        }
    }
    Some((path, argv, env))
}

/// Field 22 (`starttime`, in clock ticks since boot) of a `/proc/<pid>/stat`
/// line. `comm` (field 2) sits in parentheses and may hold spaces and
/// parentheses, so the fields are counted after the last `)`.
// Used by the Linux `proc_info` and by the tests.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn parse_stat_starttime(line: &str) -> Option<u64> {
    let after = &line[line.rfind(')')? + 1..];
    // `after` starts at field 3 (state), so field 22 is index 19.
    after.split_whitespace().nth(19)?.parse().ok()
}

#[cfg(target_os = "macos")]
pub fn proc_info(pid: i32) -> Option<ProcInfo> {
    use std::ffi::c_void;
    use std::time::{Duration, UNIX_EPOCH};

    // Arguments and environment.
    let mut mib = [libc::CTL_KERN, libc::KERN_ARGMAX];
    let mut max: libc::c_int = 0;
    let mut size = std::mem::size_of::<libc::c_int>();
    // SAFETY: reads one int into `max`.
    let ok = unsafe { libc::sysctl(mib.as_mut_ptr(), 2, &mut max as *mut _ as *mut c_void, &mut size, std::ptr::null_mut(), 0) } == 0;
    let cap = if ok && max > 0 { max as usize } else { 1024 * 1024 };
    let mut buf = vec![0u8; cap];
    let mut mib = [libc::CTL_KERN, libc::KERN_PROCARGS2, pid];
    let mut size = buf.len();
    // SAFETY: the kernel writes at most `size` bytes into `buf` and sets `size` to how many.
    let ok = unsafe { libc::sysctl(mib.as_mut_ptr(), 3, buf.as_mut_ptr() as *mut c_void, &mut size, std::ptr::null_mut(), 0) } == 0;
    if !ok {
        return None;
    }
    let (path, argv, env) = parse_procargs2(&buf[..size.min(buf.len())])?;

    // Working directory.
    // SAFETY: an all-zero proc_vnodepathinfo is valid (plain integers and char arrays).
    let mut vp: libc::proc_vnodepathinfo = unsafe { std::mem::zeroed() };
    let want = std::mem::size_of::<libc::proc_vnodepathinfo>() as libc::c_int;
    // SAFETY: writes at most `want` bytes into `vp`.
    let got = unsafe { libc::proc_pidinfo(pid, libc::PROC_PIDVNODEPATHINFO, 0, &mut vp as *mut _ as *mut c_void, want) };
    let cwd = if got == want {
        // SAFETY: `vip_path` is a char array of MAXPATHLEN bytes, NUL-terminated by the kernel;
        // the bytes are read as a slice of that length and cut at the first NUL.
        let raw = unsafe { std::slice::from_raw_parts(vp.pvi_cdir.vip_path.as_ptr() as *const u8, 1024) };
        let end = raw.iter().position(|&c| c == 0).unwrap_or(raw.len());
        (end > 0).then(|| PathBuf::from(String::from_utf8_lossy(&raw[..end]).into_owned()))
    } else {
        None
    };

    // Start time.
    // SAFETY: an all-zero proc_bsdinfo is valid (plain integers and char arrays).
    let mut bi: libc::proc_bsdinfo = unsafe { std::mem::zeroed() };
    let want = std::mem::size_of::<libc::proc_bsdinfo>() as libc::c_int;
    // SAFETY: writes at most `want` bytes into `bi`.
    let got = unsafe { libc::proc_pidinfo(pid, libc::PROC_PIDTBSDINFO, 0, &mut bi as *mut _ as *mut c_void, want) };
    let start = if got == want {
        UNIX_EPOCH + Duration::new(bi.pbi_start_tvsec, (bi.pbi_start_tvusec as u32).saturating_mul(1000).min(999_999_999))
    } else {
        return None;
    };

    Some(ProcInfo { pid, path, argv, env, cwd, start })
}

#[cfg(target_os = "linux")]
pub fn proc_info(pid: i32) -> Option<ProcInfo> {
    let dir = PathBuf::from(format!("/proc/{pid}"));
    let path = std::fs::read_link(dir.join("exe")).ok()?;
    let strings = |name: &str| -> Option<Vec<String>> {
        let raw = std::fs::read(dir.join(name)).ok()?;
        Some(raw.split(|&c| c == 0).filter(|s| !s.is_empty()).map(|s| String::from_utf8_lossy(s).into_owned()).collect())
    };
    let argv = strings("cmdline")?;
    let env = strings("environ")?
        .into_iter()
        .filter_map(|s| s.split_once('=').map(|(k, v)| (k.to_string(), v.to_string())))
        .collect();
    let cwd = std::fs::read_link(dir.join("cwd")).ok();
    let ticks = parse_stat_starttime(&std::fs::read_to_string(dir.join("stat")).ok()?)?;
    // SAFETY: sysconf only reads a system constant.
    let hz = unsafe { libc::sysconf(libc::_SC_CLK_TCK) };
    if hz <= 0 {
        return None;
    }
    let btime: u64 = std::fs::read_to_string("/proc/stat")
        .ok()?
        .lines()
        .find_map(|l| l.strip_prefix("btime ")?.trim().parse().ok())?;
    let start = std::time::UNIX_EPOCH
        + std::time::Duration::from_secs(btime)
        + std::time::Duration::from_secs_f64(ticks as f64 / hz as f64);
    Some(ProcInfo { pid, path, argv, env, cwd, start })
}

#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
pub fn proc_info(_pid: i32) -> Option<ProcInfo> {
    None
}

/// The processes under `root` (not `root` itself), from a list of
/// `(pid, parent, start)`: nearest first and, at one depth, newest first.
/// A process that started before its parent is not its child: Windows
/// keeps a dead parent's pid in the child and gives that pid to new
/// processes.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn descendants(root: u32, procs: &[(u32, u32, u64)]) -> Vec<u32> {
    let start: std::collections::HashMap<u32, u64> = procs.iter().map(|&(p, _, s)| (p, s)).collect();
    let mut seen = std::collections::HashSet::from([root]);
    let mut out = Vec::new();
    let mut level = vec![root];
    while !level.is_empty() {
        let mut next: Vec<(u32, u64)> = procs
            .iter()
            .filter(|&&(p, parent, s)| level.contains(&parent) && !seen.contains(&p) && start.get(&parent).is_none_or(|&ps| s >= ps))
            .map(|&(p, _, s)| (p, s))
            .collect();
        next.sort_by_key(|&(_, s)| std::cmp::Reverse(s));
        seen.extend(next.iter().map(|&(p, _)| p));
        level = next.iter().map(|&(p, _)| p).collect();
        out.extend(&level);
    }
    out
}

/// The machine's processes, kept between checks.
#[cfg(windows)]
pub struct Procs(sysinfo::System);

#[cfg(windows)]
impl Procs {
    pub fn new() -> Option<Self> {
        sysinfo::System::new().ok().map(Self)
    }

    /// The first process under `root` (in `descendants`' order) that `want`
    /// accepts. `want` sees only its path and arguments; the one returned
    /// has its environment and working directory too.
    pub fn find_under(&mut self, root: u32, want: impl Fn(&ProcInfo) -> bool) -> Option<ProcInfo> {
        use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, UpdateKind};
        // Every process comes with its parent and start time.
        self.0.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing());
        let tree: Vec<(u32, u32, u64)> = self
            .0
            .processes()
            .values()
            .filter_map(|p| Some((p.pid().as_u32(), p.parent()?.as_u32(), p.start_time())))
            .collect();
        let under: Vec<Pid> = descendants(root, &tree).into_iter().map(Pid::from_u32).collect();
        if under.is_empty() {
            return None;
        }
        let names = ProcessRefreshKind::nothing().with_cmd(UpdateKind::Always).with_exe(UpdateKind::Always);
        self.0.refresh_processes_specifics(ProcessesToUpdate::Some(&under), false, names);
        let pick = under.into_iter().find(|&pid| self.info(pid).is_some_and(|i| want(&i)))?;
        self.get(pick.as_u32())
    }

    /// The process `pid`, read afresh, with its environment and working
    /// directory.
    pub fn get(&mut self, pid: u32) -> Option<ProcInfo> {
        use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, UpdateKind};
        let all = ProcessRefreshKind::nothing()
            .with_cmd(UpdateKind::Always)
            .with_exe(UpdateKind::Always)
            .with_environ(UpdateKind::Always)
            .with_cwd(UpdateKind::Always);
        self.0.refresh_processes_specifics(ProcessesToUpdate::Some(&[Pid::from_u32(pid)]), false, all);
        self.info(Pid::from_u32(pid))
    }

    fn info(&self, pid: sysinfo::Pid) -> Option<ProcInfo> {
        let p = self.0.process(pid)?;
        let text = |o: &std::ffi::OsString| o.to_string_lossy().into_owned();
        Some(ProcInfo {
            pid: pid.as_u32() as i32,
            path: p.exe().map(PathBuf::from).unwrap_or_default(),
            argv: p.cmd().iter().map(text).collect(),
            env: p
                .environ()
                .iter()
                .filter_map(|e| text(e).split_once('=').map(|(k, v)| (k.to_string(), v.to_string())))
                .collect(),
            // Windows keeps the folder with a trailing backslash; Claude
            // names its transcript folder from it without one.
            cwd: p.cwd().map(|c| c.components().collect()),
            start: std::time::UNIX_EPOCH + std::time::Duration::from_secs(p.start_time()),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn buf(argc: i32, rest: &[u8]) -> Vec<u8> {
        let mut b = argc.to_ne_bytes().to_vec();
        b.extend_from_slice(rest);
        b
    }

    #[test]
    fn parse_procargs2_reads_args_and_env() {
        let b = buf(
            2,
            b"/Users/u/.local/share/claude/versions/2.1.332\0\0\0claude\0--continue\0CLAUDE_CONFIG_DIR=/Users/u/.claude-max\0HOME=/Users/u\0\0",
        );
        let (path, argv, env) = parse_procargs2(&b).unwrap();
        assert_eq!(path, PathBuf::from("/Users/u/.local/share/claude/versions/2.1.332"));
        assert_eq!(argv, ["claude", "--continue"]);
        assert_eq!(
            env,
            [("CLAUDE_CONFIG_DIR".to_string(), "/Users/u/.claude-max".to_string()), ("HOME".to_string(), "/Users/u".to_string())]
        );
    }

    #[test]
    fn parse_procargs2_gives_none_for_garbage() {
        assert!(parse_procargs2(&[]).is_none());
        assert!(parse_procargs2(&[1, 0]).is_none());
        assert!(parse_procargs2(&buf(1, b"/bin/x")).is_none(), "no NUL after the path");
        assert!(parse_procargs2(&buf(3, b"/bin/x\0\0a\0b\0")).is_none(), "fewer args than argc");
        assert!(parse_procargs2(&buf(-1, b"/bin/x\0")).is_none());
        assert!(parse_procargs2(&buf(i32::MAX, b"/bin/x\0\0a\0")).is_none());
        let full = buf(2, b"/bin/x\0\0\0x\0y\0A=1\0\0");
        for n in 0..full.len() {
            let _ = parse_procargs2(&full[..n]); // never panics
        }
    }

    #[test]
    fn stat_starttime_survives_a_hostile_comm() {
        let line = "1234 (a) (b c) S 1 1234 1234 0 -1 4194560 100 0 0 0 1 2 0 0 20 0 1 0 987654 1000 50 18446744073709551615 0 0 0 0 0 0 0 0 0 0 0 0 17 0 0 0 0 0 0";
        assert_eq!(parse_stat_starttime(line), Some(987654));
        assert_eq!(parse_stat_starttime("1 (x) S 1 2"), None);
        assert_eq!(parse_stat_starttime("no parens"), None);
    }

    #[test]
    fn descendants_are_nearest_then_newest() {
        // 10 is the shell: 11 and 12 are its children (12 newer), 13 is
        // 11's. 20 is not under it, and 14 names 10 as its parent but
        // started before it (10's pid was reused).
        let procs = [(10, 1, 100), (11, 10, 110), (12, 10, 120), (13, 11, 130), (20, 1, 105), (14, 10, 90)];
        assert_eq!(descendants(10, &procs), [12, 11, 13]);
        assert_eq!(descendants(13, &procs), Vec::<u32>::new());
        assert_eq!(descendants(99, &procs), Vec::<u32>::new());
        // A loop of parents ends.
        assert_eq!(descendants(1, &[(2, 3, 0), (3, 2, 0), (4, 1, 0)]), [4]);
    }

    #[cfg(unix)]
    #[test]
    fn proc_info_of_self() {
        let p = proc_info(std::process::id() as i32).expect("own process");
        assert!(!p.argv.is_empty());
        let want = std::env::current_dir().unwrap().canonicalize().unwrap();
        assert_eq!(p.cwd.unwrap().canonicalize().unwrap(), want);
        assert!(p.env.iter().any(|(k, _)| k == "PATH"));
        assert!(p.start <= SystemTime::now());
    }
}
