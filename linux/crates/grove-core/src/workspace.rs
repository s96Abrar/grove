//! Port of the orchestration in Sources/Grove/Workspace.swift, split into
//! jobs. `prepare_*` runs on the main thread and records the intent; a job's
//! `run` does the Git and tmux work on a worker thread; `finish_*` applies the
//! result back on the main thread. The Mac order is kept: validate, end the
//! sessions, remove the checkout, then forget the metadata. A refusal ends
//! nothing.
use crate::git::{self, Worktree};
use crate::state::{Id, PaneRecord, SavedWorkspace, Store, TabRecord};
use crate::status::{self, PaneSample, TerminalState, WorktreeStatus};
use crate::tmux::{self, Backend};
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

pub struct Workspace {
    pub saved: SavedWorkspace,
    pub trees: BTreeMap<String, Vec<Worktree>>,
    pub selected: Option<Worktree>,
    /// Shown in a dialog with an explanation (`explain`).
    pub error: Option<String>,
    pub notice: Option<String>,
    /// Shown in the window until resolved (for example, tmux is missing).
    pub persistent_notice: Option<String>,
    pub background_error: Option<String>,
    /// Roots whose last listing failed (for example, the folder was moved).
    pub failed_roots: BTreeSet<String>,
    pub show_archived: bool,
    pub triage_sort: bool,
    pub backend: Backend,
    store: Store,
    storage_blocked: bool,
    removing: BTreeSet<String>,
    closing: BTreeSet<Id>,
    stable: BTreeMap<String, WorktreeStatus>,
    previous: BTreeMap<String, WorktreeStatus>,
}

/// Most tabs one worktree may have: the saved format allows 64 (state::validate).
pub const MAX_TABS_PER_WORKTREE: usize = 64;

/// Work to end sessions (tmux) for some panes. Runs on a worker thread.
#[derive(Clone, Debug)]
pub struct EndJob {
    pub backend: Backend,
    pub panes: Vec<Id>,
}

impl EndJob {
    pub fn run(&self) -> Result<(), String> {
        let tmux_path = match &self.backend {
            Backend::Tmux(path) => path,
            // Not installed: the Mac's "tmux is unavailable" error. Opted out (GROVE_TMUX=none): nothing to end.
            Backend::Missing if !self.panes.is_empty() => return tmux::end_without_tmux(),
            _ => return Ok(()),
        };
        for id in &self.panes {
            tmux::end(&tmux::session_name(&id.upper()), tmux_path)?;
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RemoveOutcome {
    Removed,
    /// Refused before anything was stopped.
    Refused(String),
    /// A step failed. `sessions_ended` says whether any session was already stopped.
    Failed {
        message: String,
        sessions_ended: bool,
    },
}

#[derive(Clone, Debug)]
pub struct RemoveJob {
    pub root: String,
    pub tree: Worktree,
    pub panes: Vec<Id>,
    backend: Backend,
}

impl RemoveJob {
    pub fn run(&self) -> RemoveOutcome {
        if let Err(message) = git::validate_removal(&self.tree, &self.root) {
            return RemoveOutcome::Refused(message);
        }
        let mut ended = false;
        if matches!(self.backend, Backend::Missing) && !self.panes.is_empty() {
            if let Err(message) = tmux::end_without_tmux() {
                return RemoveOutcome::Failed { message, sessions_ended: false };
            }
        }
        if let Backend::Tmux(tmux_path) = &self.backend {
            for id in &self.panes {
                if let Err(message) = tmux::end(&tmux::session_name(&id.upper()), tmux_path) {
                    return RemoveOutcome::Failed { message, sessions_ended: ended };
                }
                ended = true;
            }
        }
        match git::remove(&self.tree, &self.root) {
            Ok(()) => RemoveOutcome::Removed,
            Err(message) => RemoveOutcome::Failed { message, sessions_ended: ended },
        }
    }
}

/// Removal of a whole repository from Grove: ends its sessions, then forgets it (files stay).
#[derive(Clone, Debug)]
pub struct RootRemoval {
    pub root: String,
    paths: BTreeSet<String>,
    pub end: EndJob,
}

#[derive(Clone, Debug)]
pub struct CreateJob {
    pub root: String,
    pub branch: String,
    pub base: String,
}

impl CreateJob {
    pub fn run(&self) -> Result<String, String> {
        git::create(&self.branch, &self.root, &self.base)
    }
}

/// Worktree lists for every root, produced on a worker thread.
#[derive(Default, Debug)]
pub struct Listing {
    entries: Vec<(String, Result<Vec<Worktree>, String>)>,
}

impl Workspace {
    /// Opens the workspace in `store`. An unreadable file blocks saving (so it is never overwritten) and sets `error`.
    pub fn open(store: Store, backend: Backend) -> Workspace {
        let mut workspace = Workspace {
            saved: SavedWorkspace::new(),
            trees: BTreeMap::new(),
            selected: None,
            error: None,
            notice: None,
            persistent_notice: None,
            background_error: None,
            failed_roots: BTreeSet::new(),
            show_archived: false,
            triage_sort: true,
            backend,
            store,
            storage_blocked: false,
            removing: BTreeSet::new(),
            closing: BTreeSet::new(),
            stable: BTreeMap::new(),
            previous: BTreeMap::new(),
        };
        match workspace.store.load() {
            Ok(Some((state, recovered))) => {
                workspace.saved = state;
                if recovered {
                    workspace.notice =
                        Some("The saved workspace was unreadable, so the previous version was restored. The damaged file was kept beside it.".into());
                }
            }
            Ok(None) => {}
            Err(message) => {
                workspace.error = Some(message);
                workspace.storage_blocked = true;
            }
        }
        workspace
    }

    pub fn save(&mut self) {
        if self.storage_blocked {
            return;
        }
        if let Err(message) = self.store.save(&self.saved) {
            self.error = Some(message);
        }
    }

    /// "Grove", or "Grove (N waiting)" when N worktrees await input.
    pub fn title(&self) -> String {
        match self.waiting_count() {
            0 => "Grove".into(),
            count => format!("Grove ({count} waiting)"),
        }
    }

    pub fn waiting_count(&self) -> usize {
        self.stable.values().filter(|status| **status == WorktreeStatus::AwaitingInput).count()
    }

    pub fn roots(&self) -> &[String] {
        &self.saved.roots
    }

    pub fn is_folder(root: &str) -> bool {
        !Path::new(root).join(".git").exists()
    }

    pub fn is_removing(&self, path: &str) -> bool {
        self.removing.contains(path)
    }

    pub fn root_for(&self, tree: &Worktree) -> Option<String> {
        self.saved.roots.iter().find(|root| self.trees.get(*root).is_some_and(|trees| trees.iter().any(|t| t.path == tree.path))).cloned()
    }

    /// Every saved pane, with its worktree path.
    pub fn all_panes(&self) -> Vec<(String, PaneRecord)> {
        let mut panes = Vec::new();
        for (path, tabs) in &self.saved.tabs {
            for tab in tabs {
                for pane in &tab.panes {
                    panes.push((path.clone(), pane.clone()));
                }
            }
        }
        panes
    }

    /// Startup commands are a one-time action: forget the command once its terminal has started.
    pub fn clear_command(&mut self, id: Id) {
        for tabs in self.saved.tabs.values_mut() {
            for tab in tabs.iter_mut() {
                for pane in tab.panes.iter_mut().filter(|pane| pane.id == id) {
                    pane.command = None;
                }
            }
        }
    }

    /// Adds a repository (its top-level directory) or a plain folder. Returns the root.
    pub fn add_root(&mut self, path: &str) -> Result<String, String> {
        if !Path::new(path).is_dir() {
            return Err(format!("Choose an existing directory: {path}"));
        }
        let root = git::main_checkout(path)
            .or_else(|| git::toplevel(path))
            .unwrap_or_else(|| Path::new(path).canonicalize().map(|p| p.to_string_lossy().into_owned()).unwrap_or_else(|_| path.to_string()));
        if !self.saved.roots.contains(&root) {
            self.saved.roots.push(root.clone());
            self.save();
        }
        Ok(root)
    }

    /// Lists every root's worktrees. Runs on a worker thread; a plain folder lists itself.
    pub fn list_roots(roots: &[String]) -> Listing {
        let entries = roots
            .iter()
            .map(|root| {
                let result = match git::list(root) {
                    Ok(trees) => Ok(trees),
                    Err(message) if Workspace::is_folder(root) && Path::new(root).exists() => {
                        let _ = message;
                        Ok(vec![Worktree { path: root.clone(), branch: basename(root) }])
                    }
                    Err(message) => Err(message),
                };
                (root.clone(), result)
            })
            .collect();
        Listing { entries }
    }

    /// Applies a listing and keeps the selection valid (the Mac's `reload`).
    /// When every root listed, tabs of worktrees that no longer exist are
    /// dropped, so no session is started for them. Returns the panes dropped,
    /// whose tmux sessions the caller should end.
    pub fn apply_listing(&mut self, listing: Listing) -> Vec<Id> {
        let mut failures = Vec::new();
        self.failed_roots.clear();
        for (root, result) in listing.entries {
            if !self.saved.roots.contains(&root) {
                continue;
            }
            match result {
                Ok(trees) => {
                    if self.trees.get(&root) != Some(&trees) {
                        self.trees.insert(root, trees);
                    }
                }
                Err(message) => {
                    failures.push(format!("Could not read {root} ({message}). Fix or move the folder, or use Remove Repository from Grove to forget it."));
                    self.failed_roots.insert(root);
                }
            }
        }
        self.background_error = (!failures.is_empty()).then(|| failures.join(" "));
        let mut dropped = Vec::new();
        if self.failed_roots.is_empty() {
            let listed: BTreeSet<String> = self.trees.values().flatten().map(|tree| tree.path.clone()).collect();
            let stale: Vec<String> = self.saved.tabs.keys().filter(|path| !listed.contains(*path)).cloned().collect();
            for path in stale {
                if let Some(tabs) = self.saved.tabs.remove(&path) {
                    dropped.extend(tabs.iter().flat_map(|tab| tab.panes.iter().map(|pane| pane.id)));
                }
                if let Some(active) = self.saved.active_tabs.as_mut() {
                    active.remove(&path);
                }
            }
            if !dropped.is_empty() {
                self.save();
            }
        }
        let all: Vec<Worktree> = self.saved.roots.iter().flat_map(|root| self.trees.get(root).cloned().unwrap_or_default()).collect();
        let current_listed = self.selected.as_ref().is_some_and(|selected| all.iter().any(|tree| tree.path == selected.path));
        if !current_listed {
            let next = all.iter().find(|tree| Some(&tree.path) == self.saved.selected.as_ref()).or(all.first()).cloned();
            match next {
                Some(tree) => self.select(tree),
                None => self.selected = None,
            }
        } else if let Some(current) = self.selected.clone() {
            if let Some(refreshed) = all.iter().find(|tree| tree.path == current.path) {
                if *refreshed != current {
                    self.selected = Some(refreshed.clone());
                }
            }
        }
        dropped
    }

    /// Panes to start: only those of worktrees that were listed.
    pub fn spawnable_panes(&self) -> Vec<(String, PaneRecord)> {
        let listed: BTreeSet<&String> = self.trees.values().flatten().map(|tree| &tree.path).collect();
        self.all_panes().into_iter().filter(|(path, _)| listed.contains(path)).collect()
    }

    /// The repository "Remove Repository" acts on: the selected one, else the first unreadable one.
    pub fn root_to_remove(&self) -> Option<String> {
        let selected = self.selected.as_ref().and_then(|tree| self.root_for(tree));
        selected.or_else(|| self.failed_roots.iter().next().cloned())
    }

    /// Whether saving is blocked because the saved workspace could not be read.
    pub fn storage_blocked(&self) -> bool {
        self.storage_blocked
    }

    pub fn select(&mut self, tree: Worktree) {
        if self.removing.contains(&tree.path) {
            return;
        }
        let path = tree.path.clone();
        self.saved.selected = Some(path.clone());
        if self.saved.tabs.get(&path).is_none_or(|tabs| tabs.is_empty()) {
            self.saved.tabs.insert(path, vec![TabRecord::default_tab()]);
        }
        self.selected = Some(tree);
        self.save();
    }

    /// Selects the listed worktree with this path. Returns false when it is not listed.
    pub fn select_path(&mut self, path: &str) -> bool {
        let found = self.trees.values().flatten().find(|tree| tree.path == path).cloned();
        match found {
            Some(tree) => {
                self.select(tree);
                true
            }
            None => false,
        }
    }

    pub fn tabs(&self, path: &str) -> &[TabRecord] {
        self.saved.tabs.get(path).map(Vec::as_slice).unwrap_or(&[])
    }

    pub fn active_tab_id(&self, path: &str) -> Option<Id> {
        let tabs = self.saved.tabs.get(path)?;
        let remembered = self.saved.active_tabs.as_ref().and_then(|map| map.get(path)).copied();
        match remembered {
            Some(id) if tabs.iter().any(|tab| tab.id == id) => Some(id),
            _ => tabs.last().map(|tab| tab.id),
        }
    }

    /// Adds a terminal tab to a worktree and makes it active. Refused while the worktree is being removed.
    pub fn add_tab(&mut self, path: &str) -> Option<Id> {
        if self.removing.contains(path) {
            return None;
        }
        if self.tabs(path).len() >= MAX_TABS_PER_WORKTREE {
            self.error = Some(format!("This worktree already has {MAX_TABS_PER_WORKTREE} tabs, the most Grove can save. Close a tab first."));
            return None;
        }
        let tab = TabRecord::default_tab();
        let id = tab.id;
        self.saved.tabs.entry(path.to_string()).or_default().push(tab);
        self.saved.active_tabs.get_or_insert_with(BTreeMap::new).insert(path.to_string(), id);
        self.save();
        Some(id)
    }

    pub fn switch_tab(&mut self, path: &str, tab: Id) {
        if self.tabs(path).iter().any(|candidate| candidate.id == tab) {
            self.saved.active_tabs.get_or_insert_with(BTreeMap::new).insert(path.to_string(), tab);
            self.save();
        }
    }

    /// Moves the active tab by `offset` (wrapping). Returns the tab now active.
    pub fn cycle_tab(&mut self, path: &str, offset: isize) -> Option<Id> {
        let count = self.tabs(path).len() as isize;
        if count == 0 {
            return None;
        }
        let current = self.active_tab_id(path)?;
        let index = self.tabs(path).iter().position(|tab| tab.id == current).unwrap_or(0) as isize;
        let next = self.tabs(path)[(index + offset).rem_euclid(count) as usize].id;
        self.switch_tab(path, next);
        Some(next)
    }

    /// Starts closing a tab: its sessions are ended by the returned job.
    pub fn prepare_close_tab(&mut self, path: &str, tab: Id) -> Option<EndJob> {
        if self.removing.contains(path) || self.closing.contains(&tab) {
            return None;
        }
        let record = self.saved.tabs.get(path)?.iter().find(|candidate| candidate.id == tab)?;
        let panes = record.panes.iter().map(|pane| pane.id).collect();
        self.closing.insert(tab);
        Some(EndJob { backend: self.backend.clone(), panes })
    }

    /// Finishes closing a tab. Returns the panes whose terminals must now be stopped.
    pub fn finish_close_tab(&mut self, path: &str, tab: Id, result: Result<(), String>) -> Vec<Id> {
        self.closing.remove(&tab);
        if let Err(message) = result {
            self.error = Some(format!("Could not end this tab's sessions: {message}"));
            return Vec::new();
        }
        let Some(tabs) = self.saved.tabs.get_mut(path) else { return Vec::new() };
        let panes: Vec<Id> = tabs.iter().filter(|candidate| candidate.id == tab).flat_map(|candidate| candidate.panes.iter().map(|pane| pane.id)).collect();
        tabs.retain(|candidate| candidate.id != tab);
        if tabs.is_empty() {
            tabs.push(TabRecord::default_tab());
        }
        let last = tabs.last().map(|candidate| candidate.id);
        if let Some(id) = last {
            self.saved.active_tabs.get_or_insert_with(BTreeMap::new).insert(path.to_string(), id);
        }
        self.save();
        panes
    }

    pub fn prepare_remove(&mut self, tree: &Worktree) -> Option<RemoveJob> {
        let root = self.root_for(tree)?;
        if self.removing.contains(&tree.path) {
            return None;
        }
        let tabs = self.tabs(&tree.path).to_vec();
        if tabs.iter().any(|candidate| self.closing.contains(&candidate.id)) {
            self.error = Some("Wait for this worktree's terminal closure to finish before removing it.".into());
            return None;
        }
        let panes = tabs.iter().flat_map(|candidate| candidate.panes.iter().map(|pane| pane.id)).collect();
        self.removing.insert(tree.path.clone());
        Some(RemoveJob { root, tree: tree.clone(), panes, backend: self.backend.clone() })
    }

    pub fn finish_remove(&mut self, job: &RemoveJob, outcome: RemoveOutcome) -> Vec<Id> {
        self.removing.remove(&job.tree.path);
        let path = job.tree.path.as_str();
        match outcome {
            RemoveOutcome::Removed => {
                self.saved.tabs.remove(path);
                if let Some(active) = self.saved.active_tabs.as_mut() {
                    active.remove(path);
                }
                self.saved.pinned.remove(path);
                self.saved.archived.remove(path);
                if let Some(muted) = self.saved.muted_alerts.as_mut() {
                    muted.remove(path);
                }
                if self.selected.as_ref().is_some_and(|current| current.path == path) {
                    self.selected = None;
                    self.saved.selected = None;
                }
                self.save();
                job.panes.clone()
            }
            RemoveOutcome::Refused(message) => {
                self.error = Some(message);
                Vec::new()
            }
            RemoveOutcome::Failed { message, sessions_ended } => {
                self.error = Some(message);
                if sessions_ended {
                    job.panes.clone()
                } else {
                    Vec::new()
                }
            }
        }
    }

    pub fn prepare_remove_root(&mut self, root: &str) -> Option<RootRemoval> {
        if !self.saved.roots.iter().any(|candidate| candidate == root) {
            return None;
        }
        let mut paths: BTreeSet<String> = self.trees.get(root).into_iter().flatten().map(|tree| tree.path.clone()).collect();
        paths.insert(root.to_string());
        let tabs: Vec<TabRecord> = paths.iter().flat_map(|path| self.tabs(path).to_vec()).collect();
        if paths.iter().any(|path| self.removing.contains(path)) || tabs.iter().any(|tab| self.closing.contains(&tab.id)) {
            self.error = Some("Wait for this repository's current terminal or worktree operation to finish.".into());
            return None;
        }
        let panes = tabs.iter().flat_map(|tab| tab.panes.iter().map(|pane| pane.id)).collect();
        self.removing.extend(paths.iter().cloned());
        Some(RootRemoval { root: root.to_string(), paths, end: EndJob { backend: self.backend.clone(), panes } })
    }

    /// Forgets a repository: its roots, tabs, pins, archives, repository scripts. Never touches files or branches.
    pub fn finish_remove_root(&mut self, removal: &RootRemoval, result: Result<(), String>) -> Vec<Id> {
        for path in &removal.paths {
            self.removing.remove(path);
        }
        if let Err(message) = result {
            self.error = Some(format!("Could not end this repository's terminal sessions: {message}"));
            return Vec::new();
        }
        self.saved.roots.retain(|root| root != &removal.root);
        if let Some(collapsed) = self.saved.collapsed_roots.as_mut() {
            collapsed.remove(&removal.root);
        }
        self.saved.scripts.retain(|script| script.root.as_deref() != Some(removal.root.as_str()));
        for path in &removal.paths {
            self.saved.tabs.remove(path);
            if let Some(active) = self.saved.active_tabs.as_mut() {
                active.remove(path);
            }
            self.saved.pinned.remove(path);
            self.saved.archived.remove(path);
            if let Some(muted) = self.saved.muted_alerts.as_mut() {
                muted.remove(path);
            }
        }
        if self.selected.as_ref().is_some_and(|current| removal.paths.contains(&current.path)) {
            self.selected = None;
            self.saved.selected = None;
        }
        self.trees.remove(&removal.root);
        self.save();
        removal.end.panes.clone()
    }

    /// Starts a new branch and checkout from the selected repository's HEAD.
    pub fn prepare_create(&mut self, branch: &str) -> Option<CreateJob> {
        let root = self.selected.clone().and_then(|tree| self.root_for(&tree));
        match root {
            Some(root) if !Workspace::is_folder(&root) => Some(CreateJob { root, branch: branch.to_string(), base: "HEAD".into() }),
            _ => {
                self.error = Some("Select a Git repository first.".into());
                None
            }
        }
    }

    /// Returns the new checkout's path, or records the error.
    pub fn finish_create(&mut self, result: Result<String, String>) -> Option<String> {
        match result {
            Ok(path) => Some(path),
            Err(message) => {
                self.error = Some(message);
                None
            }
        }
    }

    /// The rolled-up status of a worktree from live samples (Workspace.status(for:)).
    pub fn status_for(&self, path: &str, sample: &dyn Fn(Id) -> PaneSample) -> WorktreeStatus {
        let samples: Vec<PaneSample> = self.tabs(path).iter().flat_map(|tab| tab.panes.iter()).map(|pane| sample(pane.id)).collect();
        status::rollup(&samples)
    }

    /// Commits a status only when it was seen in two samples in a row (recordStatusSnapshot).
    pub fn record_status_snapshot(&mut self, sample: &dyn Fn(Id) -> PaneSample) {
        let current: BTreeMap<String, WorktreeStatus> = self.saved.tabs.keys().map(|path| (path.clone(), self.status_for(path, sample))).collect();
        let mut committed: BTreeMap<String, WorktreeStatus> =
            self.stable.iter().filter(|(path, _)| current.contains_key(*path)).map(|(path, status)| (path.clone(), *status)).collect();
        for (path, status) in &current {
            if self.previous.get(path) == Some(status) {
                committed.insert(path.clone(), *status);
            }
        }
        self.previous = current;
        self.stable = committed;
    }

    pub fn stable_status(&self, path: &str) -> WorktreeStatus {
        self.stable.get(path).copied().unwrap_or(WorktreeStatus::Idle)
    }

    /// Worktrees of a root in sidebar order: pinned first, then (with triage) by status, then branch name.
    pub fn visible_trees(&self, root: &str) -> Vec<Worktree> {
        let mut trees: Vec<Worktree> = self
            .trees
            .get(root)
            .map(|all| all.iter().filter(|tree| self.show_archived || !self.saved.archived.contains(&tree.path)).cloned().collect())
            .unwrap_or_default();
        trees.sort_by(|a, b| {
            let (pinned_a, pinned_b) = (self.saved.pinned.contains(&a.path), self.saved.pinned.contains(&b.path));
            if pinned_a != pinned_b {
                return pinned_b.cmp(&pinned_a);
            }
            if self.triage_sort {
                let (rank_a, rank_b) = (self.stable_status(&a.path).sort_rank(), self.stable_status(&b.path).sort_rank());
                if rank_a != rank_b {
                    return rank_a.cmp(&rank_b);
                }
            }
            standard_compare(&a.branch, &b.branch)
        });
        trees
    }

    /// The worktree after the selected one in sidebar order that needs attention (failed or awaiting input), wrapping.
    pub fn next_attention(&self, sample: &dyn Fn(Id) -> PaneSample) -> Option<Worktree> {
        let ordered: Vec<Worktree> = self.saved.roots.iter().flat_map(|root| self.visible_trees(root)).collect();
        let attention: Vec<Worktree> =
            ordered.into_iter().filter(|tree| matches!(self.status_for(&tree.path, sample), WorktreeStatus::Failed | WorktreeStatus::AwaitingInput)).collect();
        if attention.is_empty() {
            return None;
        }
        let current = self.selected.as_ref().and_then(|selected| attention.iter().position(|tree| tree.path == selected.path));
        Some(attention[current.map(|index| index + 1).unwrap_or(0) % attention.len()].clone())
    }
}

/// Approximates Foundation's `localizedStandardCompare`: case-insensitive, with digit runs compared by value.
pub fn standard_compare(left: &str, right: &str) -> Ordering {
    let mut a = chunks(left);
    let mut b = chunks(right);
    loop {
        match (a.next(), b.next()) {
            (None, None) => return left.cmp(right),
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(x), Some(y)) => {
                let ordering = compare_chunks(x, y);
                if ordering != Ordering::Equal {
                    return ordering;
                }
            }
        }
    }
}

fn chunks(text: &str) -> impl Iterator<Item = &str> {
    let mut rest = text;
    std::iter::from_fn(move || {
        let digit = rest.chars().next()?.is_ascii_digit();
        let end = rest.char_indices().find(|(_, c)| c.is_ascii_digit() != digit).map(|(index, _)| index).unwrap_or(rest.len());
        let (chunk, tail) = rest.split_at(end);
        rest = tail;
        Some(chunk)
    })
}

fn compare_chunks(x: &str, y: &str) -> Ordering {
    let digits = |text: &str| text.starts_with(|c: char| c.is_ascii_digit());
    if digits(x) && digits(y) {
        let (x, y) = (x.trim_start_matches('0'), y.trim_start_matches('0'));
        return x.len().cmp(&y.len()).then_with(|| x.cmp(y));
    }
    x.to_lowercase().cmp(&y.to_lowercase())
}

/// The state a freshly created pane is in, used by sample closures in tests and in grove-gtk.
pub fn sample_for(state: Option<TerminalState>, prompt_on_screen: bool) -> PaneSample {
    PaneSample { state, prompt_on_screen }
}

fn basename(path: &str) -> String {
    Path::new(path).file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_else(|| path.to_string())
}

/// A short, specific title for the error dialog, from the message.
pub fn dialog_title(message: &str) -> &'static str {
    let lower = message.to_lowercase();
    if message.starts_with("Choose an existing directory") {
        "Folder not found"
    } else if message.contains("Select a Git repository") || message.contains("Select a worktree") || message.contains("Select the repository") {
        "Nothing selected"
    } else if lower.contains("uncommitted") || lower.contains("locked") || lower.contains("main checkout") || lower.contains("no longer registered") {
        "Worktree not removed"
    } else if lower.contains("tab") {
        "Tab not changed"
    } else if lower.contains("saved workspace") || message.contains("Could not write") || message.contains("Could not create") {
        "Changes not saved"
    } else if lower.contains("tmux") {
        "tmux problem"
    } else if message.starts_with("Could not read") || message.starts_with("Background repository refresh") {
        "Repository not readable"
    } else {
        "Action not completed"
    }
}

/// What a failure means and what to do next (ErrorExplainer, for Linux). Unknown messages are returned unchanged.
pub fn explain(raw: &str) -> String {
    const RULES: &[(&[&str], &str)] = &[
        (
            &["could not resolve host", "network is unreachable", "connection timed out", "operation timed out", "failed to connect", "no route to host"],
            "Grove couldn't reach the server. Check your network connection, then try again.",
        ),
        (&["low speed limit", "transfer rate"], "The transfer stalled (slower than 1 KB/s for a minute) and was stopped. Try again on a better connection."),
        (
            &["permission denied (publickey)", "host key verification failed"],
            "The SSH connection was refused. Check that your SSH key is loaded (ssh-add) and that the host is in known_hosts, by connecting once in a terminal.",
        ),
        (
            &["authentication failed", "could not read username", "could not read password"],
            "The server needs credentials. Sign in once with Git in a terminal (or set up a credential helper), then try again.",
        ),
        (&["gh auth login", "not logged into any github hosts"], "The GitHub CLI isn't signed in. Run `gh auth login` in a terminal, then try again."),
        (&["not a git repository"], "This folder is not a Git repository. Add a folder that contains a .git directory, or run git init in it first."),
        (&["operation not permitted", "permission denied"], "The system blocked access to this folder. Check its permissions (ls -ld), then try again."),
    ];
    let lower = raw.to_lowercase();
    match RULES.iter().find(|(needles, _)| needles.iter().any(|needle| lower.contains(needle))) {
        None => raw.to_string(),
        Some((_, advice)) => {
            let details = raw.trim();
            if details.is_empty() {
                advice.to_string()
            } else {
                format!("{advice}\n\nDetails:\n{details}")
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_and_case_follow_standard_compare() {
        assert_eq!(standard_compare("feature-2", "feature-10"), Ordering::Less);
        assert_eq!(standard_compare("Alpha", "beta"), Ordering::Less);
        assert_eq!(standard_compare("a01", "a1"), "a01".cmp("a1"));
    }

    #[test]
    fn dialog_titles_name_the_problem() {
        assert_eq!(dialog_title("Choose an existing directory: /nope"), "Folder not found");
        assert_eq!(dialog_title("This worktree has uncommitted files."), "Worktree not removed");
        assert_eq!(dialog_title("Could not end this tab's sessions: x"), "Tab not changed");
        assert_eq!(dialog_title("Could not create /x: denied"), "Changes not saved");
        assert_eq!(dialog_title("Something else"), "Action not completed");
    }

    #[test]
    fn unknown_errors_are_unchanged() {
        assert_eq!(explain("something odd"), "something odd");
        assert!(explain("fatal: could not resolve host: x").starts_with("Grove couldn't reach the server."));
    }
}
