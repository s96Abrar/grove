//! Port of Sources/Stirro/PersistentTerminal.swift for Linux: the tmux server
//! that keeps terminals alive, the command that attaches to them, and screen
//! capture. Every tmux call uses the `stirro` socket and the embedded config.
use crate::legacy;
use crate::paths::write_private;
use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub const SERVER: &str = "stirro";
/// The same file the Mac app bundles (single source of truth).
const EMBEDDED_CONFIG: &str = include_str!("../../../../Resources/tmux.conf");
/// Variables a parent multiplexer sets; a new pane must not inherit them.
const MULTIPLEXER_VARIABLES: [&str; 4] = ["STY", "TMUX", "TMUX_PANE", "TMUX_TMPDIR"];

/// How panes are run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Backend {
    /// tmux at this absolute path: sessions survive quitting Stirro.
    Tmux(String),
    /// `STIRRO_TMUX=none`: plain shells, which end when Stirro quits.
    Disabled,
    /// tmux was requested but is not installed or not executable.
    Missing,
}

/// `STIRRO_TMUX`, or `GROVE_TMUX` as it was called before.
pub fn setting() -> Option<String> {
    env::var("STIRRO_TMUX").or_else(|_| env::var("GROVE_TMUX")).ok()
}

/// Chooses the backend from `STIRRO_TMUX` and the search path.
pub fn backend() -> Backend {
    backend_for(setting().as_deref(), env::var("PATH").ok().as_deref())
}

pub fn backend_for(setting: Option<&str>, path: Option<&str>) -> Backend {
    if setting == Some("none") {
        return Backend::Disabled;
    }
    if let Some(explicit) = setting.filter(|value| value.starts_with('/')) {
        return if is_executable(Path::new(explicit)) { Backend::Tmux(explicit.to_string()) } else { Backend::Missing };
    }
    let directories = path.unwrap_or("").split(':').filter(|dir| dir.starts_with('/')).chain(["/usr/bin", "/usr/local/bin"]);
    for directory in directories {
        let candidate = Path::new(directory).join("tmux");
        if is_executable(&candidate) {
            return Backend::Tmux(candidate.to_string_lossy().into_owned());
        }
    }
    Backend::Missing
}

fn is_executable(path: &Path) -> bool {
    std::fs::metadata(path).map(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0).unwrap_or(false)
}

/// The tmux session name for a pane id (upper case). A session that Grove started keeps its name.
pub fn session_name(pane_id: &str) -> String {
    if legacy::has_session(pane_id) {
        return format!("grove-{pane_id}");
    }
    format!("stirro-{pane_id}")
}

/// The tmux server a session runs on.
pub fn server(session: &str) -> &'static str {
    if session.starts_with("grove-") {
        legacy::NAME
    } else {
        SERVER
    }
}

/// Single-quotes a value for `/bin/sh`.
pub fn quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

/// Stirro's environment for a new pane: multiplexer context removed, TERM set.
pub fn environment(source: &BTreeMap<String, String>) -> BTreeMap<String, String> {
    let mut result = source.clone();
    for key in MULTIPLEXER_VARIABLES {
        result.remove(key);
    }
    result.insert("TERM".into(), "xterm-256color".into());
    result
}

/// The `/bin/sh -c` command that attaches to the pane's session, creating it
/// only when it does not exist yet (has-session, else new-session). The configuration is read again
/// before attaching: the server may have been started by an older Stirro.
pub fn wrapper(name: &str, path: &str, launch: &[String], tmux: Option<&str>, config: &str) -> String {
    let Some(tmux) = tmux else {
        return "printf '\\r\\nStirro persistent terminals require tmux. Install it with your package manager, for example: sudo apt install tmux\\r\\n'; exit 127".into();
    };
    let (session, target) = (quote(name), quote(&format!("={name}")));
    // -u: a desktop launch may have no UTF-8 LANG/LC_*, and tmux would then draw "_" for every non-ASCII cell (as on the Mac).
    let client = format!("{} -u -L {} -f {}", quote(tmux), quote(server(name)), quote(config));
    let context: String = ["STIRRO", "GROVE"]
        .iter()
        .flat_map(|prefix| legacy::PANE_VARIABLES.iter().map(move |name| format!("{prefix}_{name}")))
        .map(|key| format!(" -e {}=\"${{{key}-}}\"", quote(&key)))
        .collect();
    let command = launch.iter().map(|part| quote(part)).collect::<Vec<_>>().join(" ");
    format!(
        "if ! {client} has-session -t {target} 2>/dev/null; then {client} new-session -d -s {session} -c {}{context} -e COLORTERM=truecolor {} || exit $?; fi; {client} source-file {} 2>/dev/null; exec {client} attach-session -d -t {target}",
        quote(path),
        quote(&command),
        quote(config)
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

/// The names of the sessions running on Stirro's server and on Grove's; none when no server runs.
pub fn live_sessions(tmux: &str) -> BTreeSet<String> {
    [SERVER, legacy::NAME].iter().flat_map(|server| sessions_on(server, tmux)).collect()
}

/// The names of the sessions running on `server`.
pub fn sessions_on(server: &str, tmux: &str) -> BTreeSet<String> {
    match run(tmux, &["-L", server, "list-sessions", "-F", "#{session_name}"]) {
        Ok((0, output)) => output.lines().map(str::to_string).collect(),
        _ => BTreeSet::new(),
    }
}

/// The visible rows of a pane's screen (bottom-most rows last), with no joined soft wraps.
pub fn capture_rows(name: &str, tmux: &str) -> Option<Vec<String>> {
    let (status, output) = run(tmux, &["-L", server(name), "capture-pane", "-p", "-t", &format!("={name}:")]).ok()?;
    (status == 0).then(|| output.lines().map(str::to_string).collect())
}

/// Arguments that scroll a pane by `lines` (positive: back into the history). A full-screen program
/// without mouse support gets arrow keys instead, as in any terminal. Scrolling down past the end
/// returns to the prompt.
pub fn scroll_args(name: &str, lines: i32) -> Vec<String> {
    let (target, count) = (format!("={name}:"), lines.unsigned_abs());
    let (condition, yes, no) = if lines > 0 {
        (
            "#{&&:#{alternate_on},#{==:#{pane_in_mode},0}}",
            format!("send-keys -t {target} -N {count} Up"),
            format!("copy-mode -e -t {target} ; send-keys -t {target} -X -N {count} scroll-up"),
        )
    } else {
        (
            "#{pane_in_mode}",
            format!("send-keys -t {target} -X -N {count} scroll-down"),
            format!("if-shell -F -t {target} '#{{alternate_on}}' 'send-keys -t {target} -N {count} Down'"),
        )
    };
    ["-L", server(name), "if-shell", "-F", "-t", &target, condition, &yes, &no].map(str::to_string).to_vec()
}

pub fn scroll(name: &str, tmux: &str, lines: i32) {
    if lines != 0 {
        let args = scroll_args(name, lines);
        let _ = run(tmux, &args.iter().map(String::as_str).collect::<Vec<_>>());
    }
}

/// Arguments that return a scrolled pane to its prompt (tmux drops pasted text while scrolled back).
pub fn unscroll_args(name: &str) -> Vec<String> {
    let target = format!("={name}:");
    ["-L", server(name), "if-shell", "-F", "-t", &target, "#{pane_in_mode}", &format!("send-keys -t {target} -X cancel")].map(str::to_string).to_vec()
}

pub fn unscroll(name: &str, tmux: &str) {
    let args = unscroll_args(name);
    let _ = run(tmux, &args.iter().map(String::as_str).collect::<Vec<_>>());
}

/// The program in the foreground of a pane's tmux session (for example "bash" or "vim").
pub fn pane_command(name: &str, tmux: &str) -> Option<String> {
    let (status, output) = run(tmux, &["-L", server(name), "display-message", "-p", "-t", &format!("={name}:"), "#{pane_current_command}"]).ok()?;
    (status == 0).then(|| output.trim().to_string()).filter(|command| !command.is_empty())
}

/// Whether a pane's foreground program is something other than its shell.
pub fn runs_program(foreground: &str, shell: &str) -> bool {
    let shell = Path::new(shell).file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    !foreground.is_empty() && foreground != shell && foreground != "tmux"
}

/// Ends a pane's tmux session (PersistentTerminal.end). A missing session is
/// fine; a server or protocol failure is an error.
pub fn end(name: &str, tmux: &str) -> Result<(), String> {
    let target = format!("={name}");
    let (status, _) = run(tmux, &["-L", server(name), "has-session", "-t", &target])?;
    if status == 0 {
        let (stopped, output) = run(tmux, &["-L", server(name), "kill-session", "-t", &target])?;
        return if stopped == 0 { Ok(()) } else { Err(output) };
    }
    if socket_path_of(server(name)).exists() {
        let (listing, output) = run(tmux, &["-L", server(name), "list-sessions", "-F", "#{session_name}"])?;
        if listing != 0 && !says_no_server(&output) {
            return Err(output);
        }
    }
    Ok(())
}

/// The socket file outlives the server, which exits with its last session: no server, so no sessions.
pub fn says_no_server(output: &str) -> bool {
    output.starts_with("no server running on ")
}

/// The socket tmux uses by default: /tmp/tmux-UID/stirro (tmux ignores TMPDIR for this).
pub fn socket_path() -> PathBuf {
    socket_path_of(SERVER)
}

fn socket_path_of(server: &str) -> PathBuf {
    PathBuf::from(format!("/tmp/tmux-{}", crate::paths::uid())).join(server)
}

/// Ending a pane when tmux is off or missing: an existing stirro socket means
/// persistent sessions may still be running, so it is an error (the Mac does the same).
pub fn end_without_tmux_at(socket: &Path) -> Result<(), String> {
    if socket.exists() {
        Err("tmux is unavailable; restore it before ending persistent sessions.".into())
    } else {
        Ok(())
    }
}

pub fn end_without_tmux() -> Result<(), String> {
    end_without_tmux_at(&socket_path())
}

/// The backend panes actually use: tmux is dropped (plain shells) when the
/// tmux configuration could not be written, or when the saved workspace is
/// not being saved, so nothing is left running that Stirro cannot track.
pub fn effective_backend(requested: Backend, config_written: bool, storage_blocked: bool) -> Backend {
    match requested {
        Backend::Tmux(_) if !config_written || storage_blocked => Backend::Disabled,
        other => other,
    }
}

/// STIRRO_TMUX that is neither "none" nor an absolute path is ignored; say so.
pub fn setting_problem(setting: Option<&str>) -> Option<String> {
    match setting {
        Some(value) if value != "none" && !value.starts_with('/') => {
            Some(format!("STIRRO_TMUX={value} is not an absolute path, so it was ignored. Use STIRRO_TMUX=/absolute/path/to/tmux or STIRRO_TMUX=none."))
        }
        _ => None,
    }
}

/// The notice shown in the window for how terminals run, or None when they
/// are persistent and nothing is wrong. Parts are joined with spaces.
pub fn persistence_notice(
    requested: &Backend,
    effective: &Backend,
    config_error: Option<&str>,
    storage_blocked: bool,
    setting: Option<&str>,
) -> Option<String> {
    let mut parts: Vec<String> = Vec::new();
    if let Some(problem) = setting_problem(setting) {
        parts.push(problem);
    }
    if storage_blocked {
        parts.push("The saved workspace could not be read, so Stirro is not saving changes. New terminals are plain shells that end when Stirro quits.".into());
    }
    if let (Backend::Tmux(_), Some(error)) = (requested, config_error) {
        parts.push(format!("Could not write the tmux configuration ({error}), so terminals are plain shells that end when Stirro quits."));
    }
    if matches!(requested, Backend::Disabled) {
        parts.push("Terminals are not persistent (STIRRO_TMUX=none). Quitting Stirro ends them.".into());
    }
    if matches!(effective, Backend::Missing) {
        parts.push("tmux was not found, so terminals are not persistent. Install it, for example: sudo apt install tmux".into());
    }
    (!parts.is_empty()).then(|| parts.join(" "))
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
    fn the_socket_is_tmux_default_under_tmp_whatever_tmpdir_says() {
        assert!(socket_path().starts_with("/tmp"));
        assert!(socket_path().ends_with(SERVER));
    }

    #[test]
    fn ending_without_tmux_fails_when_a_socket_may_hold_sessions() {
        let dir = env::temp_dir().join(format!("stirro-socket-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("dir");
        let socket = dir.join("stirro");
        assert!(end_without_tmux_at(&socket).is_ok());
        std::fs::write(&socket, "").expect("socket stand-in");
        assert!(end_without_tmux_at(&socket).unwrap_err().contains("tmux is unavailable"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_failed_config_or_blocked_storage_means_plain_shells() {
        let tmux = Backend::Tmux("/usr/bin/tmux".into());
        assert_eq!(effective_backend(tmux.clone(), true, false), tmux);
        assert_eq!(effective_backend(tmux.clone(), false, false), Backend::Disabled);
        assert_eq!(effective_backend(tmux.clone(), true, true), Backend::Disabled);
        assert_eq!(effective_backend(Backend::Missing, true, true), Backend::Missing);
        let notice = persistence_notice(&tmux, &Backend::Disabled, Some("disk full"), false, None).expect("notice");
        assert!(notice.contains("disk full") && notice.contains("plain shells"));
        let blocked = persistence_notice(&tmux, &Backend::Disabled, None, true, None).expect("notice");
        assert!(blocked.contains("not saving changes"));
        assert_eq!(persistence_notice(&tmux, &tmux, None, false, None), None);
    }

    #[test]
    fn a_relative_stirro_tmux_is_reported() {
        assert!(setting_problem(Some("tmux")).is_some_and(|text| text.contains("not an absolute path")));
        assert!(setting_problem(Some("/usr/bin/tmux")).is_none());
        assert!(setting_problem(Some("none")).is_none());
        assert!(setting_problem(None).is_none());
    }

    #[test]
    fn backend_honors_none_and_absolute_paths() {
        assert_eq!(backend_for(Some("none"), Some("/usr/bin")), Backend::Disabled);
        assert_eq!(backend_for(Some("/definitely/missing/tmux"), None), Backend::Missing);
    }
}
