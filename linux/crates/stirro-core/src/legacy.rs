//! What Stirro still understands from Grove, its name up to version 0.5.0: saved data is copied once,
//! running tmux sessions are reattached, and `GROVE_…` variables, `grove://` links and `grove.json` work.
use crate::paths;
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, OpenOptions};
use std::os::fd::AsRawFd;
use std::path::Path;
use std::sync::RwLock;

/// The old tmux socket, folder and session prefix.
pub const NAME: &str = "grove";

/// The variables a pane gets, without their `STIRRO_` or `GROVE_` prefix. Scripts may use either.
pub const PANE_VARIABLES: [&str; 6] = ["PANE_ID", "WORKTREE_PATH", "ROOT_PATH", "BRANCH", "TAB_ID", "SCRIPT_ID"];

/// Gives every pane variable its old name too.
pub fn add_old_variables(environment: &mut BTreeMap<String, String>) {
    for name in PANE_VARIABLES {
        match environment.get(&format!("STIRRO_{name}")).cloned() {
            Some(value) => environment.insert(format!("GROVE_{name}"), value),
            None => environment.remove(&format!("GROVE_{name}")),
        };
    }
}

/// The panes (upper case ids) whose sessions were started by Grove and were running at launch.
static PANES: RwLock<BTreeSet<String>> = RwLock::new(BTreeSet::new());

/// Remembers which panes keep their old session. Call before any session name is used.
pub fn adopt_sessions(names: impl IntoIterator<Item = String>) {
    let panes = names.into_iter().filter_map(|name| name.strip_prefix("grove-").map(str::to_string));
    PANES.write().unwrap_or_else(|poisoned| poisoned.into_inner()).extend(panes);
}

pub fn has_session(pane_id: &str) -> bool {
    PANES.read().unwrap_or_else(|poisoned| poisoned.into_inner()).contains(pane_id)
}

/// Copies Grove's saved workspace and settings on the first launch. Grove's own files stay as they are.
pub fn copy_saved_data() -> Result<(), String> {
    copy_folder(&paths::state_dir_of(NAME), &paths::state_dir())?;
    copy_folder(&paths::config_dir_of(NAME), &paths::config_dir())
}

/// Copies the files of `old` to `new` unless `new` exists. `new` appears complete or not at all.
pub fn copy_folder(old: &Path, new: &Path) -> Result<(), String> {
    if new.exists() || !old.is_dir() {
        return Ok(());
    }
    let staging = new.with_file_name(format!(".stirro-copy-{}", std::process::id()));
    let copied = copy_files(old, &staging).and_then(|()| fs::rename(&staging, new).map_err(|error| error.to_string()));
    copied.map_err(|error| {
        let _ = fs::remove_dir_all(&staging);
        format!(
            "Your Grove data in {} could not be copied: {error}. It is unchanged. Quit Stirro, copy that folder to {} and open Stirro again.",
            old.display(),
            new.display()
        )
    })
}

fn copy_files(old: &Path, staging: &Path) -> Result<(), String> {
    for entry in fs::read_dir(old).map_err(|error| error.to_string())? {
        let entry = entry.map_err(|error| error.to_string())?;
        if entry.file_type().map_err(|error| error.to_string())?.is_file() {
            let bytes = fs::read(entry.path()).map_err(|error| error.to_string())?;
            paths::write_private(&staging.join(entry.file_name()), &bytes)?;
        }
    }
    // An empty folder has nothing to copy, but the rename needs one.
    fs::create_dir_all(staging).map_err(|error| error.to_string())
}

/// Whether Grove is open: it holds a lock while it runs. Both apps would take each other's terminals.
pub fn is_running() -> bool {
    let Ok(file) = OpenOptions::new().write(true).open(paths::runtime_dir_of(NAME).join("instance.lock")) else { return false };
    // SAFETY: flock on a file descriptor we own; LOCK_NB makes it fail instead of waiting. Closing the file unlocks it.
    unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) != 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grove_folders_are_copied_once_and_stay() {
        let base = std::env::temp_dir().join(format!("stirro-legacy-{}", std::process::id()));
        let (old, new) = (base.join("grove"), base.join("stirro"));
        fs::create_dir_all(&old).unwrap();
        copy_folder(&base.join("missing"), &new).unwrap();
        assert!(!new.exists());
        fs::write(old.join("workspace.json"), "one").unwrap();
        copy_folder(&old, &new).unwrap();
        assert_eq!(fs::read_to_string(new.join("workspace.json")).unwrap(), "one");
        fs::write(old.join("workspace.json"), "two").unwrap();
        copy_folder(&old, &new).unwrap();
        assert_eq!(fs::read_to_string(new.join("workspace.json")).unwrap(), "one", "a second launch keeps Stirro's data");
        assert_eq!(fs::read_dir(&base).unwrap().count(), 2, "no staging folder is left");
        fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn pane_variables_have_both_names() {
        let mut environment = BTreeMap::from([("STIRRO_BRANCH".to_string(), "main".to_string()), ("GROVE_TAB_ID".into(), "stale".into())]);
        add_old_variables(&mut environment);
        assert_eq!(environment.get("GROVE_BRANCH").map(String::as_str), Some("main"));
        assert!(!environment.contains_key("GROVE_TAB_ID"));
    }

    #[test]
    fn a_running_grove_session_keeps_its_name() {
        adopt_sessions(["grove-LEGACY-TEST".to_string(), "other".to_string()]);
        assert_eq!(crate::tmux::session_name("LEGACY-TEST"), "grove-LEGACY-TEST");
        assert_eq!(crate::tmux::server("grove-LEGACY-TEST"), "grove");
        assert_eq!(crate::tmux::session_name("NEW-TEST"), "stirro-NEW-TEST");
        assert_eq!(crate::tmux::server("stirro-NEW-TEST"), "stirro");
    }
}
