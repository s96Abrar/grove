//! The application: owns the workspace model, the terminals and the window,
//! and turns user actions into workspace jobs. Blocking work (Git, tmux) runs
//! on worker threads; results come back on the GLib main loop.
use crate::dialogs;
use crate::terminal::{Launch, Pane};
use crate::window::Window;
use grove_core::agent_prompt;
use grove_core::git::Worktree;
use grove_core::paths;
use grove_core::rows::scan_window;
use grove_core::settings::{self, Settings};
use grove_core::state::{Id, Store};
use grove_core::status::PaneSample;
use grove_core::tmux::{self, Backend};
use grove_core::window_state::WindowState;
use grove_core::workspace::Workspace;
use gtk::gio;
use gtk::glib;
use gtk::prelude::*;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::fs::File;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;
use vte::prelude::*;

pub struct App {
    pub application: gtk::Application,
    pub workspace: RefCell<Workspace>,
    pub window: RefCell<Option<Rc<Window>>>,
    pub panes: RefCell<BTreeMap<Id, Rc<Pane>>>,
    pub launch: Launch,
    pub settings: RefCell<Settings>,
    settings_path: PathBuf,
    pub verification: Option<PathBuf>,
    /// Held for the life of the process: a second copy in this session stops at startup.
    _instance_lock: File,
    captured: RefCell<BTreeMap<Id, Vec<String>>>,
    refresh_pending: Cell<bool>,
    showing_error: Cell<bool>,
    ticking: Cell<bool>,
}

impl App {
    pub fn new(application: &gtk::Application, verification: Option<PathBuf>, instance_lock: File) -> Rc<App> {
        let requested = tmux::backend();
        let config = tmux::materialize_config(&paths::runtime_dir());
        let mut workspace = Workspace::open(Store::new(paths::state_dir().join("workspace.json")), requested.clone());
        let effective = tmux::effective_backend(requested.clone(), config.is_ok(), workspace.storage_blocked());
        workspace.backend = effective.clone();
        let setting = std::env::var("GROVE_TMUX").ok();
        workspace.persistent_notice =
            tmux::persistence_notice(&requested, &effective, config.as_ref().err().map(String::as_str), workspace.storage_blocked(), setting.as_deref());
        let config = config.unwrap_or_default();
        let launch = Launch { backend: effective, config, shell: paths::login_shell() };
        let settings_path = paths::config_dir().join("settings.json");
        let settings = settings::load(&settings_path);
        Rc::new(App {
            application: application.clone(),
            workspace: RefCell::new(workspace),
            window: RefCell::new(None),
            panes: RefCell::new(BTreeMap::new()),
            launch,
            settings: RefCell::new(settings),
            settings_path,
            verification,
            _instance_lock: instance_lock,
            captured: RefCell::new(BTreeMap::new()),
            refresh_pending: Cell::new(false),
            showing_error: Cell::new(false),
            ticking: Cell::new(false),
        })
    }

    pub fn gtk_window(&self) -> gtk::Window {
        self.window.borrow().as_ref().expect("the window exists once activated").window.clone().upcast()
    }

    pub fn poll_interval(&self) -> Duration {
        Duration::from_millis(1000)
    }

    /// The selected worktree's active terminal, if any.
    fn active_terminal(&self) -> Option<vte::Terminal> {
        let workspace = self.workspace.borrow();
        let path = workspace.selected.as_ref()?.path.clone();
        let tab = workspace.active_tab_id(&path)?;
        let pane = workspace.tabs(&path).iter().find(|candidate| candidate.id == tab)?.panes.first()?.id;
        self.panes.borrow().get(&pane).map(|pane| pane.terminal.clone())
    }

    pub fn focus_terminal(&self) {
        if let Some(terminal) = self.active_terminal() {
            terminal.grab_focus();
        }
    }

    pub fn focus_terminal_soon(self: &Rc<Self>) {
        glib::idle_add_local_once(glib::clone!(
            #[weak(rename_to = app)]
            self,
            move || app.focus_terminal()
        ));
    }

    /// Stops the given panes' terminals but keeps them in the model (their tabs stay).
    pub fn end_panes(&self, ids: &[Id]) {
        for id in ids {
            let pane = self.panes.borrow().get(id).cloned();
            if let Some(pane) = pane {
                pane.end();
            }
        }
    }

    /// Stops the given panes' terminals and forgets them.
    pub fn drop_panes(&self, ids: &[Id]) {
        for id in ids {
            let pane = self.panes.borrow_mut().remove(id);
            if let Some(pane) = pane {
                pane.end();
            }
        }
    }

    pub fn select(self: &Rc<Self>, path: &str) {
        self.workspace.borrow_mut().select_path(path);
        self.changed();
        self.focus_terminal_soon();
    }

    /// Applies a listing. Panes of worktrees that vanished are stopped: their tmux sessions end and their terminals are dropped.
    fn apply_listing_and_prune(self: &Rc<Self>, listing: grove_core::workspace::Listing) {
        let dropped = self.workspace.borrow_mut().apply_listing(listing);
        if dropped.is_empty() {
            return;
        }
        self.drop_panes(&dropped);
        let job = grove_core::workspace::EndJob { backend: self.workspace.borrow().backend.clone(), panes: dropped };
        glib::spawn_future_local(async move {
            let _ = gio::spawn_blocking(move || job.run()).await;
        });
    }

    async fn list_and_apply(self: &Rc<Self>) {
        let roots = self.workspace.borrow().roots().to_vec();
        let listing = gio::spawn_blocking(move || Workspace::list_roots(&roots)).await.unwrap_or_default();
        self.apply_listing_and_prune(listing);
    }

    /// Adds a repository or folder, lists it and selects its first worktree.
    pub fn add_path(self: &Rc<Self>, path: String) {
        let added = self.workspace.borrow_mut().add_root(&path);
        let root = match added {
            Ok(root) => root,
            Err(message) => {
                self.workspace.borrow_mut().error = Some(message);
                self.changed();
                return;
            }
        };
        glib::spawn_future_local(glib::clone!(
            #[weak(rename_to = app)]
            self,
            async move {
                app.list_and_apply().await;
                let first = app.workspace.borrow().visible_trees(&root).first().map(|tree| tree.path.clone());
                if let Some(first) = first {
                    app.workspace.borrow_mut().select_path(&first);
                }
                app.changed();
                app.focus_terminal_soon();
            }
        ));
    }

    pub fn add_repository(self: &Rc<Self>) {
        let parent = self.gtk_window();
        glib::spawn_future_local(glib::clone!(
            #[weak(rename_to = app)]
            self,
            async move {
                if let Some(path) = dialogs::choose_folder(&parent).await {
                    app.add_path(path);
                }
            }
        ));
    }

    pub fn new_tab(self: &Rc<Self>) {
        let selected = self.workspace.borrow().selected.as_ref().map(|tree| tree.path.clone());
        match selected {
            Some(path) => {
                self.workspace.borrow_mut().add_tab(&path);
            }
            None => self.workspace.borrow_mut().error = Some("Select a worktree first. Add a repository with Ctrl+Shift+O if you have none.".into()),
        }
        self.changed();
        self.focus_terminal_soon();
    }

    pub fn switch_tab(self: &Rc<Self>, path: &str, id: Id) {
        self.workspace.borrow_mut().switch_tab(path, id);
        self.changed();
        self.focus_terminal_soon();
    }

    pub fn cycle_tab(self: &Rc<Self>, offset: i32) {
        let selected = self.workspace.borrow().selected.as_ref().map(|tree| tree.path.clone());
        if let Some(path) = selected {
            self.workspace.borrow_mut().cycle_tab(&path, isize::try_from(offset).unwrap_or(0));
        }
        self.changed();
        self.focus_terminal_soon();
    }

    pub fn close_active_tab(self: &Rc<Self>) {
        let target = {
            let workspace = self.workspace.borrow();
            workspace.selected.as_ref().and_then(|tree| workspace.active_tab_id(&tree.path).map(|id| (tree.path.clone(), id)))
        };
        if let Some((path, id)) = target {
            self.close_tab(path, id);
        }
    }

    pub fn new_worktree(self: &Rc<Self>) {
        let parent = self.gtk_window();
        let weak = Rc::downgrade(self);
        dialogs::branch_entry(&parent, move |branch| {
            if let Some(app) = weak.upgrade() {
                app.create_worktree(branch);
            }
        });
    }

    pub fn create_worktree(self: &Rc<Self>, branch: String) {
        let job = self.workspace.borrow_mut().prepare_create(&branch);
        let Some(job) = job else {
            self.changed();
            return;
        };
        glib::spawn_future_local(glib::clone!(
            #[weak(rename_to = app)]
            self,
            async move {
                let result = gio::spawn_blocking(move || job.run()).await.unwrap_or_else(|_| Err("The worker thread failed.".into()));
                let created = app.workspace.borrow_mut().finish_create(result);
                app.list_and_apply().await;
                if let Some(path) = created {
                    app.workspace.borrow_mut().select_path(&path);
                }
                app.changed();
                app.focus_terminal_soon();
            }
        ));
    }

    pub fn remove_worktree(self: &Rc<Self>) {
        let selected = self.workspace.borrow().selected.clone();
        let Some(tree) = selected else {
            self.workspace.borrow_mut().error = Some("Select a worktree to remove first.".into());
            self.changed();
            return;
        };
        let parent = self.gtk_window();
        glib::spawn_future_local(glib::clone!(
            #[weak(rename_to = app)]
            self,
            async move {
                let detail = format!("This deletes the checkout at {}. The branch {} is kept. Uncommitted files block the removal.", tree.path, tree.branch);
                if dialogs::confirm(&parent, "Remove this worktree?", &detail, "Remove Worktree").await {
                    app.remove_worktree_confirmed(tree).await;
                } else {
                    app.focus_terminal();
                }
            }
        ));
    }

    pub fn remove_repository(self: &Rc<Self>) {
        let root = self.workspace.borrow().root_to_remove();
        let Some(root) = root else {
            self.workspace.borrow_mut().error = Some("Select the repository you want to remove first.".into());
            self.changed();
            return;
        };
        let parent = self.gtk_window();
        glib::spawn_future_local(glib::clone!(
            #[weak(rename_to = app)]
            self,
            async move {
                let detail = "Grove forgets this repository and ends its terminals. Files, branches and worktrees on disk are not changed.";
                if dialogs::confirm(&parent, &format!("Remove {root} from Grove?"), detail, "Remove from Grove").await {
                    app.remove_repository_confirmed(root).await;
                } else {
                    app.focus_terminal();
                }
            }
        ));
    }

    async fn remove_repository_confirmed(self: &Rc<Self>, root: String) {
        let removal = self.workspace.borrow_mut().prepare_remove_root(&root);
        let Some(removal) = removal else {
            self.changed();
            return;
        };
        let (removal, result) = gio::spawn_blocking(move || {
            let result = removal.end.run();
            (removal, result)
        })
        .await
        .expect("worker thread");
        let ended = self.workspace.borrow_mut().finish_remove_root(&removal, result);
        self.drop_panes(&ended);
        self.list_and_apply().await;
        self.changed();
        self.focus_terminal_soon();
    }

    pub fn next_attention(self: &Rc<Self>) {
        let next = {
            let sample = self.sample();
            self.workspace.borrow().next_attention(&sample)
        };
        if let Some(tree) = next {
            self.workspace.borrow_mut().select_path(&tree.path);
        }
        self.changed();
        self.focus_terminal_soon();
    }

    /// Zoom step (+1/-1) or reset (0). Terminals and settings.json follow.
    pub fn zoom(self: &Rc<Self>, delta: i32) {
        let scale = {
            let mut settings = self.settings.borrow_mut();
            settings.zoom(delta);
            settings.font_scale
        };
        for pane in self.panes.borrow().values() {
            pane.terminal.set_font_scale(scale);
        }
        let saved = settings::save(&self.settings_path, &self.settings.borrow());
        if let Err(message) = saved {
            self.workspace.borrow_mut().error = Some(message);
            self.changed();
        }
    }

    pub fn copy(&self) {
        if let Some(terminal) = self.active_terminal() {
            TerminalExt::copy_clipboard_format(&terminal, vte::Format::Text);
        }
    }

    pub fn paste(&self) {
        if let Some(terminal) = self.active_terminal() {
            TerminalExt::paste_clipboard(&terminal);
        }
    }

    /// Verification only: pointer-style actions from `<GROVE_VERIFY_PATH>/grove-control`
    /// (`select <path>` or `action win.<name>`). Keyboard flows use xdotool instead.
    fn run_verification_commands(self: &Rc<Self>) {
        let Some(directory) = self.verification.clone() else { return };
        let control = directory.join("grove-control");
        let Ok(text) = std::fs::read_to_string(&control) else { return };
        let _ = std::fs::remove_file(&control);
        for line in text.lines() {
            if let Some(path) = line.strip_prefix("select ") {
                self.select(path);
            } else if let Some(action) = line.strip_prefix("action ") {
                let window = self.window.borrow().clone();
                if let Some(window) = window {
                    let _ = WidgetExt::activate_action(&window.window, action, None);
                }
            }
        }
    }

    /// Verification only: a JSON snapshot of what the window shows, read by checks/linux_app_check.py.
    fn write_runtime(&self, state: &WindowState) {
        let Some(directory) = &self.verification else { return };
        let panes: Vec<serde_json::Value> = self
            .panes
            .borrow()
            .values()
            .map(|pane| {
                serde_json::json!({
                    "id": pane.id.upper(),
                    "state": pane.state().as_mac_state(),
                    "session": pane.session,
                })
            })
            .collect();
        let sidebar: Vec<serde_json::Value> =
            state.sidebar.iter().map(|row| serde_json::json!({ "accessible": row.accessible_label(), "key": row.key() })).collect();
        let error = self.workspace.borrow().error.clone();
        let terminal_width = self.active_terminal().map(|terminal| terminal.width());
        let document = serde_json::json!({
            "title": state.title,
            "selected": state.selected,
            "header": state.header,
            "sidebar": sidebar,
            "panes": panes,
            "notice": state.notice,
            "persistentNotice": state.persistent_notice,
            "error": error,
            "activeTerminalWidth": terminal_width,
            "tabsPerWorktree": state.notebooks.iter().map(|(path, tabs, active)| serde_json::json!({"path": path, "tabs": tabs.len(), "active": active})).collect::<Vec<_>>(),
        });
        let _ = std::fs::write(directory.join("grove-runtime.json"), document.to_string());
    }

    /// Coalesces many model changes into one `refresh` on the next main-loop turn.
    pub fn changed(self: &Rc<Self>) {
        if self.refresh_pending.replace(true) {
            return;
        }
        glib::idle_add_local_once(glib::clone!(
            #[weak(rename_to = app)]
            self,
            move || {
                app.refresh_pending.set(false);
                app.refresh();
            }
        ));
    }

    /// Creates terminals for every saved pane (all worktrees), then applies the WindowState.
    pub fn refresh(self: &Rc<Self>) {
        let Some(window) = self.window.borrow().clone() else { return };
        // Collect first: the loop body borrows the workspace mutably.
        let saved_panes = self.workspace.borrow().spawnable_panes();
        for (path, record) in saved_panes {
            if !self.panes.borrow().contains_key(&record.id) {
                let weak = Rc::downgrade(self);
                let on_change: Rc<dyn Fn()> = Rc::new(move || {
                    if let Some(app) = weak.upgrade() {
                        app.changed();
                    }
                });
                let pane = Pane::spawn(&record, &path, &self.launch, self.settings.borrow().font_scale, on_change);
                self.panes.borrow_mut().insert(record.id, pane);
                self.workspace.borrow_mut().clear_command(record.id);
            }
        }
        let state = WindowState::from(&*self.workspace.borrow());
        let panes = self.panes.borrow();
        window.apply(&state, &|id| panes.get(&id).map(|pane| pane.page.clone().upcast()));
        drop(panes);
        self.write_runtime(&state);
        self.show_error_if_needed();
    }

    fn show_error_if_needed(self: &Rc<Self>) {
        if self.showing_error.get() {
            return;
        }
        let Some(message) = self.workspace.borrow().error.clone() else { return };
        self.showing_error.set(true);
        let parent = self.gtk_window();
        glib::spawn_future_local(glib::clone!(
            #[weak(rename_to = app)]
            self,
            async move {
                let title = grove_core::workspace::dialog_title(&message);
                dialogs::error(&parent, title, &grove_core::workspace::explain(&message)).await;
                app.showing_error.set(false);
                // A newer error that arrived while this one was shown is shown next.
                let mut workspace = app.workspace.borrow_mut();
                if workspace.error.as_deref() == Some(message.as_str()) {
                    workspace.error = None;
                }
                drop(workspace);
                app.changed();
                app.focus_terminal();
            }
        ));
    }

    fn sample(&self) -> impl Fn(Id) -> PaneSample + '_ {
        move |id| {
            let panes = self.panes.borrow();
            let Some(pane) = panes.get(&id) else {
                return PaneSample { state: None, prompt_on_screen: false };
            };
            let state = pane.state();
            let prompt = state.samples_screen() && {
                let rows = match &pane.session {
                    Some(_) => self.captured.borrow().get(&id).cloned().unwrap_or_default(),
                    None => pane.vte_rows(),
                };
                let bottom = scan_window(&rows, agent_prompt::ROWS_TO_SCAN);
                agent_prompt::awaits_input(&bottom)
            };
            PaneSample { state: Some(state), prompt_on_screen: prompt }
        }
    }

    /// Every poll interval: list worktrees (only while the window is active), capture
    /// tmux screens on a worker thread, then commit a status sample.
    pub fn tick(self: &Rc<Self>) {
        self.run_verification_commands();
        if self.ticking.replace(true) {
            return;
        }
        let active = self.window.borrow().as_ref().is_some_and(|w| w.window.is_active()) || self.verification.is_some();
        let roots = self.workspace.borrow().roots().to_vec();
        let sessions: Vec<(Id, String)> = self.panes.borrow().values().filter_map(|p| p.session.clone().map(|s| (p.id, s))).collect();
        let tmux_path = match &self.launch.backend {
            Backend::Tmux(path) => Some(path.clone()),
            _ => None,
        };
        glib::spawn_future_local(glib::clone!(
            #[weak(rename_to = app)]
            self,
            async move {
                let work = gio::spawn_blocking(move || {
                    let listing = if active { Some(Workspace::list_roots(&roots)) } else { None };
                    let captured: BTreeMap<Id, Vec<String>> = match &tmux_path {
                        Some(tmux) => sessions.iter().filter_map(|(id, name)| tmux::capture_rows(name, tmux).map(|rows| (*id, rows))).collect(),
                        None => BTreeMap::new(),
                    };
                    (listing, captured)
                });
                let Ok((listing, captured)) = work.await else {
                    app.ticking.set(false);
                    return;
                };
                *app.captured.borrow_mut() = captured;
                if let Some(listing) = listing {
                    app.apply_listing_and_prune(listing);
                }
                let sample = app.sample();
                app.workspace.borrow_mut().record_status_snapshot(&sample);
                drop(sample);
                app.ticking.set(false);
                app.changed();
            }
        ));
    }

    pub fn close_tab(self: &Rc<Self>, path: String, id: Id) {
        let parent = self.gtk_window();
        glib::spawn_future_local(glib::clone!(
            #[weak(rename_to = app)]
            self,
            async move {
                let detail =
                    "Closing a tab ends its terminal session and any program running in it. Quitting Grove (Ctrl+Shift+Q) keeps sessions running instead.";
                if !dialogs::confirm(&parent, "Close this tab?", detail, "Close Tab").await {
                    app.focus_terminal();
                    return;
                }
                let Some(job) = app.workspace.borrow_mut().prepare_close_tab(&path, id) else {
                    return;
                };
                let result = gio::spawn_blocking(move || job.run()).await.unwrap_or_else(|_| Err("The worker thread failed.".into()));
                let ended = app.workspace.borrow_mut().finish_close_tab(&path, id, result);
                app.drop_panes(&ended);
                app.changed();
                app.focus_terminal_soon();
            }
        ));
    }

    async fn remove_worktree_confirmed(self: &Rc<Self>, tree: Worktree) {
        let Some(job) = self.workspace.borrow_mut().prepare_remove(&tree) else {
            self.changed();
            return;
        };
        let (job, outcome) = gio::spawn_blocking(move || {
            let outcome = job.run();
            (job, outcome)
        })
        .await
        .expect("worker thread");
        let removed = matches!(outcome, grove_core::workspace::RemoveOutcome::Removed);
        let ended = self.workspace.borrow_mut().finish_remove(&job, outcome);
        if removed {
            self.drop_panes(&ended);
        } else {
            self.end_panes(&ended);
        }
        let roots = self.workspace.borrow().roots().to_vec();
        let listing = gio::spawn_blocking(move || Workspace::list_roots(&roots)).await.unwrap_or_default();
        self.apply_listing_and_prune(listing);
        self.changed();
    }
}
