//! XDG locations and the login shell. Stirro stores state under
//! `$XDG_STATE_HOME/stirro`, settings under `$XDG_CONFIG_HOME/stirro` and
//! runtime files under `$XDG_RUNTIME_DIR/stirro`.
use std::collections::BTreeMap;
use std::ffi::CStr;
use std::fs::{self, OpenOptions, Permissions};
use std::io::Write;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

const APP: &str = "stirro";

fn home() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/"))
}

/// An XDG base directory: the variable when it is an absolute path, else the fallback under HOME.
fn xdg(variable: &str, fallback: &str) -> PathBuf {
    match std::env::var_os(variable) {
        Some(value) if Path::new(&value).is_absolute() => PathBuf::from(value),
        _ => home().join(fallback),
    }
}

pub fn state_dir() -> PathBuf {
    state_dir_of(APP)
}

pub fn state_dir_of(app: &str) -> PathBuf {
    xdg("XDG_STATE_HOME", ".local/state").join(app)
}

pub fn config_dir() -> PathBuf {
    config_dir_of(APP)
}

pub fn config_dir_of(app: &str) -> PathBuf {
    xdg("XDG_CONFIG_HOME", ".config").join(app)
}

pub fn runtime_dir() -> PathBuf {
    runtime_dir_of(APP)
}

pub fn runtime_dir_of(app: &str) -> PathBuf {
    match std::env::var_os("XDG_RUNTIME_DIR") {
        Some(value) if Path::new(&value).is_absolute() => PathBuf::from(value).join(app),
        _ => std::env::temp_dir().join(format!("{app}-runtime-{}", uid())),
    }
}

pub fn uid() -> u32 {
    // SAFETY: getuid has no preconditions and cannot fail.
    unsafe { libc::getuid() }
}

/// The login shell: `$SHELL`, then the passwd entry, then `/bin/sh`.
pub fn login_shell() -> String {
    login_shell_from(std::env::var("SHELL").ok().as_deref(), passwd_shell().as_deref())
}

pub fn login_shell_from(env_shell: Option<&str>, passwd_shell: Option<&str>) -> String {
    [env_shell, passwd_shell].into_iter().flatten().find(|shell| !shell.is_empty()).unwrap_or("/bin/sh").to_string()
}

fn passwd_shell() -> Option<String> {
    // SAFETY: getpwuid returns a pointer into static storage, read here on the calling thread only.
    unsafe {
        let entry = libc::getpwuid(libc::getuid());
        if entry.is_null() || (*entry).pw_shell.is_null() {
            return None;
        }
        Some(CStr::from_ptr((*entry).pw_shell).to_string_lossy().into_owned())
    }
}

/// Stirro's own environment, as name/value pairs.
pub fn current_environment() -> BTreeMap<String, String> {
    std::env::vars_os().map(|(key, value)| (key.to_string_lossy().into_owned(), value.to_string_lossy().into_owned())).collect()
}

/// Writes `bytes` atomically to `path` with mode 0600, in a directory with mode 0700.
pub fn write_private(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let parent = path.parent().ok_or_else(|| format!("{} has no directory", path.display()))?;
    fs::create_dir_all(parent).map_err(|error| format!("Could not create {}: {error}", parent.display()))?;
    fs::set_permissions(parent, Permissions::from_mode(0o700)).map_err(|error| format!("Could not restrict {}: {error}", parent.display()))?;
    let name = path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    let temp = parent.join(format!(".{name}.{}.tmp", std::process::id()));
    write_then_rename(&temp, path, bytes).map_err(|error| {
        let _ = fs::remove_file(&temp);
        format!("Could not write {}: {error}", path.display())
    })
}

fn write_then_rename(temp: &Path, path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut file = OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(temp)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    fs::rename(temp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn login_shell_prefers_environment_then_passwd_then_sh() {
        assert_eq!(login_shell_from(Some("/bin/zsh"), Some("/bin/bash")), "/bin/zsh");
        assert_eq!(login_shell_from(None, Some("/bin/bash")), "/bin/bash");
        assert_eq!(login_shell_from(Some(""), None), "/bin/sh");
    }
}
