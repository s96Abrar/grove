//! Port of Sources/Grove/PersistentTerminal.swift for Linux: the tmux server
//! that keeps terminals alive, the command that attaches to them, and screen
//! capture. Every tmux call uses the `grove` socket and the embedded config.
use crate::paths::write_private;
use std::collections::BTreeMap;
use std::env;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub const SERVER: &str = "grove";
/// The same file the Mac app bundles (single source of truth).
const EMBEDDED_CONFIG: &str = include_str!("../../../../Resources/tmux.conf");
/// Variables a parent multiplexer sets; a new pane must not inherit them.
const MULTIPLEXER_VARIABLES: [&str; 4] = ["STY", "TMUX", "TMUX_PANE", "TMUX_TMPDIR"];

/// How panes are run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Backend {
    /// tmux at this absolute path: sessions survive quitting Grove.
    Tmux(String),
    /// `GROVE_TMUX=none`: plain shells, which end when Grove quits.
    Disabled,
    /// tmux was requested but is not installed or not executable.
    Missing,
}

/// Chooses the backend from `GROVE_TMUX` and the search path.
pub fn backend() -> Backend {
    backend_for(env::var("GROVE_TMUX").ok().as_deref(), env::var("PATH").ok().as_deref())
}

pub fn backend_for(setting: Option<&str>, path: Option<&str>) -> Backend {
    if setting == Some("none") {
        return Backend::Disabled;
    }
    if let Some(explicit) = setting.filter(|value| value.starts_with('/')) {
        return if is_executable(Path::new(explicit)) {
            Backend::Tmux(explicit.to_string())
        } else {
            Backend::Missing
        };
    }
    let directories = path
        .unwrap_or("")
        .split(':')
        .filter(|dir| dir.starts_with('/'))
        .chain(["/usr/bin", "/usr/local/bin"]);
    for directory in directories {
        let candidate = Path::new(directory).join("tmux");
        if is_executable(&candidate) {
            return Backend::Tmux(candidate.to_string_lossy().into_owned());
        }
    }
    Backend::Missing
}

fn is_executable(path: &Path) -> bool {
    std::fs::metadata(path)
        .map(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
        .unwrap_or(false)
}

/// The tmux session name for a pane id (upper case).
pub fn session_name(pane_id: &str) -> String {
    format!("grove-{pane_id}")
}

/// Single-quotes a value for `/bin/sh`.
pub fn quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

/// Grove's environment for a new pane: multiplexer context removed, TERM set.
pub fn environment(source: &BTreeMap<String, String>) -> BTreeMap<String, String> {
    let mut result = source.clone();
    for key in MULTIPLEXER_VARIABLES {
        result.remove(key);
    }
    result.insert("TERM".into(), "xterm-256color".into());
    result
}

/// The `/bin/sh -c` command that attaches to the pane's session, creating it
/// only when it does not exist yet (has-session, else new-session).
pub fn wrapper(name: &str, path: &str, launch: &[String], tmux: Option<&str>, config: &str) -> String {
    let Some(tmux) = tmux else {
        return "printf '\\r\\nGrove persistent terminals require tmux. Install it with your package manager, for example: sudo apt install tmux\\r\\n'; exit 127".into();
    };
    let (session, target) = (quote(name), quote(&format!("={name}")));
    let client = format!("{} -L {} -f {}", quote(tmux), quote(SERVER), quote(config));
    let context: String = [
        "GROVE_PANE_ID",
        "GROVE_WORKTREE_PATH",
        "GROVE_ROOT_PATH",
        "GROVE_BRANCH",
        "GROVE_TAB_ID",
        "GROVE_SCRIPT_ID",
    ]
    .iter()
    .map(|key| format!(" -e {}=\"${{{key}-}}\"", quote(key)))
    .collect();
    let command = launch.iter().map(|part| quote(part)).collect::<Vec<_>>().join(" ");
    format!(
        "if ! {client} has-session -t {target} 2>/dev/null; then {client} new-session -d -s {session} -c {}{context} -e COLORTERM=truecolor {} || exit $?; fi; exec {client} attach-session -d -t {target}",
        quote(path),
        quote(&command)
    )
}

fn run(tmux: &str, args: &[&str]) -> Result<(i32, String), String> {
    let output = Command::new(tmux)
        .args(args)
        .env_remove("STY")
        .env_remove("TMUX")
        .env_remove("TMUX_PANE")
        .env_remove("TMUX_TMPDIR")
        .stdin(Stdio::null())
        .output()
        .map_err(|error| format!("Could not run {tmux}: {error}"))?;
    let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&output.stderr));
    Ok((output.status.code().unwrap_or(-1), text))
}

/// The visible rows of a pane's screen (bottom-most rows last), with no joined soft wraps.
pub fn capture_rows(name: &str, tmux: &str) -> Option<Vec<String>> {
    let (status, output) = run(tmux, &["-L", SERVER, "capture-pane", "-p", "-t", &format!("={name}:")]).ok()?;
    (status == 0).then(|| output.lines().map(str::to_string).collect())
}

/// Ends a pane's tmux session (PersistentTerminal.end). A missing session is
/// fine; a server or protocol failure is an error.
pub fn end(name: &str, tmux: &str) -> Result<(), String> {
    let target = format!("={name}");
    let (status, _) = run(tmux, &["-L", SERVER, "has-session", "-t", &target])?;
    if status == 0 {
        let (stopped, output) = run(tmux, &["-L", SERVER, "kill-session", "-t", &target])?;
        return if stopped == 0 { Ok(()) } else { Err(output) };
    }
    if socket_path().exists() {
        let (listing, output) = run(tmux, &["-L", SERVER, "list-sessions", "-F", "#{session_name}"])?;
        if listing != 0 {
            return Err(output);
        }
    }
    Ok(())
}

fn socket_path() -> PathBuf {
    env::temp_dir().join(format!("tmux-{}", crate::paths::uid())).join(SERVER)
}

/// Writes the embedded tmux config to `dir/tmux.conf` (mode 0600) and returns its path.
pub fn materialize_config(dir: &Path) -> Result<PathBuf, String> {
    let path = dir.join("tmux.conf");
    write_private(&path, EMBEDDED_CONFIG.as_bytes())?;
    Ok(path)
}

/// The embedded config, for tests and for the About text.
pub fn embedded_config() -> &'static str {
    EMBEDDED_CONFIG
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn environment_strips_multiplexer_context() {
        let mut source = BTreeMap::new();
        source.insert("TMUX".to_string(), "/tmp/leaked".to_string());
        source.insert("HOME".to_string(), "/home/u".to_string());
        let result = environment(&source);
        assert!(!result.contains_key("TMUX"));
        assert_eq!(result.get("TERM").map(String::as_str), Some("xterm-256color"));
        assert_eq!(result.get("HOME").map(String::as_str), Some("/home/u"));
    }

    #[test]
    fn backend_honors_none_and_absolute_paths() {
        assert_eq!(backend_for(Some("none"), Some("/usr/bin")), Backend::Disabled);
        assert_eq!(backend_for(Some("/definitely/missing/tmux"), None), Backend::Missing);
    }
}
