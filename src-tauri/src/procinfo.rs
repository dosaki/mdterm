//! A process's path, arguments, environment, working directory and start time.
//!
//! macOS: `KERN_PROCARGS2`, `proc_pidinfo` (`PROC_PIDVNODEPATHINFO` for the
//! cwd, `PROC_PIDTBSDINFO` for the start time: it holds the same
//! `p_starttime` as `kinfo_proc`, and libc exposes it). Linux: `/proc/<pid>`;
//! the start time is the `/proc/<pid>` directory's mtime (the kernel creates
//! that entry when the process starts), which avoids parsing `stat` and the
//! boot time. Reading another user's process fails and gives None.

// Used by the agent loop (Task 9).
#![allow(dead_code)]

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
    let start = std::fs::metadata(&dir).ok()?.modified().ok()?;
    Some(ProcInfo { pid, path, argv, env, cwd, start })
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
pub fn proc_info(_pid: i32) -> Option<ProcInfo> {
    None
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
