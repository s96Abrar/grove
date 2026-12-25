//! When to ask Git about each worktree again (Sources/Stirro/PollBackoff.swift). A worktree with
//! activity is checked at the base interval; a quiet one twice as late each time, up to a limit.
use std::collections::{BTreeMap, BTreeSet};

/// The longest time between two checks of a quiet worktree.
pub const MAX_INTERVAL_SECONDS: u64 = 60;

#[derive(Clone, Debug, Default)]
pub struct PollBackoff {
    /// For each path: when it was last checked and the interval until the next check.
    entries: BTreeMap<String, (u64, u64)>,
}

impl PollBackoff {
    /// The paths to check at `now` (seconds), in order. `active` ones are due at the `base` interval.
    /// Paths that are gone are forgotten.
    pub fn due(&mut self, paths: &[String], active: &BTreeSet<String>, now: u64, base: u64) -> Vec<String> {
        self.entries.retain(|path, _| paths.contains(path));
        paths
            .iter()
            .filter(|path| match self.entries.get(*path) {
                Some((checked, interval)) => now.saturating_sub(*checked) >= if active.contains(*path) { base } else { (*interval).max(base) },
                None => true,
            })
            .cloned()
            .collect()
    }

    /// Records a check at `now`: a change, or activity, starts again at the base interval.
    pub fn record(&mut self, path: &str, busy: bool, now: u64, base: u64) {
        let next = match self.entries.get(path) {
            Some((_, interval)) if !busy => (interval.max(&base) * 2).min(MAX_INTERVAL_SECONDS.max(base)),
            _ => base,
        };
        self.entries.insert(path.to_string(), (now, next));
    }

    /// Checks everything the next time.
    pub fn reset(&mut self) {
        self.entries.clear();
    }
}
