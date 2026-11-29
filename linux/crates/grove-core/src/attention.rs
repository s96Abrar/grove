//! Port of Sources/Grove/AttentionAlerts.swift: which worktrees are newly
//! waiting, and the count shown in the title.
use std::collections::BTreeSet;

/// Worktrees that started waiting since the last sample, sorted. Muted and
/// focused worktrees are left out.
pub fn newly_waiting(previous: &BTreeSet<String>, current: &BTreeSet<String>, muted: &BTreeSet<String>, focused: Option<&str>) -> Vec<String> {
    current
        .iter()
        .filter(|path| !previous.contains(*path) && !muted.contains(*path) && Some(path.as_str()) != focused)
        .cloned()
        .collect()
}

/// The number of unmuted waiting worktrees, or None when there are none.
pub fn badge(waiting: &BTreeSet<String>, muted: &BTreeSet<String>) -> Option<String> {
    let count = waiting.iter().filter(|path| !muted.contains(*path)).count();
    (count > 0).then(|| count.to_string())
}
