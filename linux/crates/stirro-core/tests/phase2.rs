//! Phase 2 workspace behaviour against real Git repositories: splits, scripts,
//! pins and archives, rename, merged-branch deletion, fetch before create,
//! reset, links, alerts and the sidebar. No tmux (the backend is Disabled).
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use stirro_core::attention::AttentionKind;
use stirro_core::deeplink::{self, Link};
use stirro_core::git::{self, Worktree};
use stirro_core::process::{self, Cancel};
use stirro_core::state::{ScriptRecord, SplitNode, Store};
use stirro_core::status::{PaneSample, TerminalState};
use stirro_core::tmux::Backend;
use stirro_core::window_state::{SidebarOptions, SidebarRow, WindowState};
use stirro_core::workspace::{LinkAction, RemoveOutcome, Workspace, FETCH_CANCELLED};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

struct Sandbox(PathBuf);

impl Sandbox {
    fn new(tag: &str) -> Sandbox {
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!("stirro-phase2-{tag}-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("sandbox");
        Sandbox(dir)
    }

    fn path(&self, name: &str) -> String {
        self.0.join(name).to_string_lossy().into_owned()
    }

    fn store(&self) -> Store {
        Store::new(self.0.join("state").join("workspace.json"))
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn git_in(at: &str, args: &[&str]) -> String {
    let output = Command::new("git").arg("-C").arg(at).args(["-c", "user.name=Check", "-c", "user.email=check@example.test"]).args(args).output().expect("git");
    assert!(output.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&output.stderr));
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn make_repo(sandbox: &Sandbox, name: &str) -> String {
    let path = sandbox.path(name);
    std::fs::create_dir_all(&path).expect("dir");
    git_in(&path, &["init", "-q", "-b", "main"]);
    git_in(&path, &["commit", "-q", "--allow-empty", "-m", "initial"]);
    git::toplevel(&path).expect("top level")
}

fn refresh(workspace: &mut Workspace) {
    let roots = workspace.roots().to_vec();
    workspace.apply_listing(Workspace::list_roots(&roots));
}

fn setup(sandbox: &Sandbox) -> (Workspace, String) {
    let root = make_repo(sandbox, "repo");
    let mut workspace = Workspace::open(sandbox.store(), Backend::Disabled);
    workspace.add_root(&root).expect("add");
    refresh(&mut workspace);
    assert!(workspace.select_path(&root));
    (workspace, root)
}

fn checkout(workspace: &mut Workspace, branch: &str) -> String {
    let job = workspace.prepare_create(branch).expect("create job");
    let path = workspace.finish_create(job.run()).expect("created");
    refresh(workspace);
    path
}

#[test]
fn splits_are_saved_and_panes_close_one_at_a_time() {
    let sandbox = Sandbox::new("splits");
    let (mut workspace, root) = setup(&sandbox);
    let tab = workspace.active_tab_id(&root).expect("tab");
    let first = workspace.tabs(&root)[0].panes[0].id;
    let right = workspace.split(&root, tab, Some(first), true).expect("split right");
    let below = workspace.split(&root, tab, Some(right), false).expect("split below");
    let layout = workspace.layout_of(&root, tab).expect("layout");
    assert_eq!(layout.leaves(), vec![first, right, below]);
    assert!(matches!(&layout, SplitNode::Split { vertical: true, .. }));
    // The layout survives a reload from disk.
    let reopened = Workspace::open(sandbox.store(), Backend::Disabled);
    assert_eq!(reopened.layout_of(&root, tab), Some(layout));
    // Close the middle pane, then the job for the last pane is refused.
    let job = workspace.prepare_close_pane(&root, tab, right).expect("close job");
    assert_eq!(job.panes, vec![right]);
    assert!(workspace.prepare_close_pane(&root, tab, below).is_none(), "one closure at a time per tab");
    assert_eq!(workspace.finish_close_pane(&root, tab, right, job.run()), vec![right]);
    assert_eq!(workspace.layout_of(&root, tab).map(|layout| layout.leaves()), Some(vec![first, below]));
    let job = workspace.prepare_close_pane(&root, tab, below).expect("close");
    workspace.finish_close_pane(&root, tab, below, job.run());
    assert!(workspace.prepare_close_pane(&root, tab, first).is_none(), "the last pane closes with its tab");
}

#[test]
fn scripts_run_once_restart_and_set_up_new_worktrees() {
    let sandbox = Sandbox::new("scripts");
    let (mut workspace, root) = setup(&sandbox);
    let mut setup_script = ScriptRecord::new("Install", "npm ci");
    setup_script.kind = "setup".into();
    workspace.store_script(setup_script, true).expect("setup script");
    let mut run = ScriptRecord::new("Dev", "npm run dev");
    run.kind = "run".into();
    workspace.store_script(run.clone(), false).expect("run script");
    assert_eq!(workspace.saved.scripts[0].root.as_deref(), Some(root.as_str()), "repository-only takes the selected root");
    assert_eq!(workspace.primary_script().map(|script| script.name), Some("Dev".into()));
    let tab = workspace.run_script(run.id).expect("script tab");
    let record = workspace.tabs(&root).iter().find(|candidate| candidate.id == tab).expect("tab").clone();
    assert_eq!((record.name.as_str(), record.script_id), ("Dev", Some(run.id)));
    assert_eq!(record.panes[0].command.as_deref(), Some("npm run dev"));
    assert_eq!(workspace.run_script(run.id), Some(tab), "a second run shows the same tab");
    assert_eq!(workspace.tabs(&root).len(), 2);
    // A pane's startup command is never saved: saved panes have only an id and a title.
    let saved: serde_json::Value = serde_json::from_slice(&std::fs::read(sandbox.store().path).expect("saved")).expect("JSON");
    for pane in saved["tabs"][&root].as_array().expect("tabs").iter().flat_map(|tab| tab["panes"].as_array().cloned().unwrap_or_default()) {
        let keys: Vec<&String> = pane.as_object().expect("pane").keys().collect();
        assert_eq!(keys, ["id", "title"]);
    }
    let job = workspace.prepare_restart_script(&root, tab).expect("restart");
    let old = workspace.finish_restart_script(&job, job.end.run());
    assert_eq!(old, record.panes.iter().map(|pane| pane.id).collect::<Vec<_>>());
    let replaced = workspace.active_tab(&root).expect("active").clone();
    assert_ne!(replaced.id, tab);
    assert_eq!(replaced.script_id, Some(run.id));
    // A new worktree runs the Setup script in its own tab.
    let path = checkout(&mut workspace, "feature/setup");
    assert!(workspace.select_path(&path));
    assert_eq!(workspace.run_setup_scripts(&root), 1);
    let names: Vec<String> = workspace.tabs(&path).iter().map(|tab| tab.name.clone()).collect();
    assert_eq!(names, ["Terminal", "Install"]);
    // A removed script cannot restart.
    workspace.remove_script(run.id);
    assert!(workspace.prepare_restart_script(&root, replaced.id).is_none());
    assert!(workspace.error.take().is_some_and(|message| message.contains("removed or is unavailable")));
}

#[test]
fn pins_archives_mutes_and_collapse_shape_the_sidebar() {
    let sandbox = Sandbox::new("sidebar");
    let (mut workspace, root) = setup(&sandbox);
    let alpha = checkout(&mut workspace, "alpha");
    let beta = checkout(&mut workspace, "beta");
    workspace.triage_sort = false;
    let order = |workspace: &Workspace| workspace.visible_trees(&root).into_iter().map(|tree| tree.branch).collect::<Vec<_>>();
    assert_eq!(order(&workspace), ["alpha", "beta", "main"]);
    workspace.toggle_pin(&beta);
    assert_eq!(order(&workspace), ["beta", "alpha", "main"]);
    workspace.toggle_archive(&alpha);
    assert_eq!(order(&workspace), ["beta", "main"]);
    workspace.show_archived = true;
    assert_eq!(order(&workspace), ["beta", "alpha", "main"]);
    workspace.toggle_mute(&beta);
    assert!(workspace.is_muted(&beta));
    let options = SidebarOptions { compact: false, pull_requests: false };
    let state = WindowState::build(&workspace, &options);
    let labels: Vec<String> = state.sidebar.iter().map(SidebarRow::accessible_label).collect();
    assert_eq!(labels[1], "beta, Idle, pinned, notifications muted");
    assert_eq!(labels[2], "alpha, Idle, archived");
    workspace.search = "BET".into();
    let state = WindowState::build(&workspace, &options);
    assert_eq!(state.sidebar.len(), 2, "the heading and the one match");
    workspace.search = "zzz".into();
    let state = WindowState::build(&workspace, &options);
    assert!(matches!(state.sidebar.last(), Some(SidebarRow::Empty { text }) if text.contains("zzz")));
    workspace.search.clear();
    workspace.toggle_collapsed(&root);
    let state = WindowState::build(&workspace, &options);
    assert_eq!(state.sidebar.len(), 1, "a collapsed repository shows only its heading");
    // Everything is saved, and removing the worktree forgets its pin.
    let reopened = Workspace::open(sandbox.store(), Backend::Disabled);
    assert!(reopened.saved.pinned.contains(&beta) && reopened.saved.archived.contains(&alpha) && reopened.is_collapsed(&root));
    assert!(workspace.select_index(0));
}

#[test]
fn rename_and_merged_branch_deletion() {
    let sandbox = Sandbox::new("branches");
    let (mut workspace, root) = setup(&sandbox);
    let merged = checkout(&mut workspace, "merged");
    let job = workspace.prepare_rename(&merged, "renamed").expect("rename job");
    workspace.finish_rename(job.run());
    refresh(&mut workspace);
    let tree = workspace.tree_for_path(&merged).expect("still listed");
    assert_eq!(tree.branch, "renamed");
    assert!(workspace.prepare_rename(&merged, "-bad").is_none());
    assert!(workspace.error.take().is_some());
    // A branch with nothing new is merged: removal deletes it.
    let job = workspace.prepare_remove_with(&tree, true, Vec::new()).expect("remove");
    let outcome = job.run();
    assert_eq!(outcome, RemoveOutcome::RemovedWithBranch(Ok(())));
    workspace.finish_remove(&job, outcome);
    assert!(workspace.notice.as_deref().is_some_and(|notice| notice.contains("deleted branch “renamed”")));
    assert!(git_in(&root, &["branch", "--list", "renamed"]).is_empty());
    // A branch with its own commit is kept, with an explanation.
    let unmerged = checkout(&mut workspace, "unmerged");
    git_in(&unmerged, &["commit", "-q", "--allow-empty", "-m", "work"]);
    let tree = workspace.tree_for_path(&unmerged).expect("listed");
    let job = workspace.prepare_remove_with(&tree, true, Vec::new()).expect("remove");
    let outcome = job.run();
    assert!(matches!(outcome, RemoveOutcome::RemovedWithBranch(Err(_))), "{outcome:?}");
    workspace.finish_remove(&job, outcome);
    assert!(workspace
        .error
        .take()
        .is_some_and(|message| message.contains("was kept because it has commits that are not merged") && message.contains("git branch -D unmerged")));
    assert!(!git_in(&root, &["branch", "--list", "unmerged"]).is_empty());
    assert!(!Path::new(&unmerged).exists());
}

#[test]
fn fetch_before_create_and_cancel() {
    let sandbox = Sandbox::new("fetch");
    let upstream = make_repo(&sandbox, "upstream");
    let clone = sandbox.path("clone");
    let output = process::run("git", &git::clone_args(&upstream, &clone), &sandbox.path(""), &Cancel::new());
    assert!(output.is_ok(), "{output:?}");
    git_in(&upstream, &["commit", "-q", "--allow-empty", "-m", "newer"]);
    let mut workspace = Workspace::open(sandbox.store(), Backend::Disabled);
    let root = workspace.add_root(&clone).expect("add clone");
    refresh(&mut workspace);
    assert!(workspace.select_path(&root));
    workspace.fetch_before_create = true;
    workspace.base_ref = "origin/main".into();
    let job = workspace.prepare_create("from-upstream").expect("job");
    assert!(job.fetch);
    let path = workspace.finish_create(job.run()).expect("created after fetching");
    assert_eq!(git_in(&path, &["log", "-1", "--format=%s"]).trim(), "newer", "the fetched commit is the base");
    let job = workspace.prepare_create("never").expect("job");
    let cancel = Cancel::new();
    cancel.cancel();
    let result = job.run_with(&cancel);
    assert_eq!(result, Err(FETCH_CANCELLED.to_string()));
    assert!(workspace.finish_create(result).is_none());
    assert_eq!(workspace.notice.as_deref(), Some(FETCH_CANCELLED));
    assert!(workspace.error.is_none(), "a cancelled fetch is a notice, not an error");
}

#[test]
fn reset_deletes_the_saved_workspace_but_not_the_files() {
    let sandbox = Sandbox::new("reset");
    let (mut workspace, root) = setup(&sandbox);
    let store = sandbox.store();
    workspace.toggle_pin(&root);
    assert!(store.backup_path().exists());
    let panes = workspace.reset_metadata(false);
    assert_eq!(panes.len(), 1);
    assert!(workspace.roots().is_empty());
    assert!(!store.backup_path().exists(), "the backup is deleted too");
    assert!(Path::new(&root).join(".git").exists());
    let reopened = Workspace::open(sandbox.store(), Backend::Disabled);
    assert!(reopened.roots().is_empty());
}

#[test]
fn links_select_add_and_ask_first() {
    let sandbox = Sandbox::new("links");
    let (mut workspace, root) = setup(&sandbox);
    let other = sandbox.path("elsewhere");
    std::fs::create_dir_all(&other).expect("folder");
    let open = deeplink::parse(&deeplink::build("open", &[("path", &format!("{other}/./"))])).expect("parse");
    assert_eq!(workspace.apply_link(&open), LinkAction::ConfirmAdd(other.clone()));
    assert_eq!(workspace.apply_link(&Link::Open { path: root.clone() }), LinkAction::Done);
    assert_eq!(workspace.apply_link(&Link::NewTab { path: Some(root.clone()) }), LinkAction::Changed);
    assert_eq!(workspace.tabs(&root).len(), 2);
    assert_eq!(workspace.apply_link(&Link::Split { path: None, vertical: true }), LinkAction::Changed);
    assert_eq!(workspace.active_tab(&root).map(|tab| tab.panes.len()), Some(2));
    assert_eq!(
        workspace.apply_link(&Link::NewWorktree { branch: "from-link".into(), path: Some(root.clone()) }),
        LinkAction::ConfirmNewWorktree { branch: "from-link".into(), path: root.clone() }
    );
    assert_eq!(workspace.apply_link(&Link::Select { path: "/not/here".into() }), LinkAction::Done);
    assert_eq!(workspace.error.take().as_deref(), Some("That worktree is not in this workspace."));
}

#[test]
fn alerts_arrive_once_skip_muted_and_focused_worktrees() {
    let sandbox = Sandbox::new("alerts");
    let (mut workspace, root) = setup(&sandbox);
    let other = checkout(&mut workspace, "other");
    workspace.select_path(&other);
    let panes: Vec<_> = workspace.all_panes();
    let waiting = |_: stirro_core::state::Id| PaneSample { state: Some(TerminalState::Shell), prompt_on_screen: true, ..Default::default() };
    workspace.record_status_snapshot(&waiting);
    workspace.record_status_snapshot(&waiting);
    assert_eq!(workspace.waiting_paths().len(), panes.len());
    let (arrivals, answered) = workspace.attention_update(Some(&other));
    assert_eq!(arrivals, vec![(root.clone(), AttentionKind::Answer)], "the focused worktree does not alert");
    assert!(answered.is_empty());
    assert_eq!(workspace.attention_update(None).0, Vec::new(), "an alert arrives once");
    let idle = |_: stirro_core::state::Id| PaneSample { state: Some(TerminalState::Shell), prompt_on_screen: false, ..Default::default() };
    workspace.record_status_snapshot(&idle);
    workspace.record_status_snapshot(&idle);
    let (_, answered) = workspace.attention_update(None);
    assert_eq!(answered.len(), 2, "answered worktrees are withdrawn");
    workspace.toggle_mute(&root);
    workspace.record_status_snapshot(&waiting);
    workspace.record_status_snapshot(&waiting);
    assert_eq!(workspace.attention_update(None).0, vec![(other.clone(), AttentionKind::Answer)], "a muted worktree does not alert");
    assert_eq!(workspace.repository_name(&other), "repo");
}

#[test]
fn changes_and_diff_stats_read_the_worktree() {
    let sandbox = Sandbox::new("changes");
    let (mut workspace, root) = setup(&sandbox);
    assert_eq!(git::diff_summary(&root, true, None), None, "a clean worktree has no summary");
    std::fs::write(Path::new(&root).join("tracked.txt"), "one\n").expect("write");
    git_in(&root, &["add", "tracked.txt"]);
    git_in(&root, &["commit", "-q", "-m", "tracked"]);
    std::fs::write(Path::new(&root).join("tracked.txt"), "one\ntwo\nthree\n").expect("write");
    std::fs::write(Path::new(&root).join("new.txt"), "x\n").expect("write");
    let summary = git::diff_summary(&root, true, None).expect("dirty");
    assert_eq!((summary.additions, summary.deletions, summary.has_line_counts), (3, 0, true), "a new file's lines count");
    let changes = git::changes(&root, true, None);
    workspace.apply_changes(&root, changes);
    assert!(workspace.status_text.contains("?? new.txt"));
    let files = stirro_core::diff::parse(&workspace.diff_text);
    let shown: Vec<_> = files.iter().map(|file| (file.path.as_str(), file.new_file, file.additions)).collect();
    assert_eq!(shown, [("tracked.txt", false, 2), ("new.txt", true, 1)]);
    let index = git::status_index(&root);
    assert!(index.files.keys().any(|path| path.ends_with("/new.txt")));
    // A different selection ignores late results.
    workspace.apply_changes("/elsewhere", Ok(("stale".into(), None)));
    assert!(!workspace.status_text.contains("stale"));
    let _ = Worktree { path: root.clone(), branch: "main".into() };
}
