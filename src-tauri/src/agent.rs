//! Is this process Claude, and where are its transcripts.

// Used by the agent loop (Task 9).
#![allow(dead_code)]

use std::path::{Path, PathBuf};

use crate::procinfo::ProcInfo;

fn base(s: &str) -> &str {
    s.rsplit('/').next().unwrap_or(s)
}

/// Claude's native binary (`claude`, or a version file such as `2.1.332` under
/// `.../claude/versions/`), or node running `@anthropic-ai/claude-code`.
pub fn is_claude(p: &ProcInfo) -> bool {
    let a0 = p.argv.first().map(String::as_str).unwrap_or("");
    if base(a0).trim_start_matches('-') == "claude" {
        return true;
    }
    let path = p.path.to_string_lossy();
    if path.contains("/claude/versions/") {
        return true;
    }
    if base(a0) == "node" || base(&path) == "node" {
        // The script is the first non-flag argument; it must sit inside the package,
        // so `npm install -g @anthropic-ai/claude-code` and `npx ...` do not count.
        let script = p.argv.iter().skip(1).find(|a| !a.starts_with('-'));
        return script.is_some_and(|a| a.contains("node_modules/@anthropic-ai/claude-code/"));
    }
    false
}

/// `$CLAUDE_CONFIG_DIR/projects` from the process's own environment, else `home/.claude/projects`.
pub fn projects_dir(p: &ProcInfo, home: &Path) -> PathBuf {
    match p.env.iter().find(|(k, v)| k == "CLAUDE_CONFIG_DIR" && !v.is_empty()) {
        Some((_, v)) => PathBuf::from(v).join("projects"),
        None => home.join(".claude").join("projects"),
    }
}

/// The folder name Claude gives a working directory: every character that is not `[A-Za-z0-9]` becomes `-`.
pub fn slug(cwd: &Path) -> String {
    cwd.to_string_lossy().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::SystemTime;

    fn info(path: &str, argv: &[&str], env: &[(&str, &str)]) -> ProcInfo {
        ProcInfo {
            pid: 1,
            path: path.into(),
            argv: argv.iter().map(|s| s.to_string()).collect(),
            env: env.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(),
            cwd: None,
            start: SystemTime::now(),
        }
    }

    #[test]
    fn is_claude_recognises_the_binary_and_node() {
        assert!(is_claude(&info("/x/claude", &["claude"], &[])));
        assert!(is_claude(&info("/opt/homebrew/bin/claude", &["/opt/homebrew/bin/claude"], &[])));
        assert!(is_claude(&info("/Users/u/.local/share/claude/versions/2.1.332", &["2.1.332"], &[])));
        assert!(is_claude(&info(
            "/usr/local/bin/node",
            &["node", "--no-warnings", "/usr/local/lib/node_modules/@anthropic-ai/claude-code/cli.js"],
            &[]
        )));
        let node = "/usr/local/bin/node";
        let npm = "/usr/local/lib/node_modules/npm/bin/npm-cli.js";
        assert!(!is_claude(&info(node, &["node", npm, "install", "-g", "@anthropic-ai/claude-code"], &[])));
        assert!(!is_claude(&info(node, &["node", npm, "update", "@anthropic-ai/claude-code"], &[])));
        assert!(!is_claude(&info(node, &["node", "/x/npx-cli.js", "@anthropic-ai/claude-code"], &[])));
        assert!(!is_claude(&info("/bin/zsh", &["zsh"], &[])));
        assert!(!is_claude(&info("/usr/bin/vim", &["vim"], &[])));
        assert!(!is_claude(&info("/usr/local/bin/node", &["node", "server.js"], &[])));
    }

    #[test]
    fn projects_dir_follows_claude_config_dir() {
        let h = Path::new("/h");
        let with = info("/x", &["claude"], &[("CLAUDE_CONFIG_DIR", "/h/.claude-max")]);
        assert_eq!(projects_dir(&with, h), PathBuf::from("/h/.claude-max/projects"));
        let without = info("/x", &["claude"], &[]);
        assert_eq!(projects_dir(&without, h), PathBuf::from("/h/.claude/projects"));
    }

    #[test]
    fn slug_replaces_every_non_alphanumeric() {
        assert_eq!(slug(Path::new("/Users/u/dev/my proj.v2")), "-Users-u-dev-my-proj-v2");
    }
}
