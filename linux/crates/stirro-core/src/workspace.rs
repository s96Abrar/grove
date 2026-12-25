//! Port of the orchestration in Sources/Stirro/Workspace.swift, split into
//! jobs. `prepare_*` runs on the main thread and records the intent; a job's
//! `run` does the Git and tmux work on a worker thread; `finish_*` applies the
//! result back on the main thread. The Mac order is kept: validate, end the
//! sessions, remove the checkout, then forget the metadata. A refusal ends
//! nothing.
use crate::attention::AttentionKind;
use crate::deeplink::{self, Link};
use crate::git::{self, Base, Created, DiffSummary, Worktree};
use crate::process::Cancel;
use crate::pull_request;
use crate::scripts;
use crate::state::{moving, Id, PaneRecord, SavedWorkspace, ScriptRecord, SplitNode, Store, TabRecord};
use crate::status::{self, PaneSample, TerminalState, WorktreeStatus};
use crate::tmux::{self, Backend};
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::time::{Duration, Instant};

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
    /// Each tab's rolled-up status from the last sample (the tab bar's dots).
    tab_statuses: BTreeMap<Id, WorktreeStatus>,
    previous: BTreeMap<String, WorktreeStatus>,
    /// Uncommitted work per worktree for the sidebar (memory only).
    pub diff_stats: BTreeMap<String, DiffSummary>,
    /// Last known pull request per worktree (memory only).
    pub pull_requests: BTreeMap<String, pull_request::Summary>,
    pull_request_checked: BTreeMap<String, Instant>,
    /// Changes view of the selected worktree: `git status --short` and the diff.
    pub status_text: String,
    pub diff_text: String,
    /// Settings the workspace acts on (set by the app from settings.json).
    pub base_ref: String,
    pub fetch_before_create: bool,
    /// Sidebar filter (not saved).
    pub search: String,
    /// "Cloning URL…" or "Fetching before creating BRANCH…", shown with Cancel.
    pub progress: Option<String>,
    notice_serial: u64,
    /// Why each worktree needed the user at the last sample.
    last_attention: BTreeMap<String, AttentionKind>,
    /// Saved panes whose session is no longer running: started only once their worktree is selected.
    dormant: BTreeSet<Id>,
}

/// Shown instead of an error when the user cancels the fetch before a worktree is created.
pub const FETCH_CANCELLED: &str = "Fetch cancelled. No worktree was created.";

/// What a `stirro://` link asks for once it is applied to the workspace.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LinkAction {
    /// Nothing more to do (a worktree was selected, or an error was recorded).
    Done,
    /// Re-list this known root, then select its first worktree.
    Relist(String),
    /// Ask before adding a folder that is not in the workspace.
    ConfirmAdd(String),
    /// Ask before creating a worktree `branch` from the worktree at `path`.
    ConfirmNewWorktree { branch: String, path: String },
    /// A new tab was added (start its terminal).
    Changed,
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
            // Not installed: the Mac's "tmux is unavailable" error. Opted out (STIRRO_TMUX=none): nothing to end.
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
    /// Removed; the branch was also deleted (Ok) or kept because it is not merged (Err).
    RemovedWithBranch(Result<(), String>),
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
    pub delete_branch: bool,
    /// Ignored files and folders the user agreed to delete with the checkout.
    pub ignored: Vec<String>,
    backend: Backend,
}

impl RemoveJob {
    pub fn run(&self) -> RemoveOutcome {
        if let Err(message) = git::validate_removal(&self.tree, &self.root, &self.ignored) {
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
        match git::remove(&self.tree, &self.root, &self.ignored) {
            Ok(()) if self.delete_branch && self.tree.branch != "detached HEAD" => {
                RemoveOutcome::RemovedWithBranch(git::delete_merged_branch(&self.tree.branch, &self.root))
            }
            Ok(()) => RemoveOutcome::Removed,
            Err(message) => RemoveOutcome::Failed { message, sessions_ended: ended },
        }
    }
}

/// Removal of a whole repository from Stirro: ends its sessions, then forgets it (files stay).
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
    /// Run `git fetch --prune` first (cancellable).
    pub fetch: bool,
}

impl CreateJob {
    pub fn run(&self) -> Result<Created, String> {
        self.run_with(&Cancel::new())
    }

    /// Fetches first when asked; a cancelled fetch gives `Err(FETCH_CANCELLED)` and creates nothing.
    pub fn run_with(&self, cancel: &Cancel) -> Result<Created, String> {
        if self.fetch {
            if let Err(message) = crate::process::run("git", &git::fetch_args(&self.root), &self.root, cancel) {
                return Err(if cancel.is_cancelled() { FETCH_CANCELLED.to_string() } else { message });
            }
        }
        git::create(&self.branch, &self.root, &self.base)
    }
}

/// Renames the branch of the worktree at `path` (worker thread).
#[derive(Clone, Debug)]
pub struct RenameJob {
    pub path: String,
    pub branch: String,
}

impl RenameJob {
    pub fn run(&self) -> Result<(), String> {
        git::rename(&self.branch, &self.path)
    }
}

/// Restarting a script tab: its sessions end, then the tab is replaced by a fresh run.
#[derive(Clone, Debug)]
pub struct RestartJob {
    pub path: String,
    pub tab: Id,
    pub script: ScriptRecord,
    pub end: EndJob,
}

/// A worktree to look up with `gh pr view`, and the result.
#[derive(Clone, Debug)]
pub struct PullRequestLookup {
    pub path: String,
    pub branch: String,
}

impl PullRequestLookup {
    /// Some(summary), or None with `true` when the branch has no pull request, `false` on any other failure.
    pub fn run(&self) -> (Option<pull_request::Summary>, bool) {
        let (_, output) = crate::process::output("gh", &["pr", "view", "--json", pull_request::FIELDS, "--", &self.branch], &self.path);
        match pull_request::parse(output.as_bytes()) {
            Some(summary) => (Some(summary), false),
            None => (None, pull_request::is_no_pull_request(&output)),
        }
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
            tab_statuses: BTreeMap::new(),
            previous: BTreeMap::new(),
            diff_stats: BTreeMap::new(),
            pull_requests: BTreeMap::new(),
            pull_request_checked: BTreeMap::new(),
            status_text: String::new(),
            diff_text: String::new(),
            base_ref: "HEAD".into(),
            fetch_before_create: false,
            search: String::new(),
            progress: None,
            notice_serial: 0,
            last_attention: BTreeMap::new(),
            dormant: BTreeSet::new(),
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

    /// "Stirro", or "Stirro (N waiting)" when N worktrees await input.
    pub fn title(&self) -> String {
        match self.waiting_count() {
            0 => "Stirro".into(),
            count => format!("Stirro ({count} waiting)"),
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
                    failures.push(format!("Could not read {root} ({message}). Fix or move the folder, or use Remove Repository from Stirro to forget it."));
                    self.failed_roots.insert(root);
                }
            }
        }
        self.background_error = (!failures.is_empty()).then(|| failures.join(" "));
        let mut dropped = Vec::new();
        if self.failed_roots.is_empty() {
            let listed: BTreeSet<String> = self.trees.values().flatten().map(|tree| tree.path.clone()).collect();
            let stale: Vec<String> = self.saved.tabs.keys().filter(|path| !listed.contains(*path)).cloned().collect();
            let had_stale = !stale.is_empty();
            for path in stale {
                if let Some(tabs) = self.saved.tabs.remove(&path) {
                    dropped.extend(tabs.iter().flat_map(|tab| tab.panes.iter().map(|pane| pane.id)));
                }
                if let Some(active) = self.saved.active_tabs.as_mut() {
                    active.remove(&path);
                }
            }
            if had_stale {
                self.save();
            }
        }
        let all: Vec<Worktree> = self.saved.roots.iter().flat_map(|root| self.trees.get(root).cloned().unwrap_or_default()).collect();
        let current_listed = self.selected.as_ref().is_some_and(|selected| all.iter().any(|tree| tree.path == selected.path));
        if !current_listed {
            let next = all.iter().find(|tree| Some(&tree.path) == self.saved.selected.as_ref()).or(all.first()).cloned();
            match next {
                // Stirro's own choice, not the user's: it opens no terminal in a worktree that has none.
                Some(tree) => self.select_with(tree, false),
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

    /// Called once at startup with the tmux sessions still running: saved panes without one wait
    /// until their worktree is selected, so a launch opens no shells in the other worktrees.
    pub fn hold_ended_panes(&mut self, live: &BTreeSet<String>) {
        self.dormant = self.all_pane_ids().into_iter().filter(|id| !live.contains(&crate::tmux::session_name(&id.upper()))).collect();
    }

    /// Saved panes that were not started, because nothing runs in them and their worktree was not selected yet.
    pub fn dormant_panes(&self) -> &BTreeSet<Id> {
        &self.dormant
    }

    /// Panes to start: only those of worktrees that were listed, without the ones on hold.
    pub fn spawnable_panes(&self) -> Vec<(String, PaneRecord)> {
        let listed: BTreeSet<&String> = self.trees.values().flatten().map(|tree| &tree.path).collect();
        self.all_panes().into_iter().filter(|(path, pane)| listed.contains(path) && !self.dormant.contains(&pane.id)).collect()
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

    /// Selects a worktree for the user. One that never had a terminal gets its first; one whose tabs
    /// were all closed stays without.
    pub fn select(&mut self, tree: Worktree) {
        self.select_with(tree, true);
    }

    fn select_with(&mut self, tree: Worktree, opens_terminal: bool) {
        if self.removing.contains(&tree.path) {
            return;
        }
        let path = tree.path.clone();
        if self.selected.as_ref().map(|current| current.path.as_str()) != Some(path.as_str()) {
            self.status_text.clear();
            self.diff_text.clear();
        }
        self.saved.selected = Some(path.clone());
        if opens_terminal {
            self.saved.tabs.entry(path.clone()).or_insert_with(|| vec![TabRecord::default_tab()]);
        }
        for pane in self.saved.tabs.get(&path).into_iter().flatten().flat_map(|tab| &tab.panes) {
            self.dormant.remove(&pane.id);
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
        self.add_tab_with(path, TabRecord::default_tab())
    }

    /// Adds a named tab whose single pane runs `command` once (a script tab when `script` is set).
    pub fn add_tab_named(&mut self, path: &str, name: &str, command: Option<String>, script: Option<Id>) -> Option<Id> {
        self.add_tab_with(path, TabRecord::named(name, command, script))
    }

    fn add_tab_with(&mut self, path: &str, tab: TabRecord) -> Option<Id> {
        if self.removing.contains(path) {
            return None;
        }
        if self.tabs(path).len() >= MAX_TABS_PER_WORKTREE {
            self.error = Some(format!("This worktree already has {MAX_TABS_PER_WORKTREE} tabs, the most Stirro can save. Close a tab first."));
            return None;
        }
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
        // The empty list stays: it says the user closed every terminal here.
        let last = tabs.last().map(|candidate| candidate.id);
        let active = self.saved.active_tabs.get_or_insert_with(BTreeMap::new);
        match last {
            Some(id) => active.insert(path.to_string(), id),
            None => active.remove(path),
        };
        self.save();
        panes
    }

    pub fn prepare_remove(&mut self, tree: &Worktree) -> Option<RemoveJob> {
        self.prepare_remove_with(tree, false, Vec::new())
    }

    /// Starts removing a worktree; with `delete_branch`, its branch is deleted afterwards if Git considers it merged.
    /// `ignored` are the ignored files the user agreed to delete.
    pub fn prepare_remove_with(&mut self, tree: &Worktree, delete_branch: bool, ignored: Vec<String>) -> Option<RemoveJob> {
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
        Some(RemoveJob { root, tree: tree.clone(), panes, delete_branch, ignored, backend: self.backend.clone() })
    }

    pub fn finish_remove(&mut self, job: &RemoveJob, outcome: RemoveOutcome) -> Vec<Id> {
        self.removing.remove(&job.tree.path);
        let path = job.tree.path.as_str();
        let branch = job.tree.branch.clone();
        let removed = matches!(outcome, RemoveOutcome::Removed | RemoveOutcome::RemovedWithBranch(_));
        match &outcome {
            RemoveOutcome::RemovedWithBranch(Ok(())) => self.show_notice(&format!("Removed the worktree and deleted branch “{branch}”.")),
            RemoveOutcome::RemovedWithBranch(Err(details)) => {
                self.error = Some(format!(
                    "The worktree was removed, but branch “{branch}” was kept because it has commits that are not merged. To delete it anyway, run git branch -D {} in a terminal.\n\nDetails: {}",
                    if branch.chars().all(|c| c.is_ascii_alphanumeric() || "/._-".contains(c)) { branch.clone() } else { tmux::quote(&branch) },
                    details.trim()
                ));
            }
            _ => {}
        }
        match outcome {
            _ if removed => {
                self.saved.tabs.remove(path);
                if let Some(active) = self.saved.active_tabs.as_mut() {
                    active.remove(path);
                }
                self.saved.pinned.remove(path);
                self.saved.archived.remove(path);
                if let Some(muted) = self.saved.muted_alerts.as_mut() {
                    muted.remove(path);
                }
                for order in self.saved.worktree_order.iter_mut().flat_map(|orders| orders.values_mut()) {
                    order.retain(|item| item != path);
                }
                self.diff_stats.remove(path);
                self.pull_requests.remove(path);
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
            RemoveOutcome::Removed | RemoveOutcome::RemovedWithBranch(_) => Vec::new(),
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
        if let Some(orders) = self.saved.worktree_order.as_mut() {
            orders.remove(&removal.root);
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
            Some(_) if self.progress.is_some() => {
                self.error = Some("A clone or fetch is already running. Wait for it or cancel it first.".into());
                None
            }
            Some(root) if !Workspace::is_folder(&root) => {
                Some(CreateJob { root, branch: branch.to_string(), base: self.base_ref.clone(), fetch: self.fetch_before_create })
            }
            _ => {
                self.error = Some("Select a Git repository first.".into());
                None
            }
        }
    }

    /// Returns the new checkout's path, or records the error. Says what was opened or copied.
    pub fn finish_create(&mut self, result: Result<Created, String>) -> Option<String> {
        match result {
            Ok(created) => {
                let mut parts = Vec::new();
                match created.existing.as_deref() {
                    Some("local") => parts.push("Opened the existing branch.".to_string()),
                    Some(remote) => parts.push(format!("Opened the branch from {remote}.")),
                    None => {}
                }
                match &created.included {
                    Ok(0) => {}
                    Ok(1) => parts.push("Copied 1 file named in .worktreeinclude.".into()),
                    Ok(count) => parts.push(format!("Copied {count} files named in .worktreeinclude.")),
                    Err(message) => self.error = Some(format!("The worktree was created, but copying the files named in .worktreeinclude stopped: {message}")),
                }
                if !parts.is_empty() {
                    self.show_notice(&parts.join(" "));
                }
                Some(created.path)
            }
            Err(message) if message == FETCH_CANCELLED => {
                self.show_notice(FETCH_CANCELLED);
                None
            }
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
        self.tab_statuses =
            self.saved.tabs.values().flatten().map(|tab| (tab.id, status::rollup(&tab.panes.iter().map(|pane| sample(pane.id)).collect::<Vec<_>>()))).collect();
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

    /// Whether the last sample saw a status that is not committed yet: a second look soon settles it.
    pub fn status_unsettled(&self) -> bool {
        self.previous != self.stable
    }

    /// A tab's status as of the last sample (TabStatusDot); Starting before the first sample.
    pub fn tab_status(&self, tab: Id) -> WorktreeStatus {
        self.tab_statuses.get(&tab).copied().unwrap_or(WorktreeStatus::Starting)
    }

    pub fn stable_status(&self, path: &str) -> WorktreeStatus {
        self.stable.get(path).copied().unwrap_or(WorktreeStatus::Idle)
    }

    /// Worktrees of a root in sidebar order: pinned first, then the user's own order when there is one
    /// (new worktrees after it), otherwise (with triage) by status, then branch name.
    pub fn visible_trees(&self, root: &str) -> Vec<Worktree> {
        let mut trees = self.sorted_trees(root);
        trees.retain(|tree| self.show_archived || !self.saved.archived.contains(&tree.path));
        trees
    }

    /// `visible_trees` with the archived worktrees in their places (Workspace.orderedTrees).
    fn sorted_trees(&self, root: &str) -> Vec<Worktree> {
        let mut trees = self.trees.get(root).cloned().unwrap_or_default();
        let manual = self.saved.worktree_order.as_ref().and_then(|orders| orders.get(root));
        trees.sort_by(|a, b| {
            let (pinned_a, pinned_b) = (self.saved.pinned.contains(&a.path), self.saved.pinned.contains(&b.path));
            if pinned_a != pinned_b {
                return pinned_b.cmp(&pinned_a);
            }
            if let Some(order) = manual {
                let place = |path: &String| order.iter().position(|item| item == path).unwrap_or(usize::MAX);
                let (place_a, place_b) = (place(&a.path), place(&b.path));
                if place_a != place_b {
                    return place_a.cmp(&place_b);
                }
            } else if self.triage_sort {
                let (rank_a, rank_b) = (self.stable_status(&a.path).sort_rank(), self.stable_status(&b.path).sort_rank());
                if rank_a != rank_b {
                    return rank_a.cmp(&rank_b);
                }
            }
            standard_compare(&a.branch, &b.branch)
        });
        trees
    }

    /// The worktree after the selected one in sidebar order that needs attention (failed, awaiting input or finished), wrapping.
    pub fn next_attention(&self, sample: &dyn Fn(Id) -> PaneSample) -> Option<Worktree> {
        let ordered: Vec<Worktree> = self.saved.roots.iter().flat_map(|root| self.visible_trees(root)).collect();
        let attention: Vec<Worktree> = ordered.into_iter().filter(|tree| self.status_for(&tree.path, sample).needs_attention()).collect();
        if attention.is_empty() {
            return None;
        }
        let current = self.selected.as_ref().and_then(|selected| attention.iter().position(|tree| tree.path == selected.path));
        Some(attention[current.map(|index| index + 1).unwrap_or(0) % attention.len()].clone())
    }
}

/// How often a worktree's pull request is looked up, and how many per poll (the Mac's values).
pub const PULL_REQUEST_INTERVAL: Duration = Duration::from_secs(300);
pub const PULL_REQUESTS_PER_POLL: usize = 3;

impl Workspace {
    /// A short confirmation; the window clears it after a few seconds unless a newer one replaced it.
    pub fn show_notice(&mut self, text: &str) {
        self.notice = Some(text.to_string());
        self.notice_serial += 1;
    }

    pub fn notice_serial(&self) -> u64 {
        self.notice_serial
    }

    /// Clears the notice if it is still the one with `serial`.
    pub fn clear_notice(&mut self, serial: u64) {
        if self.notice_serial == serial {
            self.notice = None;
        }
    }

    pub fn tree_for_path(&self, path: &str) -> Option<Worktree> {
        self.trees.values().flatten().find(|tree| tree.path == path).cloned()
    }

    /// The New worktree dialog's base line: `base_ref`, and with HEAD the main checkout's branch ("HEAD (main)").
    pub fn base_label(&self, base_ref: &str) -> String {
        let branch = (base_ref == "HEAD")
            .then(|| self.selected_root())
            .flatten()
            .and_then(|root| self.trees.get(&root).and_then(|trees| trees.iter().find(|tree| tree.path == root)).map(|tree| tree.branch.clone()))
            .filter(|branch| !branch.is_empty());
        match branch {
            Some(branch) => format!("{base_ref} ({branch})"),
            None => base_ref.to_string(),
        }
    }

    /// The repository or folder of the selected worktree.
    pub fn selected_root(&self) -> Option<String> {
        self.selected.as_ref().and_then(|tree| self.root_for(tree))
    }

    pub fn active_tab(&self, path: &str) -> Option<&TabRecord> {
        let id = self.active_tab_id(path)?;
        self.tabs(path).iter().find(|tab| tab.id == id)
    }

    /// Every worktree in sidebar order across repositories (Ctrl+1–9 and the palette).
    pub fn ordered_trees(&self) -> Vec<Worktree> {
        self.saved.roots.iter().flat_map(|root| self.visible_trees(root)).collect()
    }

    /// Selects the `index`th worktree in sidebar order (0-based). False when there is none.
    pub fn select_index(&mut self, index: usize) -> bool {
        match self.ordered_trees().get(index).cloned() {
            Some(tree) => {
                self.select(tree);
                true
            }
            None => false,
        }
    }

    // MARK: Tabs

    pub fn rename_tab(&mut self, path: &str, tab: Id, name: &str) -> bool {
        let name = name.trim();
        let Some(record) = self.saved.tabs.get_mut(path).and_then(|tabs| tabs.iter_mut().find(|candidate| candidate.id == tab)) else { return false };
        if name.is_empty() {
            return false;
        }
        record.name = name.to_string();
        self.save();
        true
    }

    /// Swaps a tab with its neighbour (`offset` -1 or 1).
    pub fn move_tab(&mut self, path: &str, tab: Id, offset: isize) -> bool {
        let Some(tabs) = self.saved.tabs.get_mut(path) else { return false };
        let Some(index) = tabs.iter().position(|candidate| candidate.id == tab) else { return false };
        let target = index as isize + offset;
        if target < 0 || target as usize >= tabs.len() {
            return false;
        }
        tabs.swap(index, target as usize);
        self.save();
        true
    }

    // MARK: Splits

    /// Adds a pane beside `focused` (or the last pane): `vertical` splits left / right. Returns the new pane.
    pub fn split(&mut self, path: &str, tab: Id, focused: Option<Id>, vertical: bool) -> Option<Id> {
        if self.removing.contains(path) {
            return None;
        }
        let index = self.saved.tabs.get(path)?.iter().position(|candidate| candidate.id == tab)?;
        let record = self.saved.tabs[path][index].clone();
        if record.panes.len() >= 64 {
            self.error = Some("This tab has reached its 64-pane limit.".into());
            return None;
        }
        let Some(last) = record.panes.last() else {
            self.error = Some("This tab has no terminal panes.".into());
            return None;
        };
        let target = focused.filter(|id| record.panes.iter().any(|pane| pane.id == *id)).unwrap_or(last.id);
        let layout = record.effective_layout()?;
        let pane = PaneRecord::new();
        let id = pane.id;
        let mut candidate = self.saved.clone();
        let changed = &mut candidate.tabs.get_mut(path)?[index];
        changed.layout = Some(layout.inserting(id, target, vertical));
        changed.panes.push(pane);
        match candidate.validate() {
            Ok(()) => {
                self.saved = candidate;
                self.save();
                Some(id)
            }
            Err(message) => {
                self.error = Some(message);
                None
            }
        }
    }

    /// Starts closing one pane of a split tab: its session is ended by the job. None for the last pane.
    pub fn prepare_close_pane(&mut self, path: &str, tab: Id, pane: Id) -> Option<EndJob> {
        if self.removing.contains(path) || self.closing.contains(&tab) {
            return None;
        }
        self.saved.tabs.get(path)?.iter().find(|candidate| candidate.id == tab)?.removing_pane(pane)?;
        self.closing.insert(tab);
        Some(EndJob { backend: self.backend.clone(), panes: vec![pane] })
    }

    /// Finishes closing a pane; re-reads the tab, which may have changed meanwhile. Returns the pane to drop.
    pub fn finish_close_pane(&mut self, path: &str, tab: Id, pane: Id, result: Result<(), String>) -> Vec<Id> {
        self.closing.remove(&tab);
        if let Err(message) = result {
            self.error = Some(format!("Could not close this split: {message}"));
            return Vec::new();
        }
        if self.removing.contains(path) {
            return Vec::new();
        }
        let Some(tabs) = self.saved.tabs.get_mut(path) else { return Vec::new() };
        let Some(index) = tabs.iter().position(|candidate| candidate.id == tab) else { return Vec::new() };
        let Some(remaining) = tabs[index].removing_pane(pane) else { return Vec::new() };
        tabs[index] = remaining;
        self.save();
        vec![pane]
    }

    // MARK: Scripts

    pub fn available_scripts(&self) -> Vec<ScriptRecord> {
        scripts::available(&self.saved.scripts, self.selected_root().as_deref())
    }

    pub fn primary_script(&self) -> Option<ScriptRecord> {
        scripts::primary(&self.saved.scripts, self.selected_root().as_deref())
    }

    /// Runs a script in the selected worktree: an existing tab for it is shown, otherwise a new one starts.
    pub fn run_script(&mut self, id: Id) -> Option<Id> {
        let script = self.available_scripts().into_iter().find(|script| script.id == id);
        let (Some(path), Some(script)) = (self.selected.as_ref().map(|tree| tree.path.clone()), script) else {
            self.error = Some("Select a workspace that can run this script.".into());
            return None;
        };
        if script.command.trim().is_empty() {
            self.error = Some("Enter a command in Settings → Scripts first.".into());
            return None;
        }
        if let Some(tab) = self.tabs(&path).iter().find(|tab| tab.script_id == Some(id)).map(|tab| tab.id) {
            self.switch_tab(&path, tab);
            return Some(tab);
        }
        self.add_tab_named(&path, &script.name, Some(script.command.clone()), Some(script.id))
    }

    /// Opens one tab per Setup script in the selected (new) worktree. Returns how many started.
    pub fn run_setup_scripts(&mut self, root: &str) -> usize {
        let Some(path) = self.selected.as_ref().map(|tree| tree.path.clone()) else { return 0 };
        scripts::setup(&self.saved.scripts, root)
            .into_iter()
            .filter(|script| self.add_tab_named(&path, &script.name, Some(script.command.clone()), Some(script.id)).is_some())
            .count()
    }

    /// The tab of the selected worktree's primary script, if it has one open.
    pub fn primary_script_tab(&self) -> Option<(String, Id)> {
        let path = self.selected.as_ref()?.path.clone();
        let script = self.primary_script()?;
        let tab = self.tabs(&path).iter().find(|tab| tab.script_id == Some(script.id))?.id;
        Some((path, tab))
    }

    /// Ends a script tab's sessions; the tab stays, showing that it ended.
    pub fn prepare_stop_script(&mut self, path: &str, tab: Id) -> Option<EndJob> {
        let record = self.tabs(path).iter().find(|candidate| candidate.id == tab && candidate.script_id.is_some())?;
        Some(EndJob { backend: self.backend.clone(), panes: record.panes.iter().map(|pane| pane.id).collect() })
    }

    /// Starts restarting a script tab: refused when the script was removed or has no command.
    pub fn prepare_restart_script(&mut self, path: &str, tab: Id) -> Option<RestartJob> {
        let record = self.tabs(path).iter().find(|candidate| candidate.id == tab)?.clone();
        let script = record.script_id.and_then(|id| self.available_scripts().into_iter().find(|script| script.id == id));
        let script = match script {
            Some(script) if !script.command.trim().is_empty() && !self.removing.contains(path) && !self.closing.contains(&tab) => script,
            _ => {
                self.error = Some("This script was removed or is unavailable. Add it in Settings → Scripts.".into());
                return None;
            }
        };
        self.closing.insert(tab);
        Some(RestartJob {
            path: path.to_string(),
            tab,
            script,
            end: EndJob { backend: self.backend.clone(), panes: record.panes.iter().map(|pane| pane.id).collect() },
        })
    }

    /// Replaces the script tab with a fresh run. Returns the old panes to drop.
    pub fn finish_restart_script(&mut self, job: &RestartJob, result: Result<(), String>) -> Vec<Id> {
        self.closing.remove(&job.tab);
        if let Err(message) = result {
            self.error = Some(format!("Could not restart this script: {message}"));
            return Vec::new();
        }
        if self.removing.contains(&job.path) {
            return Vec::new();
        }
        let Some(tabs) = self.saved.tabs.get_mut(&job.path) else { return Vec::new() };
        let Some(index) = tabs.iter().position(|candidate| candidate.id == job.tab) else { return Vec::new() };
        let old: Vec<Id> = tabs[index].panes.iter().map(|pane| pane.id).collect();
        let replacement = TabRecord::named(&job.script.name, Some(job.script.command.clone()), Some(job.script.id));
        let id = replacement.id;
        tabs[index] = replacement;
        self.saved.active_tabs.get_or_insert_with(BTreeMap::new).insert(job.path.clone(), id);
        self.save();
        old
    }

    /// Adds or replaces a saved script. `repository_only` scopes it to its root or the selected one.
    pub fn store_script(&mut self, mut script: ScriptRecord, repository_only: bool) -> Result<(), String> {
        let root = script.root.clone().or_else(|| self.selected_root());
        if let Some(problem) = scripts::editor_problem(&script.name, &script.command, repository_only, root.as_deref()) {
            return Err(problem.into());
        }
        script.name = script.name.trim().to_string();
        script.root = if repository_only { root } else { None };
        match self.saved.scripts.iter().position(|existing| existing.id == script.id) {
            Some(index) => self.saved.scripts[index] = script,
            None => self.saved.scripts.push(script),
        }
        self.save();
        Ok(())
    }

    pub fn remove_script(&mut self, id: Id) {
        self.saved.scripts.retain(|script| script.id != id);
        self.save();
    }

    /// Moves a saved script one place earlier.
    pub fn move_script_up(&mut self, id: Id) {
        if let Some(index) = self.saved.scripts.iter().position(|script| script.id == id).filter(|index| *index > 0) {
            self.saved.scripts.swap(index, index - 1);
            self.save();
        }
    }

    /// Replaces `root`'s scripts with a reviewed `stirro.json` import.
    pub fn import_scripts(&mut self, root: &str, imported: Vec<ScriptRecord>) {
        scripts::import(&mut self.saved.scripts, root, imported);
        self.save();
    }

    // MARK: Sidebar order

    /// Moves a repository to where `target` is in the sidebar.
    pub fn move_root(&mut self, root: &str, target: &str) -> bool {
        let Some(order) = moving(root, target, &self.saved.roots) else { return false };
        self.saved.roots = order;
        self.save();
        true
    }

    /// Worktrees move only within their repository and their pinned or unpinned group.
    pub fn can_move_tree(&self, path: &str, target: &str, root: &str) -> bool {
        let listed = |wanted: &str| self.trees.get(root).is_some_and(|trees| trees.iter().any(|tree| tree.path == wanted));
        path != target && listed(path) && listed(target) && self.saved.pinned.contains(path) == self.saved.pinned.contains(target)
    }

    /// Moves a worktree to where `target` is. Switches the repository to manual order: attention no longer moves its rows.
    pub fn move_tree(&mut self, path: &str, target: &str, root: &str) -> bool {
        if !self.can_move_tree(path, target, root) {
            return false;
        }
        let current: Vec<String> = self.sorted_trees(root).into_iter().map(|tree| tree.path).collect();
        let Some(order) = moving(path, target, &current) else { return false };
        self.saved.worktree_order.get_or_insert_with(BTreeMap::new).insert(root.to_string(), order);
        self.save();
        true
    }

    /// Whether the user has put this repository's worktrees in their own order.
    pub fn has_manual_order(&self, root: &str) -> bool {
        self.saved.worktree_order.as_ref().is_some_and(|orders| orders.contains_key(root))
    }

    /// Back to the automatic order.
    pub fn reset_tree_order(&mut self, root: &str) {
        if let Some(orders) = self.saved.worktree_order.as_mut() {
            orders.remove(root);
        }
        self.save();
    }

    /// The repository `offset` places away, or None at the ends of the sidebar.
    pub fn root_neighbor(&self, root: &str, offset: isize) -> Option<String> {
        let index = self.saved.roots.iter().position(|candidate| candidate == root)?;
        self.saved.roots.get(index.checked_add_signed(offset)?).cloned()
    }

    /// The visible worktree `offset` places away that this one can swap with, or None at the end of its group.
    pub fn tree_neighbor(&self, path: &str, root: &str, offset: isize) -> Option<String> {
        let trees = self.visible_trees(root);
        let index = trees.iter().position(|tree| tree.path == path)?;
        let target = trees.get(index.checked_add_signed(offset)?)?.path.clone();
        self.can_move_tree(path, &target, root).then_some(target)
    }

    /// Moves a repository one place up (-1) or down (1).
    pub fn move_root_by(&mut self, root: &str, offset: isize) -> bool {
        self.root_neighbor(root, offset).is_some_and(|target| self.move_root(root, &target))
    }

    /// Moves a worktree one place up (-1) or down (1) among its visible neighbours.
    pub fn move_tree_by(&mut self, path: &str, offset: isize) -> bool {
        let Some(root) = self.tree_for_path(path).and_then(|tree| self.root_for(&tree)) else { return false };
        self.tree_neighbor(path, &root, offset).is_some_and(|target| self.move_tree(path, &target, &root))
    }

    // MARK: Pin, archive, mute, collapse

    fn toggle(set: &mut BTreeSet<String>, path: &str) {
        if !set.insert(path.to_string()) {
            set.remove(path);
        }
    }

    pub fn toggle_pin(&mut self, path: &str) {
        Workspace::toggle(&mut self.saved.pinned, path);
        self.save();
    }

    pub fn toggle_archive(&mut self, path: &str) {
        Workspace::toggle(&mut self.saved.archived, path);
        self.save();
    }

    pub fn is_muted(&self, path: &str) -> bool {
        self.saved.muted_alerts.as_ref().is_some_and(|muted| muted.contains(path))
    }

    pub fn toggle_mute(&mut self, path: &str) {
        let mut muted = self.saved.muted_alerts.take().unwrap_or_default();
        Workspace::toggle(&mut muted, path);
        self.saved.muted_alerts = (!muted.is_empty()).then_some(muted);
        self.save();
    }

    pub fn is_collapsed(&self, root: &str) -> bool {
        self.saved.collapsed_roots.as_ref().is_some_and(|collapsed| collapsed.contains(root))
    }

    pub fn toggle_collapsed(&mut self, root: &str) {
        let mut collapsed = self.saved.collapsed_roots.take().unwrap_or_default();
        Workspace::toggle(&mut collapsed, root);
        self.saved.collapsed_roots = Some(collapsed);
        self.save();
    }

    // MARK: Rename

    pub fn prepare_rename(&mut self, path: &str, branch: &str) -> Option<RenameJob> {
        let branch = branch.trim();
        if let Some(problem) = git::branch_name_problem(branch).or_else(|| branch.is_empty().then(|| "Enter a branch name.".to_string())) {
            self.error = Some(problem);
            return None;
        }
        self.tree_for_path(path)?;
        Some(RenameJob { path: path.to_string(), branch: branch.to_string() })
    }

    pub fn finish_rename(&mut self, result: Result<(), String>) {
        if let Err(message) = result {
            self.error = Some(message);
        }
    }

    // MARK: Reset and quit

    /// Every saved pane id.
    pub fn all_pane_ids(&self) -> Vec<Id> {
        self.all_panes().into_iter().map(|(_, pane)| pane.id).collect()
    }

    /// Deletes the saved workspace and its backup (and the recovery copy when asked), then starts
    /// empty. Files and worktrees are not touched. Returns the panes whose terminals should be
    /// detached; their tmux sessions keep running, as on the Mac.
    pub fn reset_metadata(&mut self, delete_recovery_copy: bool) -> Vec<Id> {
        let panes = self.all_pane_ids();
        self.store.reset(delete_recovery_copy);
        self.saved = SavedWorkspace::new();
        self.selected = None;
        self.trees.clear();
        self.failed_roots.clear();
        self.stable.clear();
        self.previous.clear();
        self.diff_stats.clear();
        self.pull_requests.clear();
        self.background_error = None;
        self.storage_blocked = false;
        self.save();
        panes
    }

    pub fn has_recovery_copy(&self) -> bool {
        self.store.unreadable_path().exists()
    }

    // MARK: Waiting-for-input alerts

    pub fn waiting_paths(&self) -> BTreeSet<String> {
        self.stable.iter().filter(|(_, status)| **status == WorktreeStatus::AwaitingInput).map(|(path, _)| path.clone()).collect()
    }

    /// After a status sample: worktrees that now need the user and why (to notify), and those that no
    /// longer do (to withdraw). `focused` is the selected worktree while the window is active.
    pub fn attention_update(&mut self, focused: Option<&str>) -> (Vec<(String, AttentionKind)>, Vec<String>) {
        let current: BTreeMap<String, AttentionKind> =
            self.stable.iter().filter_map(|(path, status)| Some((path.clone(), AttentionKind::of(*status)?))).collect();
        let muted = self.saved.muted_alerts.clone().unwrap_or_default();
        let of = |all: &BTreeMap<String, AttentionKind>, kind| all.iter().filter(|(_, k)| **k == kind).map(|(path, _)| path.clone()).collect::<BTreeSet<_>>();
        let arrivals = AttentionKind::ALL
            .iter()
            .flat_map(|kind| {
                let new = crate::attention::newly_waiting(&of(&self.last_attention, *kind), &of(&current, *kind), &muted, focused);
                new.into_iter().map(|path| (path, *kind))
            })
            .collect();
        let answered = self.last_attention.keys().filter(|path| !current.contains_key(*path)).cloned().collect();
        self.last_attention = current;
        (arrivals, answered)
    }

    /// The repository name of a worktree, for notifications.
    pub fn repository_name(&self, path: &str) -> String {
        let root = self.tree_for_path(path).and_then(|tree| self.root_for(&tree)).unwrap_or_else(|| path.to_string());
        basename(&root)
    }

    // MARK: Sidebar data

    /// Worktree paths whose uncommitted work the sidebar shows.
    pub fn visible_paths(&self) -> Vec<String> {
        self.ordered_trees().into_iter().map(|tree| tree.path).collect()
    }

    /// Applies the summaries of the `checked` worktrees (none: clean) and keeps the others that are
    /// still listed. Returns the paths whose summary changed.
    pub fn apply_diff_stats(&mut self, checked: &[String], stats: &BTreeMap<String, DiffSummary>) -> BTreeSet<String> {
        let listed: BTreeSet<String> = self.visible_paths().into_iter().collect();
        self.diff_stats.retain(|path, _| listed.contains(path));
        let mut changed = BTreeSet::new();
        for path in checked.iter().filter(|path| listed.contains(*path)) {
            let new = stats.get(path).copied();
            if self.diff_stats.get(path).copied() != new {
                changed.insert(path.clone());
                match new {
                    Some(summary) => self.diff_stats.insert(path.clone(), summary),
                    None => self.diff_stats.remove(path),
                };
            }
        }
        changed
    }

    /// What the worktree at `path` is compared with; None for a plain folder.
    pub fn base_for(&self, path: &str) -> Option<Base> {
        let root = self.root_for(&self.tree_for_path(path)?)?;
        (!Workspace::is_folder(&root)).then(|| Base { root, reference: self.base_ref.clone() })
    }

    /// Up to three worktrees due for a pull request lookup; each is marked as checked now.
    pub fn pull_requests_due(&mut self, now: Instant) -> Vec<PullRequestLookup> {
        let worktrees: Vec<(String, String)> = self
            .saved
            .roots
            .iter()
            .filter(|root| !Workspace::is_folder(root))
            .flat_map(|root| self.visible_trees(root))
            .map(|tree| (tree.path, tree.branch))
            .collect();
        let due = pull_request::due(&worktrees, &self.pull_request_checked, now, PULL_REQUEST_INTERVAL, PULL_REQUESTS_PER_POLL);
        due.into_iter()
            .filter_map(|path| {
                let branch = worktrees.iter().find(|(candidate, _)| *candidate == path)?.1.clone();
                self.pull_request_checked.insert(path.clone(), now);
                Some(PullRequestLookup { path, branch })
            })
            .collect()
    }

    /// Applies a lookup: a summary replaces the last one; "no pull request" removes it; a failure keeps it.
    pub fn apply_pull_request(&mut self, path: &str, result: (Option<pull_request::Summary>, bool)) {
        match result {
            (Some(summary), _) => {
                self.pull_requests.insert(path.to_string(), summary);
            }
            (None, true) => {
                self.pull_requests.remove(path);
            }
            (None, false) => {}
        }
    }

    pub fn forget_pull_requests(&mut self) {
        self.pull_requests.clear();
        self.pull_request_checked.clear();
    }

    /// Applies the Changes view's text, publishing only what changed.
    pub fn apply_changes(&mut self, path: &str, result: Result<(String, Option<String>), String>) {
        if self.selected.as_ref().map(|tree| tree.path.as_str()) != Some(path) {
            return;
        }
        match result {
            Ok((status, diff)) => {
                self.status_text = status;
                if let Some(diff) = diff {
                    self.diff_text = diff;
                }
            }
            Err(message) => self.background_error = Some(format!("Background changes refresh failed: {}", message.trim())),
        }
    }

    // MARK: stirro:// links

    /// Applies a link to the listed workspace (Workspace.handleURL). Adding an unknown folder or
    /// creating a worktree is returned for confirmation instead of done.
    pub fn apply_link(&mut self, link: &Link) -> LinkAction {
        let path = match link {
            Link::Select { path } => Some(path.clone()),
            Link::NewTab { path } | Link::Split { path, .. } | Link::NewWorktree { path, .. } => path.clone(),
            Link::Open { .. } => None,
        };
        if let Some(path) = path {
            if !self.select_path(&path) {
                self.error = Some("That worktree is not in this workspace.".into());
                return LinkAction::Done;
            }
        }
        match link {
            Link::Open { path } => {
                let standardized = deeplink::standardized(path);
                let candidates = [path.clone(), standardized.clone()];
                if let Some(tree) = self.trees.values().flatten().find(|tree| candidates.contains(&tree.path)).cloned() {
                    self.select(tree);
                    LinkAction::Done
                } else if let Some(root) = self.saved.roots.iter().find(|root| candidates.contains(root)).cloned() {
                    LinkAction::Relist(root)
                } else {
                    LinkAction::ConfirmAdd(standardized)
                }
            }
            Link::Select { .. } => LinkAction::Done,
            Link::NewTab { .. } => {
                let selected = self.selected.as_ref().map(|tree| tree.path.clone());
                match selected {
                    Some(path) => {
                        self.add_tab(&path);
                        LinkAction::Changed
                    }
                    None => LinkAction::Done,
                }
            }
            Link::Split { vertical, .. } => {
                let target = self.selected.as_ref().and_then(|tree| self.active_tab_id(&tree.path).map(|tab| (tree.path.clone(), tab)));
                if let Some((path, tab)) = target {
                    self.split(&path, tab, None, *vertical);
                }
                LinkAction::Changed
            }
            Link::NewWorktree { branch, .. } => match self.selected.as_ref() {
                Some(tree) => LinkAction::ConfirmNewWorktree { branch: branch.clone(), path: tree.path.clone() },
                None => LinkAction::Done,
            },
        }
    }

    /// The layout of a tab for display (the saved one, or its panes chained).
    pub fn layout_of(&self, path: &str, tab: Id) -> Option<SplitNode> {
        self.tabs(path).iter().find(|candidate| candidate.id == tab)?.effective_layout()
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

/// The state a freshly created pane is in, used by sample closures in tests and in stirro-gtk.
pub fn sample_for(state: Option<TerminalState>, prompt_on_screen: bool) -> PaneSample {
    PaneSample { state, prompt_on_screen, ..PaneSample::default() }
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
    } else if lower.contains("uncommitted")
        || lower.contains("not confirmed for deletion")
        || lower.contains("locked")
        || lower.contains("main checkout")
        || lower.contains("no longer registered")
    {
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
            "Stirro couldn't reach the server. Check your network connection, then try again.",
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
        assert!(explain("fatal: could not resolve host: x").starts_with("Stirro couldn't reach the server."));
    }
}
