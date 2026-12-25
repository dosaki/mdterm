//! The images that replies name, served to the page as `mdimg://`.


use std::collections::HashSet;
#[cfg(unix)]
use std::os::unix::fs::OpenOptionsExt;
use std::io::Read;
use std::path::{Component, Path, PathBuf};

use percent_encoding::percent_decode_str;

use crate::transcript::Reply;

const MAX_BYTES: u64 = 10 * 1024 * 1024;

#[derive(Debug, PartialEq)]
pub enum ImageError {
    NotFound,
    NotImage,
    TooBig,
}

fn decode(s: &str) -> Option<String> {
    let d = percent_decode_str(s).decode_utf8().ok()?.into_owned();
    (!d.contains('\0')).then_some(d)
}

/// A URL scheme, as `https` in `https://…`.
fn scheme(s: &str) -> Option<&str> {
    let (head, _) = s.split_once(':')?;
    let mut chars = head.chars();
    let ok = chars.next()?.is_ascii_alphabetic()
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '.' | '-'));
    ok.then_some(head)
}

/// Paths the OS automounts on access: opening one can contact a host a reply
/// names. Matched case-insensitively (APFS is) by leading components.
/// Symlinks are followed by design: canonicalising would itself trigger the mount.
fn automounted(path: &Path) -> bool {
    // /home is where users live on Linux, so the macOS points apply there only.
    #[cfg(target_os = "macos")]
    const MOUNTS: &[&[&str]] = &[
        &["net"],
        &["home"],
        &["network"],
        &["system", "volumes", "data", "net"],
        &["system", "volumes", "data", "home"],
        &["system", "volumes", "data", "network"],
        &["private", "var", "automount"],
    ];
    #[cfg(not(target_os = "macos"))]
    const MOUNTS: &[&[&str]] = &[&["net"]];
    let names: Vec<String> = path
        .components()
        .skip(1)
        .map(|c| c.as_os_str().to_string_lossy().to_lowercase())
        .collect();
    MOUNTS.iter().any(|m| names.len() >= m.len() && m.iter().zip(&names).all(|(a, b)| a == b))
}

/// The file a Markdown image source names, or `None` when it names
/// anything else (the web, another scheme, a remote host, a `..` path).
/// A `?query` or `#fragment` is not stripped: it stays part of the name.
pub fn resolve(src: &str, cwd: &Path) -> Option<PathBuf> {
    let src = src.trim();
    let src = src.strip_prefix('<').and_then(|s| s.strip_suffix('>')).unwrap_or(src);
    // On Windows `C:\x.png` is a path, not a URL with the scheme `C`.
    let url = scheme(src).filter(|_| !(cfg!(windows) && starts_with_drive(src)));
    let path = if let Some(s) = url {
        if !s.eq_ignore_ascii_case("file") {
            return None;
        }
        let rest = src.get(s.len() + 1..)?.strip_prefix("//")?;
        let (host, path) = match rest.find('/') {
            Some(i) => rest.split_at(i),
            None => (rest, ""),
        };
        if !(host.is_empty() || host.eq_ignore_ascii_case("localhost")) {
            return None;
        }
        let path = decode(path)?;
        // `file:///C:/x.png`: the drive follows the URL's own `/`.
        match path.strip_prefix('/').filter(|p| cfg!(windows) && starts_with_drive(p)) {
            Some(p) => PathBuf::from(p),
            None => PathBuf::from(path),
        }
    } else {
        cwd.join(decode(src)?)
    };
    if !path.is_absolute() {
        return None;
    }
    let mut comps = path.components();
    if comps.any(|c| c == Component::ParentDir) {
        return None;
    }
    if automounted(&path) || !on_a_drive(&path) {
        return None;
    }
    Some(path)
}

/// `C:\..` or `C:/..`: a Windows drive letter and the root after it.
#[cfg_attr(not(windows), allow(dead_code))]
fn starts_with_drive(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && matches!(b[2], b'\\' | b'/')
}

/// Windows: the path starts with a drive letter (`C:\`). A network share
/// (`\\host\share`, `//host/share`, `\\?\UNC\..`) is refused, because opening
/// it connects to that host and offers it the user's Windows sign-in; so
/// is a device (`\\.\pipe\..`) and a `\\?\` path, in which `..` is not
/// read as the folder above. A network drive mapped to a letter still
/// counts as a drive.
#[cfg(windows)]
fn on_a_drive(path: &Path) -> bool {
    matches!(path.components().next(), Some(Component::Prefix(p)) if matches!(p.kind(), std::path::Prefix::Disk(_)))
}

#[cfg(not(windows))]
fn on_a_drive(_: &Path) -> bool {
    true
}

/// The source of every `![..](..)` and `<img src=..>` in the Markdown.
pub fn image_srcs(markdown: &str) -> Vec<String> {
    let mut found: Vec<(usize, String)> = Vec::new();
    let mut at = 0;
    while let Some(i) = markdown[at..].find("![") {
        let start = at + i + 2;
        at = start;
        let Some(j) = markdown[start..].find("](") else { break };
        let dest = &markdown[start + j + 2..];
        if let Some(src) = destination(dest) {
            found.push((start, src));
        }
    }
    let lower = markdown.to_ascii_lowercase();
    let mut at = 0;
    while let Some(i) = lower[at..].find("<img") {
        let start = at + i + 4;
        at = start;
        if !lower[start..].starts_with(|c: char| c.is_ascii_whitespace()) {
            continue;
        }
        let end = lower[start..].find('>').map_or(lower.len(), |e| start + e);
        let tag = &lower[start..end];
        let Some(k) = tag.find("src") else { continue };
        let rest = markdown[start + k + 3..end].trim_start();
        let Some(rest) = rest.strip_prefix('=') else { continue };
        let rest = rest.trim_start();
        if let Some(q) = rest.chars().next().filter(|c| *c == '"' || *c == '\'') {
            if let Some(e) = rest[1..].find(q) {
                found.push((start, rest[1..1 + e].to_string()));
            }
        } else {
            let e = rest.find(|c: char| c.is_ascii_whitespace() || c == '/').unwrap_or(rest.len());
            found.push((start, rest[..e].to_string()));
        }
    }
    found.sort_by_key(|(i, _)| *i);
    found.into_iter().map(|(_, s)| s).filter(|s| !s.is_empty()).collect()
}

/// The destination of a Markdown link, from just after `](`.
fn destination(s: &str) -> Option<String> {
    let s = s.trim_start();
    if let Some(rest) = s.strip_prefix('<') {
        return rest.find('>').map(|e| rest[..e].to_string());
    }
    let mut depth = 0usize;
    for (i, c) in s.char_indices() {
        match c {
            '(' => depth += 1,
            ')' if depth == 0 => return Some(s[..i].to_string()),
            ')' => depth -= 1,
            c if c.is_whitespace() => return Some(s[..i].to_string()),
            _ => {}
        }
    }
    None
}

/// The files the replies sent so far name. Nothing else is served.
#[derive(Default)]
pub struct Allowed(HashSet<PathBuf>);

impl Allowed {
    pub fn add_reply(&mut self, r: &Reply) {
        let cwd = Path::new(&r.cwd);
        for src in image_srcs(&r.text) {
            if let Some(p) = resolve(&src, cwd) {
                self.0.insert(p);
            }
        }
    }

    pub fn contains(&self, p: &Path) -> bool {
        self.0.contains(p)
    }
}

fn sniff(head: &[u8]) -> Option<&'static str> {
    if head.starts_with(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]) {
        Some("image/png")
    } else if head.starts_with(&[0xff, 0xd8, 0xff]) {
        Some("image/jpeg")
    } else if head.starts_with(b"GIF87a") || head.starts_with(b"GIF89a") {
        Some("image/gif")
    } else if head.len() >= 12 && &head[..4] == b"RIFF" && &head[8..12] == b"WEBP" {
        Some("image/webp")
    } else {
        None
    }
}

/// The file's bytes and its image type, judged by its first bytes.
pub fn load(path: &Path) -> Result<(Vec<u8>, &'static str), ImageError> {
    // Non-blocking, so a FIFO cannot hang the open; then fstat the open fd.
    let mut open = std::fs::OpenOptions::new();
    open.read(true);
    #[cfg(unix)]
    open.custom_flags(libc::O_NONBLOCK | libc::O_NOCTTY);
    let mut file = open.open(path).map_err(|_| ImageError::NotFound)?;
    let meta = file.metadata().map_err(|_| ImageError::NotFound)?;
    if !meta.is_file() {
        return Err(ImageError::NotFound);
    }
    if meta.len() > MAX_BYTES {
        return Err(ImageError::TooBig);
    }
    // Read one byte more than the limit, in case the file grew since the check.
    let mut bytes = Vec::with_capacity(meta.len() as usize);
    (&mut file).take(MAX_BYTES + 1).read_to_end(&mut bytes).map_err(|_| ImageError::NotFound)?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(ImageError::TooBig);
    }
    let mime = sniff(&bytes).ok_or(ImageError::NotImage)?;
    Ok((bytes, mime))
}

/// The `mdimg://localhost/<src>?cwd=<cwd>` handler: 404 for anything not
/// named by a reply, missing, or not an image; 413 for a file over 10 MB.
pub fn respond(allowed: &std::sync::Mutex<Allowed>, uri: &tauri::http::Uri) -> tauri::http::Response<Vec<u8>> {
    let reply = |status: u16, mime: &str, body: Vec<u8>| {
        tauri::http::Response::builder()
            .status(status)
            .header("Content-Type", mime)
            .header("Cache-Control", "no-store")
            .header("X-Content-Type-Options", "nosniff")
            .body(body)
            .unwrap()
    };
    let none = || reply(404, "text/plain", Vec::new());
    // The page encoded the source once; `resolve` decodes the Markdown's own
    // percent-encoding as well.
    let Some(src) = decode(uri.path().strip_prefix('/').unwrap_or(uri.path())) else { return none() };
    let cwd = uri
        .query()
        .and_then(|q| q.split('&').find_map(|kv| kv.strip_prefix("cwd=")))
        .and_then(decode);
    let Some(cwd) = cwd else { return none() };
    let Some(path) = resolve(&src, Path::new(&cwd)) else { return none() };
    // The lock is held for the check only, never while the file is read.
    let named = allowed.lock().map(|a| a.contains(&path)).unwrap_or(false);
    if !named {
        return none();
    }
    match load(&path) {
        Ok((bytes, mime)) => reply(200, mime, bytes),
        Err(ImageError::TooBig) => reply(413, "text/plain", Vec::new()),
        Err(_) => none(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn r(src: &str) -> Option<PathBuf> {
        resolve(src, Path::new("/w"))
    }
    fn p(s: &str) -> Option<PathBuf> {
        Some(PathBuf::from(s))
    }

    // Unix paths; Windows paths are not handled yet.
    #[cfg(unix)]
    #[test]
    fn resolves_plain_paths() {
        assert_eq!(r("shot.png"), p("/w/shot.png"));
        assert_eq!(r("/a/b.png"), p("/a/b.png"));
        assert_eq!(r("file:///a/b.png"), p("/a/b.png"));
        assert_eq!(r("file://localhost/a/b.png"), p("/a/b.png"));
        assert_eq!(r("a..b.png"), p("/w/a..b.png"));
    }

    #[test]
    fn refuses_parent_and_web() {
        assert_eq!(r("../x.png"), None);
        assert_eq!(r("a/../../x.png"), None);
        assert_eq!(r("%2e%2e/x.png"), None);
        assert_eq!(r("a/%2E%2E/x.png"), None);
        assert_eq!(r("https://e/x.png"), None);
        assert_eq!(r("http://e/x.png"), None);
        assert_eq!(r("data:image/png;base64,AAAA"), None);
    }

    // Unix paths; Windows paths are not handled yet.
    #[cfg(unix)]
    #[test]
    fn refuses_remote_file_hosts_and_automounts() {
        assert_eq!(r("file://evil.host/x.png"), None);
        assert_eq!(r("/net/host/x.png"), None);
        assert_eq!(r("/net"), None);
        assert_eq!(r("file:///net/host/x.png"), None);
        assert_eq!(resolve("x.png", Path::new("/net/h")), None);
        assert_eq!(r("/NET/h/x.png"), None);
        assert_eq!(r("/Users/u/net/x.png"), p("/Users/u/net/x.png"));
        assert_eq!(r("/netx/x.png"), p("/netx/x.png"));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn refuses_macos_automounts() {
        assert_eq!(r("/network/x.png"), None);
        assert_eq!(r("/Network/Servers/h/x.png"), None);
        assert_eq!(r("/System/Volumes/Data/net/h/x.png"), None);
        assert_eq!(r("/home/u/x.png"), None);
        assert_eq!(r("/private/var/automount/x.png"), None);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn allows_linux_homes() {
        assert_eq!(r("/home/u/x.png"), p("/home/u/x.png"));
    }

    // Unix paths; Windows paths are not handled yet.
    #[cfg(unix)]
    #[test]
    fn resolves_encoded_and_bracketed_paths() {
        assert_eq!(r("my%20shot.png"), p("/w/my shot.png"));
        assert_eq!(r("<my shot.png>"), p("/w/my shot.png"));
        assert_eq!(r("file:///a/my%20shot.png"), p("/a/my shot.png"));
    }

    #[test]
    fn finds_image_srcs() {
        assert_eq!(
            image_srcs("![a](x.png) text <img src=\"y.gif\"> [link](z.png)"),
            vec!["x.png", "y.gif"]
        );
        assert_eq!(
            image_srcs("![a](<my shot.png>) ![b](c.png \"t\") <IMG alt='q' src='d.webp'/>"),
            vec!["my shot.png", "c.png", "d.webp"]
        );
    }

    fn reply(text: &str) -> Reply {
        Reply { id: "1".into(), text: text.into(), cwd: "/w".into(), agent: "claude" }
    }

    // Unix paths; Windows paths are not handled yet.
    #[cfg(unix)]
    #[test]
    fn allowed_only_named() {
        let mut a = Allowed::default();
        a.add_reply(&reply("![a](x.png) ![b](my%20s.png)"));
        assert!(a.contains(Path::new("/w/x.png")));
        assert!(a.contains(Path::new("/w/my s.png")));
        assert!(!a.contains(Path::new("/w/y.png")));
    }

    const PNG: &[u8] = &[
        0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 0x0d, 0x49, 0x48, 0x44, 0x52,
    ];

    fn file(dir: &tempfile::TempDir, name: &str, bytes: &[u8]) -> PathBuf {
        let path = dir.path().join(name);
        std::fs::File::create(&path).unwrap().write_all(bytes).unwrap();
        path
    }

    #[test]
    fn load_checks_bytes() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(load(&file(&d, "t.png", b"hello there, not an image")), Err(ImageError::NotImage));
        assert_eq!(load(&file(&d, "ok.png", PNG)).unwrap().1, "image/png");
        assert_eq!(load(&file(&d, "a.bin", &[0xff, 0xd8, 0xff, 0xe0, 0])).unwrap().1, "image/jpeg");
        assert_eq!(load(&file(&d, "a.gif", b"GIF89a....")).unwrap().1, "image/gif");
        assert_eq!(load(&file(&d, "a.webp", b"RIFF\0\0\0\0WEBPVP8 ")).unwrap().1, "image/webp");
        assert_eq!(load(&file(&d, "r.png", b"RIFF\0\0\0\0WAVEfmt ")), Err(ImageError::NotImage));
        assert_eq!(load(&d.path().join("none.png")), Err(ImageError::NotFound));
        let mut big = PNG.to_vec();
        big.resize(11 * 1024 * 1024, 0);
        assert_eq!(load(&file(&d, "big.png", &big)), Err(ImageError::TooBig));
    }

    #[cfg(unix)]
    #[test]
    fn load_does_not_hang_on_a_fifo() {
        let d = tempfile::tempdir().unwrap();
        let fifo = d.path().join("pipe.png");
        let c = std::ffi::CString::new(fifo.to_str().unwrap()).unwrap();
        assert_eq!(unsafe { libc::mkfifo(c.as_ptr(), 0o600) }, 0);
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || tx.send(load(&fifo)).ok());
        let got = rx.recv_timeout(std::time::Duration::from_secs(2)).expect("load hung on a FIFO");
        assert!(matches!(got, Err(ImageError::NotImage | ImageError::NotFound)));
    }

    #[test]
    fn handler_serves_named_images_only() {
        let d = tempfile::tempdir().unwrap();
        file(&d, "my shot.png", PNG);
        file(&d, "other.png", PNG);
        let cwd = d.path().to_str().unwrap().to_string();
        let mut a = Allowed::default();
        a.add_reply(&Reply { id: "1".into(), text: "![s](my%20shot.png)".into(), cwd: cwd.clone(), agent: "claude" });
        let a = std::sync::Mutex::new(a);
        let url = |src: &str| -> tauri::http::Uri {
            let enc = |s: &str| percent_encoding::utf8_percent_encode(s, percent_encoding::NON_ALPHANUMERIC).to_string();
            format!("mdimg://localhost/{}?cwd={}", enc(src), enc(&cwd)).parse().unwrap()
        };
        let ok = respond(&a, &url("my%20shot.png"));
        assert_eq!(ok.status(), 200);
        assert_eq!(ok.headers()["content-type"], "image/png");
        assert_eq!(ok.headers()["cache-control"], "no-store");
        assert_eq!(ok.headers()["x-content-type-options"], "nosniff");
        assert_eq!(respond(&a, &url("other.png")).status(), 404);
        assert_eq!(respond(&a, &url("../x.png")).status(), 404);
    }

    #[cfg(windows)]
    #[test]
    fn windows_refuses_shares_and_devices() {
        let w = Path::new(r"C:\w");
        assert_eq!(resolve("shot.png", w), Some(PathBuf::from(r"C:\w\shot.png")));
        for src in [
            r"\\host\share\x.png",
            "//host/share/x.png",
            "%5C%5Chost%5Cshare%5Cx.png",
            "file:////host/share/x.png",
            r"\\?\UNC\host\share\x.png",
            r"\\?\C:\w\..\x.png",
            r"\\.\pipe\x",
        ] {
            assert_eq!(resolve(src, w), None, "{src}");
        }
        assert_eq!(resolve("x.png", Path::new(r"\\host\share")), None, "a share as the folder");
    }

    #[cfg(windows)]
    #[test]
    fn windows_reads_drive_paths() {
        let w = Path::new(r"C:\w");
        let shot = Some(PathBuf::from(r"D:\pics\my shot.png"));
        assert_eq!(resolve(r"D:\pics\my shot.png", w), shot);
        assert_eq!(resolve("D:/pics/my shot.png", w), shot);
        assert_eq!(resolve(r"<D:\pics\my shot.png>", w), shot);
        assert_eq!(resolve("D:/pics/my%20shot.png", w), shot);
        assert_eq!(resolve("file:///D:/pics/my%20shot.png", w), shot);
        assert_eq!(resolve("file://localhost/D:/pics/my%20shot.png", w), shot);
        assert_eq!(resolve(r"sub\x.png", w), Some(PathBuf::from(r"C:\w\sub\x.png")));
        assert_eq!(resolve(r"D:\pics\..\secret.png", w), None);
        assert_eq!(resolve("file://host/D:/x.png", w), None);
        assert_eq!(resolve("D:x.png", w), None, "a drive with no root");
        assert_eq!(resolve("https://e.x/p.png", w), None);
        // A path named in a reply is served when asked for in either spelling.
        let mut a = Allowed::default();
        a.0.insert(resolve(r"D:\pics\my shot.png", w).unwrap());
        assert!(a.contains(&resolve("file:///D:/pics/my%20shot.png", w).unwrap()));
    }
}
