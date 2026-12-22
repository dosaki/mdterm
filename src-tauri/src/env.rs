//! The environment a tab's shell starts with.

/// The inherited environment without Claude's own variables or another
/// terminal's, plus the terminal type and name, a UTF-8 locale when none
/// was inherited, plus `extra` (which wins over what was inherited).
pub fn shell_env(base: Vec<(String, String)>, extra: &[(String, String)]) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = base
        .into_iter()
        .filter(|(k, _)| !is_claude_session_var(k) && !is_other_terminals_var(k))
        .collect();
    // An app started from Finder gets no locale, and bash and fish then run
    // in the C locale, which garbles anything but ASCII.
    let has_locale = out.iter().any(|(k, v)| matches!(k.as_str(), "LANG" | "LC_ALL" | "LC_CTYPE") && !v.is_empty());
    let mut set = |k: &str, v: &str| {
        out.retain(|(name, _)| name != k);
        out.push((k.to_string(), v.to_string()));
    };
    set("TERM", "xterm-256color");
    set("COLORTERM", "truecolor");
    set("TERM_PROGRAM", "mdterm");
    if !has_locale {
        set("LANG", "en_US.UTF-8");
    }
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

/// What the terminal mdterm was started from says about itself, and an
/// earlier mdterm's own variables. Terminal's `TERM_SESSION_ID` (with its
/// `TERM_PROGRAM`) makes macOS's `/etc/zshrc_Apple_Terminal` keep session
/// history for a terminal that isn't there.
fn is_other_terminals_var(name: &str) -> bool {
    matches!(name, "TERM_PROGRAM" | "TERM_PROGRAM_VERSION" | "TERM_SESSION_ID") || name.starts_with("MDTERM_")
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
                pair("LANG", "en_US.UTF-8"),
                pair("PATH", "/bin"),
                pair("TERM", "xterm-256color"),
                pair("TERM_PROGRAM", "mdterm"),
            ]
        );
    }

    fn get<'a>(out: &'a [(String, String)], k: &str) -> Option<&'a str> {
        out.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str())
    }

    #[test]
    fn a_utf8_locale_when_none_is_inherited() {
        let out = shell_env(vec![pair("PATH", "/bin")], &[]);
        assert_eq!(get(&out, "LANG"), Some("en_US.UTF-8"));
        for k in ["LANG", "LC_ALL", "LC_CTYPE"] {
            let out = shell_env(vec![pair(k, "de_DE.UTF-8")], &[]);
            assert_eq!(get(&out, k), Some("de_DE.UTF-8"), "{k}");
            if k != "LANG" {
                assert_eq!(get(&out, "LANG"), None, "{k}");
            }
        }
    }

    #[test]
    fn names_itself_and_drops_another_terminals_session() {
        let base = vec![
            pair("TERM_PROGRAM", "Apple_Terminal"),
            pair("TERM_PROGRAM_VERSION", "455"),
            pair("TERM_SESSION_ID", "w0t0p0:ABC"),
            pair("MDTERM_ZDOTDIR", "/old"),
            pair("MDTERM_RENDER_CLAUDE", "1"),
            pair("PATH", "/bin"),
        ];
        let out = shell_env(base, &[pair("MDTERM_RENDER_CLAUDE", "0")]);
        assert_eq!(get(&out, "TERM_PROGRAM"), Some("mdterm"));
        assert_eq!(get(&out, "TERM_PROGRAM_VERSION"), None);
        assert_eq!(get(&out, "TERM_SESSION_ID"), None);
        assert_eq!(get(&out, "MDTERM_ZDOTDIR"), None);
        assert_eq!(get(&out, "MDTERM_RENDER_CLAUDE"), Some("0"));
        assert_eq!(get(&out, "PATH"), Some("/bin"));
    }

    #[test]
    fn extra_wins() {
        let out = shell_env(vec![pair("PATH", "/bin")], &[pair("PATH", "/shim:/bin")]);
        let paths: Vec<_> = out.iter().filter(|(k, _)| k == "PATH").collect();
        assert_eq!(paths, vec![&pair("PATH", "/shim:/bin")]);
    }
}
