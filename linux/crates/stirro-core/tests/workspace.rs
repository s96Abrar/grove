//! Workspace behaviour against real Git repositories (no tmux: the backend is
//! Disabled, so nothing outside the temporary directories is touched).
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use stirro_core::git::{self, Worktree};
use stirro_core::paths;
use stirro_core::rows::rewrap;
use stirro_core::settings::{self, Settings};
use stirro_core::state::{Id, Store, TabRecord};
use stirro_core::status::{PaneSample, TerminalState, WorktreeStatus};
use stirro_core::tmux::{self, Backend};
use stirro_core::window_state::{plan_pages, PageOp, SidebarRow, WindowState};
use stirro_core::workspace::{RemoveOutcome, Workspace, MAX_TABS_PER_WORKTREE};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

struct Sandbox(PathBuf);

impl Sandbox {
    fn new(tag: &str) -> Sandbox {
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!("stirro-core-{tag}-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("sandbox directory");
        Sandbox(dir)
    }

    fn store(&self) -> Store {
        Store::new(self.0.join("state").join("workspace.json"))
    }

    fn join(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn git_in(at: &str, args: &[&str]) -> String {
    let output = Command::new("git").arg("-C").arg(at).args(args).output().expect("git runs");
    assert!(output.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&output.stderr));
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn make_repo(sandbox: &Sandbox, name: &str) -> String {
    let dir = sandbox.join(name);
    std::fs::create_dir_all(&dir).expect("repo directory");
    let path = dir.to_string_lossy().into_owned();
    git_in(&path, &["init", "-q", "-b", "main"]);
    git_in(&path, &["-c", "user.name=Check", "-c", "user.email=check@example.test", "commit", "-q", "--allow-empty", "-m", "initial"]);
    git::toplevel(&path).expect("repository top level")
}

fn open(sandbox: &Sandbox) -> Workspace {
    Workspace::open(sandbox.store(), Backend::Disabled)
}

fn refresh(workspace: &mut Workspace) {
    let roots = workspace.roots().to_vec();
    workspace.apply_listing(Workspace::list_roots(&roots));
}

fn selected_path(workspace: &Workspace) -> Option<String> {
    workspace.selected.as_ref().map(|tree| tree.path.clone())
}

/// Adds the repository, lists it and selects its main checkout.
fn repository(workspace: &mut Workspace, root: &str) {
    assert_eq!(workspace.add_root(root).expect("add"), root);
    refresh(workspace);
    assert!(workspace.select_path(root));
}

/// Creates a branch checkout in `root` through the job API and lists it.
fn checkout(workspace: &mut Workspace, branch: &str) -> String {
    let job = workspace.prepare_create(branch).expect("create job");
    let path = workspace.finish_create(job.run()).expect("created checkout");
    refresh(workspace);
    path
}

#[test]
fn add_and_select_a_repository_and_a_plain_folder() {
    let sandbox = Sandbox::new("add");
    let root = make_repo(&sandbox, "repo");
    let mut workspace = open(&sandbox);
    repository(&mut workspace, &root);
    assert_eq!(selected_path(&workspace), Some(root.clone()));
    let missing = workspace.add_root("/definitely/missing/stirro-folder").unwrap_err();
    assert!(missing.starts_with("Choose an existing directory"), "{missing}");
    let plain = sandbox.join("plain folder").to_string_lossy().into_owned();
    std::fs::create_dir_all(&plain).expect("plain folder");
    let plain_root = workspace.add_root(&plain).expect("plain folder added");
    refresh(&mut workspace);
    assert_eq!(workspace.trees[&plain_root].len(), 1, "a plain folder lists itself");
    assert!(workspace.select_path(&plain_root));
    let reopened = open(&sandbox);
    assert_eq!(reopened.roots(), workspace.roots());
}

/// The cases of Tests/StirroTests/SidebarOrderTests.swift.
#[test]
fn repositories_and_worktrees_keep_the_users_order() {
    let sandbox = Sandbox::new("order");
    let root = make_repo(&sandbox, "repo");
    let mut workspace = open(&sandbox);
    repository(&mut workspace, &root);
    let task = checkout(&mut workspace, "task");
    // Repositories: down lands after the target, up lands before it.
    workspace.saved.roots = vec![root.clone(), "/b".into(), "/c".into()];
    assert!(workspace.move_root(&root, "/c"));
    assert_eq!(workspace.roots(), ["/b", "/c", root.as_str()]);
    assert!(workspace.move_root(&root, "/b"));
    assert_eq!(workspace.roots(), [root.as_str(), "/b", "/c"]);
    assert!(!workspace.move_root("/unknown", "/b"));
    assert!(!workspace.move_root_by(&root, -1), "already first");
    assert!(workspace.move_root_by("/c", -1));
    assert_eq!(workspace.roots(), [root.as_str(), "/c", "/b"]);
    workspace.saved.roots = vec![root.clone()];

    let tree = |name: &str, branch: &str| Worktree { path: format!("{root}/{name}"), branch: branch.into() };
    let (a, hidden) = (tree("a", "aaa"), tree("h", "hhh"));
    let task_tree = Worktree { path: task.clone(), branch: "task".into() };
    workspace.trees.insert(root.clone(), vec![a.clone(), hidden.clone(), task_tree.clone()]);
    workspace.saved.archived = [hidden.path.clone()].into();
    let order = |workspace: &Workspace| workspace.visible_trees(&root).into_iter().map(|tree| tree.branch).collect::<Vec<_>>();
    assert_eq!(order(&workspace), ["aaa", "task"]);
    assert_eq!(workspace.tree_neighbor(&a.path, &root, -1), None);
    assert!(!workspace.has_manual_order(&root));
    // Up past an archived worktree that is not shown.
    assert!(workspace.move_tree_by(&task, -1));
    assert_eq!(order(&workspace), ["task", "aaa"]);
    assert_eq!(workspace.ordered_trees()[0].path, task, "Ctrl+1 follows the order");
    assert!(!workspace.move_tree_by(&task, -1), "already first");
    // A new worktree goes last, and the order is saved.
    workspace.trees.get_mut(&root).expect("trees").push(tree("0", "000"));
    assert_eq!(order(&workspace), ["task", "aaa", "000"]);
    let saved = open(&sandbox).saved.worktree_order.expect("saved order");
    assert_eq!(saved[&root], [task.clone(), a.path.clone(), hidden.path.clone()]);
    // Pinned rows stay on top and do not mix with the others.
    workspace.saved.pinned = [a.path.clone()].into();
    assert_eq!(order(&workspace), ["aaa", "task", "000"]);
    assert!(!workspace.move_tree(&task, &a.path, &root));
    assert_eq!(workspace.tree_neighbor(&task, &root, -1), None);
    assert_eq!(order(&workspace), ["aaa", "task", "000"]);
    assert!(!workspace.can_move_tree(&task, "/other/x", &root));
    let state = WindowState::from(&workspace);
    let moves: Vec<(bool, bool)> = state
        .sidebar
        .iter()
        .filter_map(|row| match row {
            SidebarRow::Worktree { moves, manual: true, .. } => Some((moves.up, moves.down)),
            _ => None,
        })
        .collect();
    assert_eq!(moves, [(false, false), (false, true), (true, false)], "the menu offers the moves that work");
    workspace.search = "a".into();
    let state = WindowState::from(&workspace);
    assert!(state.searching);
    assert!(!state.sidebar.iter().any(|row| matches!(row, SidebarRow::Worktree { moves, .. } if moves.up || moves.down)), "off while searching");
    workspace.search.clear();
    // Removing a worktree drops it from the order; reset sorts automatically again.
    let job = workspace.prepare_remove(&task_tree).expect("remove job");
    let outcome = job.run();
    assert_eq!(outcome, RemoveOutcome::Removed);
    workspace.finish_remove(&job, outcome);
    assert_eq!(workspace.saved.worktree_order.as_ref().expect("orders")[&root], [a.path.clone(), hidden.path.clone()]);
    workspace.reset_tree_order(&root);
    assert!(!workspace.has_manual_order(&root));
    // Forgetting the repository forgets its order.
    assert!(workspace.move_tree(&hidden.path, &tree("0", "000").path, &root));
    let removal = workspace.prepare_remove_root(&root).expect("removal");
    workspace.finish_remove_root(&removal, Ok(()));
    assert!(!workspace.has_manual_order(&root));
}

#[test]
fn create_then_remove_keeps_the_branch() {
    let sandbox = Sandbox::new("create");
    let root = make_repo(&sandbox, "repo");
    let mut workspace = open(&sandbox);
    repository(&mut workspace, &root);
    let path = checkout(&mut workspace, "feature/one");
    assert!(Path::new(&path).exists());
    assert!(workspace.select_path(&path));
    let tree = workspace.selected.clone().expect("selected");
    let job = workspace.prepare_remove(&tree).expect("remove job");
    let outcome = job.run();
    assert_eq!(outcome, RemoveOutcome::Removed);
    workspace.finish_remove(&job, outcome);
    assert!(!Path::new(&path).exists(), "the checkout is gone");
    assert!(git_in(&root, &["branch", "--list", "feature/one"]).contains("feature/one"), "the branch is kept");
}

#[test]
fn no_new_tabs_while_a_worktree_is_being_removed() {
    let sandbox = Sandbox::new("removing");
    let root = make_repo(&sandbox, "repo");
    let mut workspace = open(&sandbox);
    repository(&mut workspace, &root);
    let path = checkout(&mut workspace, "busy");
    assert!(workspace.select_path(&path));
    let tree = workspace.selected.clone().expect("selected");
    let job = workspace.prepare_remove(&tree).expect("remove job");
    assert!(workspace.add_tab(&path).is_none(), "no tab is added while the checkout is being removed");
    let outcome = job.run();
    workspace.finish_remove(&job, outcome);
}

#[test]
fn refused_removals_end_nothing() {
    let sandbox = Sandbox::new("refuse");
    let root = make_repo(&sandbox, "repo");
    let mut workspace = open(&sandbox);
    repository(&mut workspace, &root);
    let dirty = checkout(&mut workspace, "dirty");
    std::fs::write(Path::new(&dirty).join("untracked.txt"), "keep me").expect("write");
    let locked = checkout(&mut workspace, "locked");
    git_in(&root, &["worktree", "lock", "--", &locked]);
    refresh(&mut workspace);

    let dirty_tree = workspace.trees[&root].iter().find(|tree| tree.path == dirty).cloned().expect("dirty listed");
    let job = workspace.prepare_remove(&dirty_tree).expect("job");
    let outcome = job.run();
    assert!(matches!(&outcome, RemoveOutcome::Refused(message) if message.contains("uncommitted")), "{outcome:?}");
    assert!(workspace.finish_remove(&job, outcome).is_empty(), "a refusal ends no session");
    assert!(Path::new(&dirty).join("untracked.txt").exists());
    assert!(workspace.error.as_deref().is_some_and(|message| message.contains("uncommitted")));
    workspace.error = None;

    let main = Worktree { path: root.clone(), branch: "main".into() };
    let job = workspace.prepare_remove(&main).expect("job for the main checkout");
    let outcome = job.run();
    assert_eq!(outcome, RemoveOutcome::Refused("The main checkout cannot be removed.".into()));
    workspace.finish_remove(&job, outcome);

    let locked_tree = workspace.trees[&root].iter().find(|tree| tree.path == locked).cloned().expect("locked listed");
    let job = workspace.prepare_remove(&locked_tree).expect("job");
    let outcome = job.run();
    assert!(matches!(&outcome, RemoveOutcome::Refused(message) if message.contains("locked")), "{outcome:?}");
    workspace.finish_remove(&job, outcome);
    assert!(Path::new(&locked).exists(), "a locked checkout is kept");
}

#[test]
fn closing_the_last_tab_leaves_none_and_a_second_close_is_blocked() {
    let sandbox = Sandbox::new("tabs");
    let root = make_repo(&sandbox, "repo");
    let mut workspace = open(&sandbox);
    repository(&mut workspace, &root);
    let first = workspace.tabs(&root)[0].id;
    let second = workspace.add_tab(&root).expect("tab added");
    assert_eq!(workspace.tabs(&root).len(), 2);
    let job = workspace.prepare_close_tab(&root, first).expect("first close");
    assert!(workspace.prepare_close_tab(&root, first).is_none(), "a second close is blocked while the first runs");
    let ended = workspace.finish_close_tab(&root, first, job.run());
    assert_eq!(ended.len(), 1);
    assert_eq!(workspace.tabs(&root).iter().map(|tab| tab.id).collect::<Vec<_>>(), vec![second]);
    let last = workspace.tabs(&root)[0].id;
    let job = workspace.prepare_close_tab(&root, last).expect("last close");
    workspace.finish_close_tab(&root, last, job.run());
    assert!(workspace.tabs(&root).is_empty(), "closing the last tab opens no other");
    assert_eq!(workspace.active_tab_id(&root), None);
    // It stays closed when the worktree is selected again and after a relaunch.
    assert!(workspace.select_path(&root));
    assert!(workspace.tabs(&root).is_empty());
    let mut reopened = open(&sandbox);
    refresh(&mut reopened);
    assert_eq!(selected_path(&reopened), Some(root.clone()));
    assert!(reopened.spawnable_panes().is_empty(), "a relaunch opens no terminal");
    assert!(reopened.add_tab(&root).is_some());
    assert_eq!(reopened.spawnable_panes().len(), 1);
}

#[test]
fn a_relaunch_starts_only_running_sessions_and_the_selected_worktree() {
    let sandbox = Sandbox::new("dormant");
    let root = make_repo(&sandbox, "repo");
    let mut workspace = open(&sandbox);
    repository(&mut workspace, &root);
    let (live, ended) = (checkout(&mut workspace, "live"), checkout(&mut workspace, "ended"));
    for path in [&live, &ended, &root] {
        assert!(workspace.select_path(path));
    }
    let pane = |path: &str| workspace.tabs(path)[0].panes[0].id;
    let (live_pane, ended_pane) = (pane(&live), pane(&ended));

    let mut reopened = open(&sandbox);
    reopened.hold_ended_panes(&[tmux::session_name(&live_pane.upper())].into());
    refresh(&mut reopened);
    let started = |workspace: &Workspace| workspace.spawnable_panes().into_iter().map(|(path, _)| path).collect::<std::collections::BTreeSet<_>>();
    assert_eq!(started(&reopened), [root.clone(), live.clone()].into());
    assert_eq!(reopened.dormant_panes(), &[ended_pane].into());
    assert!(reopened.select_path(&ended), "selecting the worktree starts its saved terminal");
    assert_eq!(started(&reopened), [root, live, ended].into());
}

#[test]
fn a_worktree_stirro_selects_itself_gets_no_terminal() {
    let sandbox = Sandbox::new("autoselect");
    let root = make_repo(&sandbox, "repo");
    let mut workspace = open(&sandbox);
    workspace.add_root(&root).expect("add");
    refresh(&mut workspace);
    assert_eq!(selected_path(&workspace), Some(root.clone()));
    assert!(workspace.tabs(&root).is_empty());
    assert!(workspace.select_path(&root));
    assert_eq!(workspace.tabs(&root).len(), 1, "the user's first visit opens one");
}

#[test]
fn removing_a_repository_from_stirro_keeps_its_files() {
    let sandbox = Sandbox::new("forget");
    let root = make_repo(&sandbox, "repo");
    let mut workspace = open(&sandbox);
    repository(&mut workspace, &root);
    let removal = workspace.prepare_remove_root(&root).expect("removal");
    let ended = workspace.finish_remove_root(&removal, removal.end.run());
    assert!(!ended.is_empty());
    assert!(workspace.roots().is_empty());
    assert!(!workspace.trees.contains_key(&root));
    assert!(Path::new(&root).join(".git").exists(), "files stay on disk");
    assert!(open(&sandbox).roots().is_empty(), "the removal is saved");
}

#[test]
fn commands_and_environment_are_never_persisted() {
    let sandbox = Sandbox::new("roundtrip");
    let root = make_repo(&sandbox, "repo");
    let mut workspace = open(&sandbox);
    repository(&mut workspace, &root);
    let pane_id = workspace.tabs(&root)[0].panes[0].id;
    {
        let pane = &mut workspace.saved.tabs.get_mut(&root).expect("tabs")[0].panes[0];
        pane.command = Some("echo SECRET_COMMAND".into());
        pane.environment.insert("SECRET_ENVIRONMENT".into(), "1".into());
    }
    workspace.save();
    let text = std::fs::read_to_string(sandbox.store().path).expect("saved file");
    assert!(!text.contains("SECRET_COMMAND") && !text.contains("SECRET_ENVIRONMENT"), "{text}");
    let reopened = open(&sandbox);
    let pane = &reopened.tabs(&root)[0].panes[0];
    assert_eq!(pane.id, pane_id);
    assert_eq!(pane.command, None);
    assert!(pane.environment.is_empty());
    workspace.clear_command(pane_id);
    assert!(workspace.all_panes().iter().all(|(_, pane)| pane.command.is_none()));
}

#[test]
fn a_corrupt_file_restores_the_backup_and_keeps_the_unreadable_copy() {
    let sandbox = Sandbox::new("corrupt");
    let root = make_repo(&sandbox, "repo");
    let mut workspace = open(&sandbox);
    repository(&mut workspace, &root);
    workspace.add_tab(&root).expect("second save makes the first one the backup");
    let store = sandbox.store();
    std::fs::write(&store.path, "{ not json").expect("corrupt the file");
    let reopened = open(&sandbox);
    assert_eq!(reopened.tabs(&root).len(), 1, "the backup, saved before the tab was added, is restored");
    assert!(reopened.notice.is_some());
    assert!(reopened.error.is_none());
    assert_eq!(std::fs::read_to_string(store.unreadable_path()).expect("unreadable copy"), "{ not json");
}

#[test]
fn blocked_storage_is_never_overwritten() {
    let sandbox = Sandbox::new("blocked");
    let store = sandbox.store();
    std::fs::create_dir_all(store.path.parent().expect("parent")).expect("state dir");
    std::fs::write(&store.path, "garbage that is not a workspace").expect("write garbage");
    let root = make_repo(&sandbox, "repo");
    let mut workspace = open(&sandbox);
    assert!(workspace.error.as_deref().is_some_and(|message| message.contains("Move that file aside")));
    workspace.add_root(&root).expect("the root is added in memory");
    assert_eq!(std::fs::read_to_string(&store.path).expect("file"), "garbage that is not a workspace");
}

#[test]
fn a_save_failure_is_reported() {
    let sandbox = Sandbox::new("savefail");
    let root = make_repo(&sandbox, "repo");
    let store = sandbox.store();
    let mut workspace = open(&sandbox);
    // The state directory is a file, so the save cannot create it.
    std::fs::write(store.path.parent().expect("parent"), "not a directory").expect("blocker");
    workspace.add_root(&root).expect("root added in memory");
    let message = workspace.error.clone().expect("failure reported");
    assert!(message.contains("Could not create"), "{message}");
}

#[test]
fn window_state_shows_the_title_rows_notice_and_waiting_worktree() {
    let sandbox = Sandbox::new("window");
    let root = make_repo(&sandbox, "repo");
    let mut workspace = open(&sandbox);
    repository(&mut workspace, &root);
    let pane = workspace.tabs(&root)[0].panes[0].id;
    let waiting = |id: Id| {
        if id == pane {
            PaneSample { state: Some(TerminalState::from_mac_state("Awaiting input")), prompt_on_screen: false, ..Default::default() }
        } else {
            PaneSample { state: None, prompt_on_screen: false, ..Default::default() }
        }
    };
    let tab = workspace.tabs(&root)[0].id;
    assert_eq!(workspace.tab_status(tab), WorktreeStatus::Starting, "no sample yet");
    workspace.record_status_snapshot(&waiting);
    assert_eq!(workspace.title(), "Stirro", "one sample is not enough");
    assert_eq!(workspace.tab_status(tab), WorktreeStatus::AwaitingInput, "the tab dot follows the latest sample");
    workspace.record_status_snapshot(&waiting);
    let state = WindowState::from(&workspace);
    assert_eq!(state.title, "Stirro (1 waiting)");
    assert!(matches!(state.sidebar.first(), Some(SidebarRow::Heading { .. })));
    let row = state.sidebar.iter().find(|row| matches!(row, SidebarRow::Worktree { selected: true, .. })).expect("selected row");
    assert_eq!(row.accessible_label(), "main, Awaiting input");
    assert_eq!(state.header.as_ref().map(|(branch, _)| branch.as_str()), Some("main"));
    assert_eq!(workspace.base_label("HEAD"), "HEAD (main)", "the New worktree dialog names the main checkout's branch");
    assert_eq!(workspace.base_label("origin/main"), "origin/main");
    assert!(state.notebooks.iter().any(|(path, tabs, active)| path == &root && tabs.len() == 1 && *active == Some(0)));
    assert!(state.notebooks.iter().any(|(_, tabs, _)| tabs.iter().any(|t| t.status == WorktreeStatus::AwaitingInput)));
    workspace.notice = Some("Restored 1 saved terminal".into());
    assert_eq!(WindowState::from(&workspace).notice.as_deref(), Some("Restored 1 saved terminal"));
}

#[test]
fn page_plan_and_rewrap_follow_the_spec() {
    let (a, b, c, d) = (Id::new(), Id::new(), Id::new(), Id::new());
    assert_eq!(plan_pages(&[a, b, c], &[a, c, d]), vec![PageOp::Remove(1), PageOp::Append(d)]);
    assert_eq!(rewrap("abcdef\nxy", 4, 3), vec!["abcd", "ef", "xy"]);
    assert_eq!(rewrap("漢字", 3, 2), vec!["漢", "字"]);
}

#[test]
fn zoom_clamps_and_persists_in_settings() {
    let sandbox = Sandbox::new("settings");
    let file = sandbox.join("config").join("settings.json");
    let mut current = settings::load(&file);
    assert_eq!(current, Settings::default());
    current.zoom(1);
    assert_eq!(current.font_scale, 1.1);
    settings::save(&file, &current).expect("save");
    assert_eq!(settings::load(&file).font_scale, 1.1);
    current.zoom(0);
    assert_eq!(current.font_scale, 1.0);
    let mode = std::fs::metadata(&file).expect("settings file").permissions().mode() & 0o777;
    assert_eq!(mode, 0o600);
}

#[test]
fn paths_shell_and_the_embedded_tmux_config_are_private() {
    let sandbox = Sandbox::new("paths");
    assert_eq!(paths::login_shell_from(Some("/bin/zsh"), Some("/bin/bash")), "/bin/zsh");
    assert_eq!(paths::login_shell_from(None, Some("/bin/bash")), "/bin/bash");
    assert_eq!(paths::login_shell_from(Some(""), None), "/bin/sh");

    let config = tmux::materialize_config(&sandbox.join("runtime")).expect("config written");
    assert_eq!(std::fs::read_to_string(&config).expect("config"), tmux::embedded_config());
    assert_eq!(std::fs::metadata(&config).expect("config file").permissions().mode() & 0o777, 0o600);
}

#[test]
fn tabs_of_vanished_worktrees_are_dropped_and_never_started() {
    let sandbox = Sandbox::new("prune");
    let root = make_repo(&sandbox, "repo");
    let mut workspace = open(&sandbox);
    repository(&mut workspace, &root);
    let ghost = "/definitely/gone/stirro-worktree".to_string();
    workspace.saved.tabs.insert(ghost.clone(), vec![TabRecord::default_tab()]);
    assert!(workspace.spawnable_panes().iter().all(|(path, _)| path != &ghost), "a ghost is never started");
    let dropped = workspace.apply_listing(Workspace::list_roots(std::slice::from_ref(&root)));
    assert_eq!(dropped.len(), 1, "the ghost's pane is reported so its session can end");
    assert!(!workspace.saved.tabs.contains_key(&ghost));
    assert!(open(&sandbox).tabs(&ghost).is_empty(), "the drop is saved");
    assert!(open(&sandbox).tabs(&root).len() == 1, "the real worktree keeps its tab");
}

#[test]
fn a_moved_repository_is_reported_and_can_be_removed() {
    let sandbox = Sandbox::new("moved");
    let root = make_repo(&sandbox, "repo");
    let mut workspace = open(&sandbox);
    repository(&mut workspace, &root);
    std::fs::rename(&root, sandbox.join("repo-moved")).expect("move the repository");
    refresh(&mut workspace);
    assert!(workspace.failed_roots.contains(&root));
    let notice = workspace.background_error.clone().expect("the failure is reported");
    assert!(notice.contains(&root) && notice.contains("Remove Repository from Stirro"), "{notice}");
    assert_eq!(WindowState::from(&workspace).notice.as_deref(), Some(notice.as_str()));
    assert_eq!(workspace.root_to_remove(), Some(root.clone()));
    let removal = workspace.prepare_remove_root(&root).expect("removal of the unreadable repository");
    workspace.finish_remove_root(&removal, removal.end.run());
    assert!(workspace.roots().is_empty());
}

#[test]
fn a_65th_tab_is_refused_before_anything_is_started() {
    let sandbox = Sandbox::new("tabcap");
    let root = make_repo(&sandbox, "repo");
    let mut workspace = open(&sandbox);
    repository(&mut workspace, &root);
    for _ in 1..MAX_TABS_PER_WORKTREE {
        workspace.add_tab(&root).expect("tab within the limit");
    }
    assert_eq!(workspace.tabs(&root).len(), MAX_TABS_PER_WORKTREE);
    assert!(workspace.add_tab(&root).is_none(), "the 65th tab is refused");
    assert_eq!(workspace.tabs(&root).len(), MAX_TABS_PER_WORKTREE);
    assert!(workspace.error.as_deref().is_some_and(|message| message.contains("64 tabs")));
    assert_eq!(open(&sandbox).tabs(&root).len(), MAX_TABS_PER_WORKTREE, "every tab that was refused is absent from the save");
}

#[test]
fn a_linked_worktree_adds_its_main_checkout_not_a_second_root() {
    let sandbox = Sandbox::new("linked");
    let root = make_repo(&sandbox, "repo");
    let mut workspace = open(&sandbox);
    repository(&mut workspace, &root);
    let linked = checkout(&mut workspace, "linked");
    assert_eq!(workspace.add_root(&linked).expect("added"), root);
    assert_eq!(workspace.roots().len(), 1);
}

#[test]
fn an_unreadable_workspace_blocks_saving_and_is_flagged() {
    let sandbox = Sandbox::new("flag");
    let store = sandbox.store();
    std::fs::create_dir_all(store.path.parent().expect("parent")).expect("state dir");
    std::fs::write(&store.path, "not a workspace").expect("garbage");
    let workspace = open(&sandbox);
    assert!(workspace.storage_blocked());
    assert!(workspace.error.is_some());
}
