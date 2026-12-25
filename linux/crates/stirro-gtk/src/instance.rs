//! One Stirro per session when no session bus forwards a second launch. The
//! second process would otherwise attach to the first one's tmux sessions and
//! write the same state file, so it stops before it touches either.
use std::fs::{self, File, OpenOptions, Permissions};
use std::os::fd::AsRawFd;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};

/// Takes the session lock in the runtime directory. The returned file holds it until the process exits.
pub fn acquire() -> Result<File, String> {
    let directory = stirro_core::paths::runtime_dir();
    fs::create_dir_all(&directory).map_err(|error| format!("Could not create {}: {error}", directory.display()))?;
    fs::set_permissions(&directory, Permissions::from_mode(0o700)).map_err(|error| error.to_string())?;
    let path = directory.join("instance.lock");
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .mode(0o600)
        .open(&path)
        .map_err(|error| format!("Could not open {}: {error}", path.display()))?;
    // SAFETY: flock on a file descriptor we own; LOCK_NB makes it fail instead of waiting.
    let locked = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0;
    if locked {
        Ok(file)
    } else {
        Err("Stirro is already running in this session, so this copy did not start (tmux sessions and the saved workspace stay with the first copy). Use its window to add folders (Ctrl+Shift+O), or quit it first.".into())
    }
}
