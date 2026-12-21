//! The environment a tab's shell starts with.

/// The inherited environment without Claude's own variables, plus the
/// terminal type, plus `extra` (which wins over what was inherited).
pub fn shell_env(base: Vec<(String, String)>, extra: &[(String, String)]) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = base
        .into_iter()
        .filter(|(k, _)| !is_claude_session_var(k))
        .collect();
    let mut set = |k: &str, v: &str| {
        out.retain(|(name, _)| name != k);
        out.push((k.to_string(), v.to_string()));
    };
    set("TERM", "xterm-256color");
    set("COLORTERM", "truecolor");
    for (k, v) in extra {
        set(k, v);
    }
    out
}

/// The variables a running Claude Code session leaves in its children's
/// environment; a shell that inherited them would think it is inside one.
fn is_claude_session_var(name: &str) -> bool {
    matches!(name, "CLAUDECODE" | "CLAUDE_PID" | "CLAUDE_EFFORT") || name.starts_with("CLAUDE_CODE_")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pair(k: &str, v: &str) -> (String, String) {
        (k.to_string(), v.to_string())
    }

    #[test]
    fn removes_claude_vars() {
        let base = vec![
            pair("CLAUDECODE", "1"),
            pair("CLAUDE_PID", "42"),
            pair("CLAUDE_EFFORT", "high"),
            pair("CLAUDE_CODE_ENTRYPOINT", "cli"),
            pair("CLAUDE_CONFIG_DIR", "/c"),
            pair("PATH", "/bin"),
        ];
        let mut out = shell_env(base, &[]);
        out.sort();
        assert_eq!(
            out,
            vec![
                pair("CLAUDE_CONFIG_DIR", "/c"),
                pair("COLORTERM", "truecolor"),
                pair("PATH", "/bin"),
                pair("TERM", "xterm-256color"),
            ]
        );
    }

    #[test]
    fn extra_wins() {
        let out = shell_env(vec![pair("PATH", "/bin")], &[pair("PATH", "/shim:/bin")]);
        let paths: Vec<_> = out.iter().filter(|(k, _)| k == "PATH").collect();
        assert_eq!(paths, vec![&pair("PATH", "/shim:/bin")]);
    }
}
