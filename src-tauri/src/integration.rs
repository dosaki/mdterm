//! Starting every `claude` in its default mode (`--settings '{"tui":"default"}'`).
//!
//! zsh gets a `ZDOTDIR` of our own whose files run the user's files and then
//! define a `claude` function; this beats a PATH shim, because the user's
//! `.zshrc` often puts its own directories first, and aliases that expand to
//! `claude` still reach the function. Other shells get a `claude` shim first
//! on `PATH`. PowerShell (Windows) runs `powershell_script` after the user's
//! profile, which defines a `claude` function (and a `prompt` that keeps
//! the tab's folder up to date).

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

pub struct Integration {
    pub zdotdir: PathBuf,
    pub shim_dir: PathBuf,
    /// `{"tui":"default"}`, for PowerShell's `claude --settings <file>`.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub claude_settings: PathBuf,
}

/// One of our zsh files: runs `head`, then the user's file of the same name
/// from the user's own ZDOTDIR (or `$HOME`), then `middle`, then points
/// ZDOTDIR back at ours and runs `tail`. Every variable that may be unset
/// uses the `${VAR-}` form, so a user's `setopt nounset` cannot break us.
fn zsh_file(name: &str, head: &str, middle: &str, tail: &str) -> String {
    format!(
        "{head}\
         ZDOTDIR=\"${{MDTERM_USER_ZDOTDIR:-$HOME}}\"\n\
         [[ -f \"$ZDOTDIR/{name}\" ]] && source \"$ZDOTDIR/{name}\"\n\
         MDTERM_USER_ZDOTDIR=\"$ZDOTDIR\"\n\
         {middle}\
         ZDOTDIR=\"$MDTERM_ZDOTDIR\"\n\
         {tail}"
    )
}

/// `/etc/zshrc` runs before our `.zshrc` and derives HISTFILE from our
/// ZDOTDIR: point it at the user's.
const ZSHRC_HEAD: &str = "\
[[ \"${HISTFILE-}\" == \"$MDTERM_ZDOTDIR/.zsh_history\" ]] && HISTFILE=\"${MDTERM_USER_ZDOTDIR:-$HOME}/.zsh_history\"\n";

/// Defines our `claude`, unless it is defined already (our `.zshrc` sourced
/// twice). A `claude` function from the user's files is kept as
/// `_mdterm_user_claude` (`functions -c` needs zsh 5.8) and ours calls it.
const ZSHRC_MIDDLE: &str = "\
if [[ \"${MDTERM_RENDER_CLAUDE-}\" == 1 && \"${functions[claude]-}\" != *'\"tui\"'* ]]; then\n\
  if (( ${+functions[claude]} )); then\n\
    functions -c claude _mdterm_user_claude 2>/dev/null || eval \"_mdterm_user_claude() { ${functions[claude]} }\"\n\
    function claude { _mdterm_user_claude --settings '{\"tui\":\"default\"}' \"$@\" }\n\
  else\n\
    function claude { command claude --settings '{\"tui\":\"default\"}' \"$@\" }\n\
  fi\n\
fi\n";

const ZLOGIN_TAIL: &str = "\
if [[ \"${MDTERM_USER_ZDOTDIR_SET-}\" == 1 || \"${MDTERM_USER_ZDOTDIR-}\" != \"$HOME\" ]]; then ZDOTDIR=\"$MDTERM_USER_ZDOTDIR\"; else unset ZDOTDIR; fi\n";

const SHIM: &str = "#!/bin/sh\n\
self=$(cd \"$(dirname \"$0\")\" && pwd)\n\
PATH=$(printf '%s' \"$PATH\" | tr ':' '\\n' | grep -vxF \"$self\" | paste -sd: -)\n\
exec claude --settings '{\"tui\":\"default\"}' \"$@\"\n";

/// PowerShell's `claude` passes these settings as a file, not as JSON:
/// Windows PowerShell (and PowerShell before 7.3) drops the double quotes
/// from an argument it gives a program.
const CLAUDE_SETTINGS: &str = "{\"tui\":\"default\"}\n";

/// Run after the user's profile: a `claude` function that adds
/// `--settings <file>`. A `claude` alias or function of the user's is kept
/// as `_mdterm_user_claude`, which ours calls (an alias would otherwise win
/// over any function). Without one, ours runs the first `claude` program on
/// PATH (`claude.exe`, npm's `claude.cmd`), else a `claude.ps1`.
#[cfg_attr(not(windows), allow(dead_code))]
fn powershell_script(settings: &Path) -> String {
    let s = settings.to_string_lossy().replace('\'', "''");
    format!(
        "\
if (Test-Path alias:claude) {{
  $mdtermTarget = (Get-Alias claude).Definition.Replace(\"'\", \"''\")
  Remove-Item alias:claude -Force
  Set-Item function:global:_mdterm_user_claude -Value ([scriptblock]::Create(\"& '$mdtermTarget' @args\"))
  Remove-Variable mdtermTarget
}} elseif (Test-Path function:claude) {{
  Set-Item function:global:_mdterm_user_claude -Value (Get-Item function:claude).ScriptBlock
}}
if (Test-Path function:_mdterm_user_claude) {{
  function global:claude {{ _mdterm_user_claude --settings '{s}' @args }}
}} else {{
  function global:claude {{
    $c = @(Get-Command claude -CommandType Application -ErrorAction SilentlyContinue) + @(Get-Command claude -CommandType ExternalScript -ErrorAction SilentlyContinue) | Select-Object -First 1
    if ($null -eq $c) {{ Write-Error 'claude: not found'; return }}
    & $c --settings '{s}' @args
  }}
}}
"
    )
}

/// Run after the user's profile: a `prompt` that runs the user's, then
/// moves PowerShell's working folder to its location, which is where the
/// tab reads its folder from. (`cd` alone changes only the location.)
#[cfg_attr(not(windows), allow(dead_code))]
const POWERSHELL_FOLDER: &str = "\
$global:_mdterm_prompt = $function:prompt
function global:prompt {
  $p = & $global:_mdterm_prompt
  if ($PWD.Provider.Name -eq 'FileSystem') { try { [Environment]::CurrentDirectory = $PWD.ProviderPath } catch {} }
  $p
}
";

/// PowerShell's arguments after `-NoLogo`: stay open after running
/// `POWERSHELL_FOLDER`, and `powershell_script` with Claude's `settings`
/// when Claude's replies are shown. An encoded command needs no quoting
/// and, unlike a script file, is allowed by every execution policy.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn powershell_args(settings: Option<&Path>) -> Vec<String> {
    let mut script = POWERSHELL_FOLDER.to_string();
    if let Some(s) = settings {
        script.push_str(&powershell_script(s));
    }
    vec!["-NoExit".into(), "-EncodedCommand".into(), encode_powershell(&script)]
}

/// `-EncodedCommand`'s form: the script as UTF-16LE, in base64.
#[cfg_attr(not(windows), allow(dead_code))]
fn encode_powershell(script: &str) -> String {
    use base64::Engine;
    let bytes: Vec<u8> = script.encode_utf16().flat_map(u16::to_le_bytes).collect();
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

fn write_atomic(path: &Path, content: &str, mode: u32) -> io::Result<()> {
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, content)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&tmp, fs::Permissions::from_mode(mode))?;
    }
    #[cfg(not(unix))]
    let _ = mode;
    fs::rename(&tmp, path)
}

/// (Re)writes the files under `<data_dir>/shell/`: `zdotdir/`, `bin/` and
/// `claude-settings.json`.
pub fn install(data_dir: &Path) -> io::Result<Integration> {
    let zdotdir = data_dir.join("shell").join("zdotdir");
    let shim_dir = data_dir.join("shell").join("bin");
    fs::create_dir_all(&zdotdir)?;
    fs::create_dir_all(&shim_dir)?;
    write_atomic(&zdotdir.join(".zshenv"), &zsh_file(".zshenv", "", "", ""), 0o644)?;
    write_atomic(&zdotdir.join(".zprofile"), &zsh_file(".zprofile", "", "", ""), 0o644)?;
    write_atomic(&zdotdir.join(".zshrc"), &zsh_file(".zshrc", ZSHRC_HEAD, ZSHRC_MIDDLE, ""), 0o644)?;
    write_atomic(&zdotdir.join(".zlogin"), &zsh_file(".zlogin", "", "", ZLOGIN_TAIL), 0o644)?;
    write_atomic(&shim_dir.join("claude"), SHIM, 0o755)?;
    let claude_settings = data_dir.join("shell").join("claude-settings.json");
    write_atomic(&claude_settings, CLAUDE_SETTINGS, 0o644)?;
    Ok(Integration { zdotdir, shim_dir, claude_settings })
}

/// The extra variables for a tab's shell (they win over the inherited ones).
pub fn extra_env(
    i: &Integration,
    shell: &Path,
    render_claude: bool,
    inherited: &[(String, String)],
) -> Vec<(String, String)> {
    let pair = |k: &str, v: String| (k.to_string(), v);
    if !render_claude {
        return vec![pair("MDTERM_RENDER_CLAUDE", "0".into())];
    }
    let mut out = vec![pair("MDTERM_RENDER_CLAUDE", "1".into())];
    // PowerShell gets its `claude` from `powershell_args` instead.
    if cfg!(windows) {
        return out;
    }
    let get = |k: &str| inherited.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone());
    if shell.file_name().is_some_and(|n| n == "zsh") {
        let z = i.zdotdir.to_string_lossy().into_owned();
        out.push(pair("ZDOTDIR", z.clone()));
        out.push(pair("MDTERM_ZDOTDIR", z));
        if let Some(user) = get("ZDOTDIR") {
            out.push(pair("MDTERM_USER_ZDOTDIR", user));
            out.push(pair("MDTERM_USER_ZDOTDIR_SET", "1".into()));
        }
    } else {
        let shim = i.shim_dir.to_string_lossy();
        let path = match get("PATH") {
            Some(p) if !p.is_empty() => format!("{shim}:{p}"),
            _ => shim.into_owned(),
        };
        out.push(pair("PATH", path));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::{Command, Stdio};

    fn pair(k: &str, v: &str) -> (String, String) {
        (k.to_string(), v.to_string())
    }

    fn fixture() -> (tempfile::TempDir, Integration) {
        let dir = tempfile::tempdir().unwrap();
        let i = install(dir.path()).unwrap();
        (dir, i)
    }

    // Windows gets no shim yet.
    #[cfg(unix)]
    #[test]
    fn zsh_gets_zdotdir() {
        let (_d, i) = fixture();
        let out = extra_env(&i, Path::new("/bin/zsh"), true, &[pair("PATH", "/bin")]);
        let z = i.zdotdir.to_string_lossy().into_owned();
        assert!(out.contains(&pair("ZDOTDIR", &z)));
        assert!(out.contains(&pair("MDTERM_ZDOTDIR", &z)));
        assert!(out.contains(&pair("MDTERM_RENDER_CLAUDE", "1")));
        assert!(!out.iter().any(|(k, _)| k == "MDTERM_USER_ZDOTDIR_SET"));
        let out = extra_env(&i, Path::new("/bin/zsh"), true, &[pair("ZDOTDIR", "/u")]);
        assert!(out.contains(&pair("MDTERM_USER_ZDOTDIR", "/u")));
        assert!(out.contains(&pair("MDTERM_USER_ZDOTDIR_SET", "1")));
    }

    // Windows gets no shim yet.
    #[cfg(unix)]
    #[test]
    fn bash_gets_shim_path() {
        let (_d, i) = fixture();
        let out = extra_env(&i, Path::new("/bin/bash"), true, &[pair("PATH", "/usr/bin")]);
        let path = &out.iter().find(|(k, _)| k == "PATH").unwrap().1;
        assert_eq!(path, &format!("{}:/usr/bin", i.shim_dir.display()));
        assert!(!out.iter().any(|(k, _)| k == "ZDOTDIR"));
    }

    #[test]
    fn off_changes_nothing() {
        let (_d, i) = fixture();
        for sh in ["/bin/zsh", "/bin/bash"] {
            let out = extra_env(&i, Path::new(sh), false, &[pair("PATH", "/bin")]);
            assert_eq!(out, vec![pair("MDTERM_RENDER_CLAUDE", "0")]);
        }
    }

    #[test]
    fn install_is_repeatable_and_shim_is_executable() {
        let (d, _i) = fixture();
        install(d.path()).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let m = fs::metadata(d.path().join("shell/bin/claude")).unwrap().permissions().mode();
            assert_eq!(m & 0o777, 0o755);
        }
    }

    fn have(cmd: &str) -> bool {
        Command::new("sh").args(["-c", &format!("command -v {cmd}")]).output().map(|o| o.status.success()).unwrap_or(false)
    }

    fn fake_claude(path: &Path) {
        fs::write(path, "#!/bin/sh\nprintf 'OUT:%s|%s\\n' \"$CLAUDE_CONFIG_DIR\" \"$*\"\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
        }
    }

    #[test]
    fn zsh_runs_user_files_then_wraps_claude() {
        if !have("zsh") {
            eprintln!("skipped: zsh is not installed");
            return;
        }
        let (_d, i) = fixture();
        let home = tempfile::tempdir().unwrap();
        let h = home.path();
        fs::create_dir(h.join("bin")).unwrap();
        fake_claude(&h.join("bin/claude"));
        fs::write(
            h.join(".zshenv"),
            "echo ENV:$ZDOTDIR >> \"$HOME/order\"\n",
        )
        .unwrap();
        fs::write(h.join(".zprofile"), "echo PROFILE >> \"$HOME/order\"\n").unwrap();
        fs::write(h.join(".zlogin"), "echo LOGIN >> \"$HOME/order\"\n").unwrap();
        fs::write(
            h.join(".zshrc"),
            "echo RC >> \"$HOME/order\"\nexport PATH=\"$HOME/bin:$PATH\"\nalias claude-x='CLAUDE_CONFIG_DIR=/cfg claude'\nalias claude='claude --model opus'\n",
        )
        .unwrap();
        let inherited = vec![pair("PATH", "/usr/bin:/bin")];
        let extra = extra_env(&i, Path::new("/bin/zsh"), true, &inherited);
        let mut cmd = Command::new("zsh");
        cmd.args(["-l", "-i", "-c", r#"claude a b; claude-x c; echo "Z=$ZDOTDIR.""#])
            .env_clear()
            .env("HOME", h)
            .env("PATH", "/usr/bin:/bin")
            .stdin(Stdio::null());
        for (k, v) in &extra {
            cmd.env(k, v);
        }
        let out = cmd.output().unwrap();
        let text = String::from_utf8_lossy(&out.stdout).into_owned();
        assert!(text.contains("OUT:|--settings {\"tui\":\"default\"} --model opus a b"), "{text}");
        assert!(text.contains("OUT:/cfg|--settings {\"tui\":\"default\"} --model opus c"), "{text}");
        assert!(text.contains("Z=."), "{text}");
        let order = fs::read_to_string(h.join("order")).unwrap();
        assert_eq!(order.lines().collect::<Vec<_>>(), vec!["ENV:", "PROFILE", "RC", "LOGIN"].iter().map(|l| if *l == "ENV:" { format!("ENV:{}", h.display()) } else { l.to_string() }).collect::<Vec<_>>(), "{order}");
    }

    #[test]
    fn zsh_keeps_a_claude_function_the_users_files_define() {
        if !have("zsh") {
            eprintln!("skipped: zsh is not installed");
            return;
        }
        let (_d, i) = fixture();
        let home = tempfile::tempdir().unwrap();
        let h = home.path();
        fs::create_dir(h.join("bin")).unwrap();
        fake_claude(&h.join("bin/claude"));
        fs::write(
            h.join(".zshrc"),
            "export PATH=\"$HOME/bin:$PATH\"\nclaude() { command claude --user \"$@\"; }\n",
        )
        .unwrap();
        let text = run_zsh(h, &i, "claude a");
        // The user's function puts its own options first, then ours: both come before the prompt.
        assert!(text.contains("OUT:|--user --settings {\"tui\":\"default\"} a"), "{text}");
    }

    fn run_zsh(home: &Path, i: &Integration, script: &str) -> String {
        let extra = extra_env(i, Path::new("/bin/zsh"), true, &[pair("PATH", "/usr/bin:/bin")]);
        let mut cmd = Command::new("zsh");
        cmd.args(["-l", "-i", "-c", script])
            .env_clear()
            .env("HOME", home)
            .env("PATH", "/usr/bin:/bin")
            .stdin(Stdio::null());
        for (k, v) in &extra {
            cmd.env(k, v);
        }
        String::from_utf8_lossy(&cmd.output().unwrap().stdout).into_owned()
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn zsh_history_stays_in_the_users_home() {
        let (_d, i) = fixture();
        let home = tempfile::tempdir().unwrap();
        let h = fs::canonicalize(home.path()).unwrap();
        let text = run_zsh(&h, &i, r#"echo "H=$HISTFILE.""#);
        assert!(text.contains(&format!("H={}/.zsh_history.", h.display())), "{text}");
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn zsh_started_from_terminal_keeps_no_session_of_terminals() {
        let (_d, i) = fixture();
        let home = tempfile::tempdir().unwrap();
        let h = fs::canonicalize(home.path()).unwrap();
        let inherited = vec![
            pair("HOME", &h.to_string_lossy()),
            pair("PATH", "/usr/bin:/bin"),
            pair("TERM_PROGRAM", "Apple_Terminal"),
            pair("TERM_SESSION_ID", "w0t0p0:5A3F1C2E-0000-4000-8000-000000000000"),
        ];
        let extra = extra_env(&i, Path::new("/bin/zsh"), true, &inherited);
        let mut cmd = Command::new("zsh");
        cmd.args(["-l", "-i", "-c", "echo ok"]).env_clear().stdin(Stdio::null());
        for (k, v) in crate::env::shell_env(inherited, &extra) {
            cmd.env(k, v);
        }
        let out = cmd.output().unwrap();
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(!err.contains("shlock"), "{err}");
        assert!(!i.zdotdir.join(".zsh_sessions").exists());
        assert!(!h.join(".zsh_sessions").exists());
    }

    #[test]
    fn zsh_keeps_a_zdotdir_the_users_files_set() {
        if !have("zsh") {
            eprintln!("skipped: zsh is not installed");
            return;
        }
        let (_d, i) = fixture();
        let home = tempfile::tempdir().unwrap();
        let h = home.path();
        let z = h.join(".config/zsh");
        fs::create_dir_all(&z).unwrap();
        fs::write(h.join(".zshenv"), "export ZDOTDIR=$HOME/.config/zsh\n").unwrap();
        for f in [".zshenv", ".zprofile", ".zshrc", ".zlogin"] {
            let mut body = fs::read_to_string(z.join(f)).unwrap_or_default();
            body.push_str(&format!("echo {f} >> \"$HOME/order\"\n"));
            fs::write(z.join(f), body).unwrap();
        }
        let text = run_zsh(h, &i, r#"echo "Z=$ZDOTDIR.""#);
        assert!(text.contains(&format!("Z={}.", z.display())), "{text}");
        let order = fs::read_to_string(h.join("order")).unwrap();
        assert_eq!(order.lines().collect::<Vec<_>>(), [".zprofile", ".zshrc", ".zlogin"], "{order}");
    }

    // Windows gets no shim yet.
    #[cfg(unix)]
    #[test]
    fn shim_removes_itself() {
        let (_d, i) = fixture();
        let other = tempfile::tempdir().unwrap();
        fake_claude(&other.path().join("claude"));
        let out = Command::new(i.shim_dir.join("claude"))
            .arg("x")
            .env_clear()
            .env("PATH", format!("{}:{}:/usr/bin:/bin", i.shim_dir.display(), other.path().display()))
            .output()
            .unwrap();
        assert_eq!(String::from_utf8_lossy(&out.stdout), "OUT:|--settings {\"tui\":\"default\"} x\n");
    }

    #[test]
    fn powershell_script_quotes_the_settings_path() {
        let script = powershell_script(Path::new(r"C:\Users\it's me\s.json"));
        assert!(script.contains(r"--settings 'C:\Users\it''s me\s.json' @args"));
        let (_dir, i) = fixture();
        assert_eq!(fs::read_to_string(&i.claude_settings).unwrap(), "{\"tui\":\"default\"}\n");
        // UTF-16LE: "a" is 0x61 0x00.
        assert_eq!(encode_powershell("a"), "YQA=");
    }

    /// The prompt moves PowerShell's working folder to its location, and
    /// gives the same text as the user's prompt, which still sees `$?`.
    #[cfg(windows)]
    #[test]
    fn powershell_prompt_moves_the_working_folder() {
        let dir = tempfile::tempdir().unwrap();
        let quoted = dir.path().to_string_lossy().replace('\'', "''");
        let script = format!(
            "function prompt {{ \"USER $? \" }}\n\
             Get-Item nope -ErrorAction SilentlyContinue\n\
             \"A=$(prompt)\"\n\
             {POWERSHELL_FOLDER}\n\
             Set-Location '{quoted}'\n\
             Get-Item nope -ErrorAction SilentlyContinue\n\
             \"B=$(prompt)\"\n\
             \"D=$([Environment]::CurrentDirectory)\"\n"
        );
        for shell in ["powershell.exe", "pwsh.exe"] {
            let Ok(out) = Command::new(shell)
                .args(["-NoLogo", "-NoProfile", "-NonInteractive", "-EncodedCommand", &encode_powershell(&script)])
                .output()
            else {
                continue;
            };
            let text = String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n");
            let line = |k: &str| text.lines().find_map(|l| l.strip_prefix(k)).unwrap_or_else(|| panic!("{shell}: no {k} in {text:?}, stderr {:?}", String::from_utf8_lossy(&out.stderr))).to_string();
            assert!(line("A=").starts_with("USER "), "{shell}: {text:?}");
            assert_eq!(line("B="), line("A="), "{shell}");
            assert_eq!(Path::new(&line("D=")).canonicalize().unwrap(), dir.path().canonicalize().unwrap(), "{shell}");
        }
    }

    /// Each PowerShell on the machine, with a `claude.cmd` on PATH that
    /// prints its arguments, and with a user's own `claude` function or alias.
    #[cfg(windows)]
    #[test]
    fn powershell_claude_gets_the_settings_file() {
        let (dir, i) = fixture();
        let bin = dir.path().join("fake");
        fs::create_dir_all(&bin).unwrap();
        fs::write(bin.join("claude.cmd"), "@echo off\r\necho ARGS %*\r\n").unwrap();
        let path = format!("{};{}", bin.display(), std::env::var("PATH").unwrap());
        let settings = i.claude_settings.to_string_lossy().into_owned();
        let shells: Vec<&str> = ["powershell.exe", "pwsh.exe"]
            .into_iter()
            .filter(|s| Command::new(s).args(["-NoProfile", "-Command", "exit 0"]).status().is_ok_and(|st| st.success()))
            .collect();
        assert!(!shells.is_empty(), "no PowerShell found");
        let cases = [
            ("", format!("ARGS --settings {settings} a \"b c\"")),
            ("function claude { \"USER $args\" }", format!("USER --settings {settings} a b c")),
            ("Set-Alias claude Write-Output", format!("--settings\n{settings}\na\nb c")),
        ];
        for shell in shells {
            for (prelude, want) in &cases {
                let script = format!("{prelude}\n{}\nclaude a 'b c'\n", powershell_script(&i.claude_settings));
                let out = Command::new(shell)
                    .args(["-NoLogo", "-NoProfile", "-NonInteractive", "-EncodedCommand", &encode_powershell(&script)])
                    .env("PATH", &path)
                    .output()
                    .unwrap();
                let text = String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n");
                assert!(text.contains(want.as_str()), "{shell} with {prelude:?}: {text:?}, stderr {:?}", String::from_utf8_lossy(&out.stderr));
            }
        }
    }
}
