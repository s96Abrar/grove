//! Port of Sources/Stirro/AttentionAlerts.swift: which worktrees are newly
//! waiting, and the count shown in the title.
use crate::status::WorktreeStatus;
use std::collections::BTreeSet;

/// Worktrees that started waiting since the last sample, sorted. Muted and
/// focused worktrees are left out.
pub fn newly_waiting(previous: &BTreeSet<String>, current: &BTreeSet<String>, muted: &BTreeSet<String>, focused: Option<&str>) -> Vec<String> {
    current.iter().filter(|path| !previous.contains(*path) && !muted.contains(*path) && Some(path.as_str()) != focused).cloned().collect()
}

/// The number of unmuted waiting worktrees, or None when there are none.
pub fn badge(waiting: &BTreeSet<String>, muted: &BTreeSet<String>) -> Option<String> {
    let count = waiting.iter().filter(|path| !muted.contains(*path)).count();
    (count > 0).then(|| count.to_string())
}

/// Why a worktree needs the user.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum AttentionKind {
    Answer,
    Finished,
    Failed,
}

impl AttentionKind {
    pub const ALL: [AttentionKind; 3] = [AttentionKind::Answer, AttentionKind::Finished, AttentionKind::Failed];

    pub fn of(status: WorktreeStatus) -> Option<AttentionKind> {
        match status {
            WorktreeStatus::AwaitingInput => Some(AttentionKind::Answer),
            WorktreeStatus::Finished => Some(AttentionKind::Finished),
            WorktreeStatus::Failed => Some(AttentionKind::Failed),
            _ => None,
        }
    }

    /// The notification's title and body. They name the branch and repository only, never terminal text.
    pub fn message(self, branch: &str, repository: &str) -> (String, String) {
        match self {
            AttentionKind::Answer => (format!("{branch} needs an answer"), format!("A terminal in {repository} is waiting for your input.")),
            AttentionKind::Finished => (format!("{branch} is finished"), format!("An agent in {repository} stopped working and is ready for you.")),
            AttentionKind::Failed => (format!("{branch} failed"), format!("A terminal in {repository} stopped with an error.")),
        }
    }
}
