//! The application: owns the workspace model, the terminals and the window,
//! and turns user actions into workspace jobs. Blocking work (Git, tmux, gh)
//! runs on worker threads; results come back on the GLib main loop.
use crate::dialogs;
use crate::palette;
use crate::terminal::{Context, Launch, Look, Pane};
use crate::window::{Extras, Window};
use gtk::gio;
use gtk::glib;
use gtk::prelude::*;
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};
use stirro_core::agent_prompt::AgentActivity;
use stirro_core::attention::AttentionKind;
use stirro_core::deeplink;
use stirro_core::git::{self, Worktree};
use stirro_core::legacy;
use stirro_core::open_target::{self, Target};
use stirro_core::paths;
use stirro_core::performance::{self, Profile, Tier};
use stirro_core::poll::PollBackoff;
use stirro_core::process::{self, Cancel};
use stirro_core::rows::scan_window;
use stirro_core::scripts;
use stirro_core::settings::{self, Settings};
use stirro_core::state::{Id, Store};
use stirro_core::status::{PaneSample, TerminalState};
use stirro_core::tmux::{self, Backend};
use stirro_core::window_state::{SidebarOptions, WindowState};
use stirro_core::workspace::{LinkAction, Workspace};
use stirro_core::{agent_prompt, files};
use vte::prelude::*;

/// How soon a changed status is sampled again. Longer than a program's screen redraw.
const CONFIRM_DELAY: Duration = Duration::from_millis(300);

pub struct App {
    pub application: gtk::Application,
    pub workspace: RefCell<Workspace>,
    pub window: RefCell<Option<Rc<Window>>>,
    pub panes: RefCell<BTreeMap<Id, Rc<Pane>>>,
    /// tmux (or not) as STIRRO_TMUX and the system allow; Settings may still turn persistence off.
    available: Launch,
    pub settings: RefCell<Settings>,
    settings_path: PathBuf,
    pub verification: Option<PathBuf>,
    /// Held for the life of the process: a second copy in this session stops at startup.
    _instance_lock: File,
    /// The startup notice about tmux (missing, off, unwritable configuration).
    base_notice: Option<String>,
    captured: RefCell<BTreeMap<Id, Vec<String>>>,
    refresh_pending: Cell<bool>,
    showing_error: Cell<bool>,
    /// A worktree listing, or a status sample, started by the poll is still running.
    listing: Cell<bool>,
    sampling: Cell<bool>,
    /// The second status sample after a change is scheduled.
    confirming: Cell<bool>,
    /// Listings are numbered when they start; one older than the last applied is dropped, so a
    /// slow listing cannot undo a worktree that was just created, selected or removed.
    listings_started: Cell<u64>,
    listing_applied: Cell<u64>,
    slow_running: Cell<bool>,
    polling_pull_requests: Cell<bool>,
    ticks: Cell<u64>,
    focused: Cell<Option<Id>>,
    pub changes_visible: Cell<bool>,
    pub files_visible: Cell<bool>,
    cancel: RefCell<Option<Cancel>>,
    notice_timer: Cell<u64>,
    css: gtk::CssProvider,
    /// Verification only: notifications that were sent (there is no notification server under Xvfb).
    sent_notifications: RefCell<Vec<String>>,
    /// What each terminal's agent is doing, from the last samples, and the clock they use.
    activity: RefCell<BTreeMap<Id, AgentActivity>>,
    working: RefCell<BTreeSet<Id>>,
    finished: RefCell<BTreeSet<Id>>,
    started: Instant,
    /// When each worktree's Git summary is due, and the worktrees whose terminals changed since.
    diff_polls: RefCell<PollBackoff>,
    active_paths: RefCell<BTreeSet<String>>,
    /// The Changes view compares with the base instead of HEAD.
    since_base: Cell<bool>,
    /// The result of the last terminal search, for the verification snapshot.
    last_find: Cell<Option<bool>>,
    /// The system's power saver mode (Auto's trigger), and the tier last applied.
    power_saver: Cell<bool>,
    applied_tier: Cell<Option<Tier>>,
    power_monitor: RefCell<Option<gio::PowerProfileMonitor>>,
}

impl App {
    pub fn new(application: &gtk::Application, verification: Option<PathBuf>, instance_lock: File) -> Rc<App> {
        let requested = tmux::backend();
        if let Backend::Tmux(tmux) = &requested {
            legacy::adopt_sessions(tmux::sessions_on(legacy::NAME, tmux));
        }
        // Before anything is read: the first launch takes over what Grove saved.
        let copied = legacy::copy_saved_data();
        let config = tmux::materialize_config(&paths::runtime_dir());
        let mut workspace = Workspace::open(Store::new(paths::state_dir().join("workspace.json")), requested.clone());
        let effective = tmux::effective_backend(requested.clone(), config.is_ok(), workspace.storage_blocked());
        workspace.backend = effective.clone();
        if let Err(message) = copied {
            workspace.error = Some(message);
        }
        let setting = tmux::setting();
        let base_notice =
            tmux::persistence_notice(&requested, &effective, config.as_ref().err().map(String::as_str), workspace.storage_blocked(), setting.as_deref());
        let available = Launch { backend: effective, config: config.unwrap_or_default(), shell: paths::login_shell() };
        let settings_path = paths::config_dir().join("settings.json");
        let settings = settings::load(&settings_path);
        workspace.base_ref = settings.base_ref.clone();
        workspace.fetch_before_create = settings.fetch_before_create;
        workspace.triage_sort = settings.triage_sort;
        workspace.show_archived = settings.show_archived;
        let live = match &available.backend {
            Backend::Tmux(tmux) if settings.persistent_terminals => tmux::live_sessions(tmux),
            _ => Default::default(),
        };
        workspace.hold_ended_panes(&live);
        let app = Rc::new(App {
            application: application.clone(),
            workspace: RefCell::new(workspace),
            window: RefCell::new(None),
            panes: RefCell::new(BTreeMap::new()),
            available,
            settings: RefCell::new(settings),
            settings_path,
            verification,
            _instance_lock: instance_lock,
            base_notice,
            captured: RefCell::new(BTreeMap::new()),
            refresh_pending: Cell::new(false),
            showing_error: Cell::new(false),
            listing: Cell::new(false),
            sampling: Cell::new(false),
            confirming: Cell::new(false),
            listings_started: Cell::new(0),
            listing_applied: Cell::new(0),
            slow_running: Cell::new(false),
            polling_pull_requests: Cell::new(false),
            ticks: Cell::new(0),
            focused: Cell::new(None),
            changes_visible: Cell::new(false),
            files_visible: Cell::new(false),
            cancel: RefCell::new(None),
            notice_timer: Cell::new(0),
            css: gtk::CssProvider::new(),
            sent_notifications: RefCell::new(Vec::new()),
            activity: RefCell::new(BTreeMap::new()),
            working: RefCell::new(BTreeSet::new()),
            finished: RefCell::new(BTreeSet::new()),
            started: Instant::now(),
            diff_polls: RefCell::new(PollBackoff::default()),
            active_paths: RefCell::new(BTreeSet::new()),
            since_base: Cell::new(false),
            last_find: Cell::new(None),
            power_saver: Cell::new(false),
            applied_tier: Cell::new(None),
            power_monitor: RefCell::new(None),
        });
        app.update_persistence_notice();
        app
    }

    // MARK: Basics

    pub fn gtk_window(&self) -> gtk::Window {
        self.window.borrow().as_ref().expect("the window exists once activated").window.clone().upcast()
    }

    pub fn main_window(&self) -> Option<Rc<Window>> {
        self.window.borrow().clone()
    }

    pub fn poll_interval(&self) -> Duration {
        Duration::from_millis(1000)
    }

    /// How new panes start: tmux only when it is available and Settings keeps persistence on.
    fn launch(&self) -> Launch {
        let mut launch = self.available.clone();
        if matches!(launch.backend, Backend::Tmux(_)) && !self.settings.borrow().persistent_terminals {
            launch.backend = Backend::Disabled;
        }
        launch
    }

    fn update_persistence_notice(&self) {
        let mut parts: Vec<String> = self.base_notice.iter().cloned().collect();
        if matches!(self.available.backend, Backend::Tmux(_)) && !self.settings.borrow().persistent_terminals {
            parts.push("New terminals are not persistent (turned off in Settings). Quitting Stirro ends them.".into());
        }
        self.workspace.borrow_mut().persistent_notice = (!parts.is_empty()).then(|| parts.join(" "));
    }

    fn look(&self) -> Look {
        let settings = self.settings.borrow();
        Look { font: settings.font_description(), scale: settings.font_scale, light: self.light_theme(), steady_cursor: !self.tier().animations() }
    }

    fn light_theme(&self) -> bool {
        match self.settings.borrow().appearance.as_str() {
            "light" => true,
            "dark" => false,
            _ => gtk::Settings::default().is_some_and(|settings| {
                !settings.is_gtk_application_prefer_dark_theme() && !settings.gtk_theme_name().is_some_and(|name| name.to_lowercase().contains("dark"))
            }),
        }
    }

    /// Applies the appearance setting and Stirro's own styles.
    pub fn apply_theme(&self) {
        if let Some(settings) = gtk::Settings::default() {
            match self.settings.borrow().appearance.as_str() {
                "light" => settings.set_gtk_application_prefer_dark_theme(false),
                "dark" => settings.set_gtk_application_prefer_dark_theme(true),
                _ => settings.reset_property("gtk-application-prefer-dark-theme"),
            }
        }
        self.css.load_from_string(&crate::style::css(self.light_theme()));
        if let Some(display) = gtk::gdk::Display::default() {
            gtk::style_context_add_provider_for_display(&display, &self.css, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
        }
    }

    /// Auto's active triggers (the system's power saver mode).
    pub fn performance_triggers(&self) -> Vec<&'static str> {
        if self.power_saver.get() {
            vec![performance::POWER_SAVER]
        } else {
            Vec::new()
        }
    }

    /// The tier in effect: the saved profile, and for Auto the power saver mode.
    pub fn tier(&self) -> Tier {
        Profile::from_id(&self.settings.borrow().performance_profile).tier(&self.performance_triggers())
    }

    /// Follows the system's power saver mode for Auto (GLib's power profile monitor).
    pub fn watch_power_saver(self: &Rc<Self>) {
        let monitor = gio::PowerProfileMonitor::get_default();
        self.power_saver.set(monitor.is_power_saver_enabled());
        let weak = Rc::downgrade(self);
        monitor.connect_notify_local(Some("power-saver-enabled"), move |monitor, _| {
            if let Some(app) = weak.upgrade() {
                app.power_saver.set(monitor.is_power_saver_enabled());
                app.apply_tier();
                app.changed();
            }
        });
        *self.power_monitor.borrow_mut() = Some(monitor);
        self.apply_tier();
    }

    /// Applies the tier's effects when it changes: steady cursors and no GTK animations when Efficient.
    pub fn apply_tier(&self) {
        let tier = self.tier();
        if self.applied_tier.replace(Some(tier)) == Some(tier) {
            return;
        }
        if let Some(settings) = gtk::Settings::default() {
            if tier.animations() {
                settings.reset_property("gtk-enable-animations");
            } else {
                settings.set_gtk_enable_animations(false);
            }
        }
        let look = self.look();
        for pane in self.panes.borrow().values() {
            pane.apply_look(&look);
        }
    }

    /// The selected worktree's active tab: (path, tab id).
    fn active_tab(&self) -> Option<(String, Id)> {
        let workspace = self.workspace.borrow();
        let path = workspace.selected.as_ref()?.path.clone();
        let tab = workspace.active_tab_id(&path)?;
        Some((path, tab))
    }

    /// The pane that has focus in the active tab, else the tab's first pane.
    fn active_pane_id(&self) -> Option<Id> {
        let (path, tab) = self.active_tab()?;
        let workspace = self.workspace.borrow();
        let record = workspace.tabs(&path).iter().find(|candidate| candidate.id == tab)?;
        let focused = self.focused.get().filter(|id| record.panes.iter().any(|pane| pane.id == *id));
        focused.or_else(|| record.panes.first().map(|pane| pane.id))
    }

    fn active_pane(&self) -> Option<Rc<Pane>> {
        let id = self.active_pane_id()?;
        self.panes.borrow().get(&id).cloned()
    }

    fn active_terminal(&self) -> Option<vte::Terminal> {
        self.active_pane().map(|pane| pane.terminal.clone())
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

    fn report(self: &Rc<Self>, message: String) {
        self.workspace.borrow_mut().error = Some(message);
        self.changed();
    }

    // MARK: Selection and listing

    pub fn select(self: &Rc<Self>, path: &str) {
        self.workspace.borrow_mut().select_path(path);
        self.changed();
        self.refresh_changes();
        self.focus_terminal_soon();
    }

    /// Numbers a listing that is about to start, for `apply_listing_and_prune`.
    fn start_listing(&self) -> u64 {
        let number = self.listings_started.get() + 1;
        self.listings_started.set(number);
        number
    }

    /// Applies a listing unless a newer one was applied already. Panes of worktrees that vanished are stopped: their tmux sessions end and their terminals are dropped.
    fn apply_listing_and_prune(self: &Rc<Self>, number: u64, listing: stirro_core::workspace::Listing) {
        if number < self.listing_applied.get() {
            return;
        }
        self.listing_applied.set(number);
        let dropped = self.workspace.borrow_mut().apply_listing(listing);
        if dropped.is_empty() {
            return;
        }
        self.drop_panes(&dropped);
        let job = stirro_core::workspace::EndJob { backend: self.workspace.borrow().backend.clone(), panes: dropped };
        glib::spawn_future_local(async move {
            let _ = gio::spawn_blocking(move || job.run()).await;
        });
    }

    async fn list_and_apply(self: &Rc<Self>) {
        let roots = self.workspace.borrow().roots().to_vec();
        let number = self.start_listing();
        let Ok(listing) = gio::spawn_blocking(move || Workspace::list_roots(&roots)).await else { return };
        self.apply_listing_and_prune(number, listing);
    }

    /// Lists every repository again and refreshes the Changes view.
    pub fn refresh_all(self: &Rc<Self>) {
        glib::spawn_future_local(glib::clone!(
            #[weak(rename_to = app)]
            self,
            async move {
                app.list_and_apply().await;
                app.changed();
                app.refresh_changes();
                app.refresh_diff_stats();
                if let Some(window) = app.main_window() {
                    window.files.reload();
                }
            }
        ));
    }

    /// Adds a repository or folder, lists it and selects its first worktree.
    pub fn add_path(self: &Rc<Self>, path: String) {
        let added = self.workspace.borrow_mut().add_root(&path);
        let root = match added {
            Ok(root) => root,
            Err(message) => return self.report(message),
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
                app.refresh_changes();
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
                if let Some(path) = dialogs::choose_folder(&parent, "Add a repository or folder").await {
                    app.add_path(path);
                }
            }
        ));
    }

    pub fn select_index(self: &Rc<Self>, index: usize) {
        if self.workspace.borrow_mut().select_index(index) {
            self.changed();
            self.refresh_changes();
            self.focus_terminal_soon();
        }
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

    pub fn sidebar_search(self: &Rc<Self>, text: &str) {
        self.workspace.borrow_mut().search = text.to_string();
        self.changed();
    }

    pub fn toggle_collapse(self: &Rc<Self>, root: &str) {
        self.workspace.borrow_mut().toggle_collapsed(root);
        self.changed();
    }

    /// Shows or hides archived worktrees, and remembers it in settings.json (Settings → General).
    pub fn set_show_archived(self: &Rc<Self>, show: bool) {
        self.workspace.borrow_mut().show_archived = show;
        self.update_settings(|settings| settings.show_archived = show);
        self.changed();
    }

    fn selected_path(&self) -> Option<String> {
        self.workspace.borrow().selected.as_ref().map(|tree| tree.path.clone())
    }

    fn require_selected(self: &Rc<Self>) -> Option<String> {
        let path = self.selected_path();
        if path.is_none() {
            self.report("Select a worktree first. Add a repository with Ctrl+Shift+O if you have none.".into());
        }
        path
    }

    // MARK: Tabs and splits

    pub fn new_tab(self: &Rc<Self>) {
        if let Some(path) = self.require_selected() {
            self.workspace.borrow_mut().add_tab(&path);
            self.changed();
            self.focus_terminal_soon();
        }
    }

    pub fn switch_tab(self: &Rc<Self>, path: &str, id: Id) {
        self.workspace.borrow_mut().switch_tab(path, id);
        self.changed();
        self.focus_terminal_soon();
    }

    pub fn cycle_tab(self: &Rc<Self>, offset: i32) {
        if let Some(path) = self.selected_path() {
            self.workspace.borrow_mut().cycle_tab(&path, isize::try_from(offset).unwrap_or(0));
        }
        self.changed();
        self.focus_terminal_soon();
    }

    /// Ctrl+Shift+W: closes the focused split of a split tab, otherwise the tab (both ask first).
    pub fn close_focused(self: &Rc<Self>) {
        let Some((path, tab)) = self.active_tab() else { return };
        let panes = self.workspace.borrow().tabs(&path).iter().find(|candidate| candidate.id == tab).map(|record| record.panes.len()).unwrap_or(0);
        match (panes > 1, self.active_pane_id()) {
            (true, Some(pane)) => self.close_pane(path, tab, pane),
            _ => self.close_tab(path, tab),
        }
    }

    pub fn close_tab(self: &Rc<Self>, path: String, id: Id) {
        let parent = self.gtk_window();
        glib::spawn_future_local(glib::clone!(
            #[weak(rename_to = app)]
            self,
            async move {
                let detail =
                    "Closing a tab ends its terminal sessions and any program running in them. Quitting Stirro (Ctrl+Shift+Q) keeps sessions running instead.";
                if !dialogs::confirm(&parent, "Close this tab?", detail, "Close Tab").await {
                    app.focus_terminal();
                    return;
                }
                let Some(job) = app.workspace.borrow_mut().prepare_close_tab(&path, id) else { return };
                let result = gio::spawn_blocking(move || job.run()).await.unwrap_or_else(|_| Err("The worker thread failed.".into()));
                let ended = app.workspace.borrow_mut().finish_close_tab(&path, id, result);
                app.drop_panes(&ended);
                app.changed();
                app.focus_terminal_soon();
            }
        ));
    }

    pub fn close_pane(self: &Rc<Self>, path: String, tab: Id, pane: Id) {
        let parent = self.gtk_window();
        glib::spawn_future_local(glib::clone!(
            #[weak(rename_to = app)]
            self,
            async move {
                let detail = "This ends the terminal session and running commands in this pane. Other panes stay open.";
                if !dialogs::confirm(&parent, "Close this split?", detail, "Close Split").await {
                    app.focus_terminal();
                    return;
                }
                let Some(job) = app.workspace.borrow_mut().prepare_close_pane(&path, tab, pane) else { return };
                let result = gio::spawn_blocking(move || job.run()).await.unwrap_or_else(|_| Err("The worker thread failed.".into()));
                let closed = app.workspace.borrow_mut().finish_close_pane(&path, tab, pane, result);
                app.drop_panes(&closed);
                if app.focused.get() == Some(pane) {
                    app.focused.set(None);
                }
                app.changed();
                app.focus_terminal_soon();
            }
        ));
    }

    /// Splits the active tab beside the focused pane: `vertical` is left / right.
    pub fn split(self: &Rc<Self>, vertical: bool) {
        // Nothing to split in a worktree without terminals: this opens its first.
        let Some((path, tab)) = self.active_tab() else { return self.new_tab() };
        let focused = self.active_pane_id();
        let new = self.workspace.borrow_mut().split(&path, tab, focused, vertical);
        self.changed();
        if let Some(new) = new {
            self.focused.set(Some(new));
            self.focus_terminal_soon();
        }
    }

    pub fn rename_tab(self: &Rc<Self>, path: String, tab: Id) {
        let current = self.workspace.borrow().tabs(&path).iter().find(|candidate| candidate.id == tab).map(|record| record.name.clone());
        let Some(current) = current else { return };
        let weak = Rc::downgrade(self);
        let spec = dialogs::Entry {
            title: "Rename terminal tab",
            placeholder: "Tab name",
            initial: &current,
            button: "Save",
            accessible: "Tab name",
            ..Default::default()
        };
        dialogs::text_entry(
            &self.gtk_window(),
            spec,
            Rc::new(|text: &str| (text.chars().count() > 100).then(|| "Use at most 100 characters.".to_string())),
            move |name| {
                if let Some(app) = weak.upgrade() {
                    app.workspace.borrow_mut().rename_tab(&path, tab, &name);
                    app.changed();
                    app.focus_terminal_soon();
                }
            },
        );
    }

    pub fn move_tab(self: &Rc<Self>, path: &str, tab: Id, offset: isize) {
        self.workspace.borrow_mut().move_tab(path, tab, offset);
        self.changed();
    }

    pub fn note_focus(self: &Rc<Self>, pane: Id) {
        if self.focused.replace(Some(pane)) != Some(pane) {
            self.changed();
        }
    }

    // MARK: Worktrees

    pub fn new_worktree(self: &Rc<Self>) {
        if self.require_selected().is_none() {
            return;
        }
        let weak = Rc::downgrade(self);
        let (repository, base) = {
            let workspace = self.workspace.borrow();
            let repository = workspace.selected_root().map(|root| stirro_core::window_state::display_name(&root)).unwrap_or_default();
            (repository, workspace.base_label(&self.settings.borrow().base_ref))
        };
        dialogs::branch_entry(&self.gtk_window(), &repository, &base, move |branch| {
            if let Some(app) = weak.upgrade() {
                app.create_worktree(branch);
            }
        });
    }

    /// Fetches first when Settings asks (cancellable), creates the worktree, selects it and runs its Setup scripts.
    pub fn create_worktree(self: &Rc<Self>, branch: String) {
        let job = self.workspace.borrow_mut().prepare_create(&branch);
        let Some(job) = job else {
            self.changed();
            return;
        };
        let cancel = Cancel::new();
        if job.fetch {
            *self.cancel.borrow_mut() = Some(cancel.clone());
            self.workspace.borrow_mut().progress = Some(format!("Fetching before creating “{branch}”…"));
            self.changed();
        }
        glib::spawn_future_local(glib::clone!(
            #[weak(rename_to = app)]
            self,
            async move {
                let root = job.root.clone();
                let result = gio::spawn_blocking(move || job.run_with(&cancel)).await.unwrap_or_else(|_| Err("The worker thread failed.".into()));
                app.workspace.borrow_mut().progress = None;
                *app.cancel.borrow_mut() = None;
                let created = app.workspace.borrow_mut().finish_create(result);
                app.list_and_apply().await;
                if let Some(path) = created {
                    let mut workspace = app.workspace.borrow_mut();
                    if workspace.select_path(&path) {
                        workspace.run_setup_scripts(&root);
                    }
                }
                app.changed();
                app.refresh_changes();
                app.focus_terminal_soon();
            }
        ));
    }

    pub fn remove_worktree(self: &Rc<Self>) {
        match self.selected_path() {
            Some(path) => self.remove_path(&path),
            None => self.report("Select a worktree to remove first.".into()),
        }
    }

    /// Shows the removal window with the worktree's risks (unpushed commits, running programs).
    pub fn remove_path(self: &Rc<Self>, path: &str) {
        let tree = self.workspace.borrow().tree_for_path(path);
        let Some(tree) = tree else { return };
        let panes: Vec<Rc<Pane>> = {
            let workspace = self.workspace.borrow();
            let map = self.panes.borrow();
            workspace.tabs(path).iter().flat_map(|tab| tab.panes.iter()).filter_map(|pane| map.get(&pane.id).cloned()).collect()
        };
        let tmux_path = match &self.available.backend {
            Backend::Tmux(path) => Some(path.clone()),
            _ => None,
        };
        let shell = self.available.shell.clone();
        let plain_running = panes.iter().filter(|pane| pane.session.is_none() && pane.runs_program()).count();
        let sessions: Vec<String> = panes.iter().filter_map(|pane| pane.session.clone()).collect();
        let parent = self.gtk_window();
        glib::spawn_future_local(glib::clone!(
            #[weak(rename_to = app)]
            self,
            async move {
                let scan = tree.path.clone();
                let (unpushed, tmux_running, ignored) = gio::spawn_blocking(move || {
                    let running = match &tmux_path {
                        Some(tmux) => {
                            sessions.iter().filter(|name| tmux::pane_command(name, tmux).is_some_and(|command| tmux::runs_program(&command, &shell))).count()
                        }
                        None => 0,
                    };
                    (git::unpushed_count(&scan), running, git::ignored_entries(&scan).unwrap_or_default())
                })
                .await
                .unwrap_or_default();
                let removal = dialogs::Removal {
                    path: tree.path.clone(),
                    branch: tree.branch.clone(),
                    unpushed,
                    running: plain_running + tmux_running,
                    ignored: ignored.clone(),
                };
                let weak = Rc::downgrade(&app);
                dialogs::remove_worktree(&parent, removal, move |delete_branch| {
                    if let Some(app) = weak.upgrade() {
                        let (tree, ignored) = (tree.clone(), ignored.clone());
                        glib::spawn_future_local(async move { app.remove_worktree_confirmed(tree, delete_branch, ignored).await });
                    }
                });
            }
        ));
    }

    async fn remove_worktree_confirmed(self: &Rc<Self>, tree: Worktree, delete_branch: bool, ignored: Vec<String>) {
        let Some(job) = self.workspace.borrow_mut().prepare_remove_with(&tree, delete_branch, ignored) else {
            self.changed();
            return;
        };
        let (job, outcome) = gio::spawn_blocking(move || {
            let outcome = job.run();
            (job, outcome)
        })
        .await
        .expect("worker thread");
        let removed = matches!(outcome, stirro_core::workspace::RemoveOutcome::Removed | stirro_core::workspace::RemoveOutcome::RemovedWithBranch(_));
        let ended = self.workspace.borrow_mut().finish_remove(&job, outcome);
        if removed {
            self.drop_panes(&ended);
        } else {
            self.end_panes(&ended);
        }
        self.list_and_apply().await;
        self.changed();
        self.focus_terminal_soon();
    }

    pub fn remove_repository(self: &Rc<Self>) {
        let root = self.workspace.borrow().root_to_remove();
        match root {
            Some(root) => self.remove_root(root),
            None => self.report("Select the repository you want to remove first.".into()),
        }
    }

    pub fn remove_root(self: &Rc<Self>, root: String) {
        let parent = self.gtk_window();
        glib::spawn_future_local(glib::clone!(
            #[weak(rename_to = app)]
            self,
            async move {
                let detail = "Its worktrees leave the sidebar, their terminal sessions end (stopping any running programs), and scripts saved only for it are removed. Files, branches and Git worktrees on disk are not touched.";
                if dialogs::confirm(&parent, &format!("Remove {root} from Stirro?"), detail, "Remove from Stirro").await {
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

    pub fn rename_branch(self: &Rc<Self>, path: String) {
        let Some(tree) = self.workspace.borrow().tree_for_path(&path) else { return };
        let weak = Rc::downgrade(self);
        let spec = dialogs::Entry {
            title: "Rename branch",
            subtitle: Some(format!("Worktree: {}", stirro_core::window_state::display_name(&path))),
            placeholder: "branch-name",
            initial: &tree.branch,
            button: "Rename",
            accessible: "Branch name",
            ..Default::default()
        };
        dialogs::text_entry(&self.gtk_window(), spec, Rc::new(git::branch_name_problem), move |branch| {
            let Some(app) = weak.upgrade() else { return };
            let job = app.workspace.borrow_mut().prepare_rename(&path, &branch);
            let Some(job) = job else { return app.changed() };
            let path = path.clone();
            glib::spawn_future_local(async move {
                let result = gio::spawn_blocking(move || job.run()).await.unwrap_or_else(|_| Err("The worker thread failed.".into()));
                app.workspace.borrow_mut().finish_rename(result);
                app.list_and_apply().await;
                app.workspace.borrow_mut().select_path(&path);
                app.changed();
                app.focus_terminal_soon();
            });
        });
    }

    pub fn toggle_pin(self: &Rc<Self>, path: &str) {
        self.workspace.borrow_mut().toggle_pin(path);
        self.changed();
    }

    pub fn toggle_archive(self: &Rc<Self>, path: &str) {
        self.workspace.borrow_mut().toggle_archive(path);
        self.changed();
    }

    pub fn toggle_mute(self: &Rc<Self>, path: &str) {
        self.workspace.borrow_mut().toggle_mute(path);
        self.application.withdraw_notification(&notification_id(path));
        self.changed();
    }

    // MARK: Sidebar order

    /// Changes the sidebar's order, then shows it.
    pub fn reorder(self: &Rc<Self>, change: impl FnOnce(&mut Workspace) -> bool) {
        let moved = change(&mut self.workspace.borrow_mut());
        if moved {
            self.changed();
        }
    }

    /// Moves the selected worktree one place up (-1) or down (1).
    pub fn move_selected(self: &Rc<Self>, offset: isize) {
        if let Some(path) = self.selected_path() {
            self.reorder(|workspace| workspace.move_tree_by(&path, offset));
        }
    }

    /// Puts the worktrees of `path`'s repository back in the automatic order.
    pub fn reset_order(self: &Rc<Self>, path: &str) {
        self.reorder(|workspace| {
            let root = workspace.tree_for_path(path).and_then(|tree| workspace.root_for(&tree));
            root.is_some_and(|root| {
                workspace.reset_tree_order(&root);
                true
            })
        });
    }

    // MARK: Clone and progress

    pub fn clone_repository(self: &Rc<Self>) {
        if self.workspace.borrow().progress.is_some() {
            return self.report("A clone or fetch is already running. Wait for it or cancel it first.".into());
        }
        let weak = Rc::downgrade(self);
        let spec = dialogs::Entry {
            title: "Clone repository",
            intro: "Stirro clones into a new folder inside the folder you choose next, then adds it.",
            placeholder: "https://… or git@…",
            initial: "",
            button: "Choose Destination…",
            accessible: "Git repository URL",
            ..Default::default()
        };
        dialogs::text_entry(&self.gtk_window(), spec, Rc::new(git::clone_url_problem), move |url| {
            let Some(app) = weak.upgrade() else { return };
            let parent = app.gtk_window();
            glib::spawn_future_local(async move {
                if let Some(folder) = dialogs::choose_folder(&parent, "Choose where to clone").await {
                    app.clone_into(url, folder).await;
                }
            });
        });
    }

    async fn clone_into(self: &Rc<Self>, url: String, folder: String) {
        if self.workspace.borrow().progress.is_some() {
            return self.report("A clone or fetch is already running. Wait for it or cancel it first.".into());
        }
        let cancel = Cancel::new();
        *self.cancel.borrow_mut() = Some(cancel.clone());
        self.workspace.borrow_mut().progress = Some(format!("Cloning {url}…"));
        self.changed();
        let destination = git::clone_destination(&folder);
        let target = destination.clone();
        let worker = cancel.clone();
        let result = gio::spawn_blocking(move || process::run("git", &git::clone_args(&url, &target), &folder, &worker))
            .await
            .unwrap_or_else(|_| Err("The worker thread failed.".into()));
        self.workspace.borrow_mut().progress = None;
        *self.cancel.borrow_mut() = None;
        match result {
            Ok(_) => self.add_path(destination),
            Err(_) if cancel.is_cancelled() => {
                // The destination name is unique to this clone, so removing a partial checkout is safe.
                if Path::new(&destination).exists() {
                    let _ = std::fs::remove_dir_all(&destination);
                }
                self.workspace.borrow_mut().show_notice("Clone cancelled.");
                self.changed();
            }
            Err(message) => self.report(message),
        }
    }

    pub fn cancel_progress(&self) {
        if let Some(cancel) = self.cancel.borrow().as_ref() {
            cancel.cancel();
        }
    }

    // MARK: Scripts

    pub fn run_script(self: &Rc<Self>, id: Id) {
        self.workspace.borrow_mut().run_script(id);
        self.changed();
        self.focus_terminal_soon();
    }

    pub fn run_primary_script(self: &Rc<Self>) {
        let primary = self.workspace.borrow().primary_script();
        match primary {
            Some(script) => self.run_script(script.id),
            None => self.report("There is no Run script for this worktree. Add one in Settings → Scripts (choose the Run type).".into()),
        }
    }

    pub fn stop_primary_script(self: &Rc<Self>) {
        let target = self.workspace.borrow().primary_script_tab();
        if let Some((path, tab)) = target {
            self.stop_script(path, tab);
        }
    }

    pub fn stop_active_script(self: &Rc<Self>) {
        if let Some((path, tab)) = self.active_tab() {
            self.stop_script(path, tab);
        }
    }

    fn stop_script(self: &Rc<Self>, path: String, tab: Id) {
        let job = self.workspace.borrow_mut().prepare_stop_script(&path, tab);
        let Some(job) = job else { return };
        let panes = job.panes.clone();
        glib::spawn_future_local(glib::clone!(
            #[weak(rename_to = app)]
            self,
            async move {
                match gio::spawn_blocking(move || job.run()).await.unwrap_or_else(|_| Err("The worker thread failed.".into())) {
                    Ok(()) => app.end_panes(&panes),
                    Err(message) => app.workspace.borrow_mut().error = Some(format!("Could not stop this script: {message}")),
                }
                app.changed();
            }
        ));
    }

    pub fn restart_active_script(self: &Rc<Self>) {
        let Some((path, tab)) = self.active_tab() else { return };
        let job = self.workspace.borrow_mut().prepare_restart_script(&path, tab);
        let Some(job) = job else { return self.changed() };
        glib::spawn_future_local(glib::clone!(
            #[weak(rename_to = app)]
            self,
            async move {
                let end = job.end.clone();
                let result = gio::spawn_blocking(move || end.run()).await.unwrap_or_else(|_| Err("The worker thread failed.".into()));
                let old = app.workspace.borrow_mut().finish_restart_script(&job, result);
                app.drop_panes(&old);
                app.changed();
                app.focus_terminal_soon();
            }
        ));
    }

    pub fn import_scripts(self: &Rc<Self>) {
        let Some(root) = self.workspace.borrow().selected_root() else {
            return self.report("Select a repository or folder first.".into());
        };
        match scripts::load_configuration(&root) {
            Ok(imported) => {
                let weak = Rc::downgrade(self);
                let target = root.clone();
                dialogs::import_review(&self.gtk_window(), &root, imported, move |scripts| {
                    if let Some(app) = weak.upgrade() {
                        app.workspace.borrow_mut().import_scripts(&target, scripts);
                        app.changed();
                    }
                });
            }
            Err(message) => self.report(format!("Could not import scripts: {message}")),
        }
    }

    // MARK: Terminal input and look

    pub fn zoom(self: &Rc<Self>, delta: i32) {
        self.update_settings(|settings| settings.zoom(delta));
    }

    pub fn copy(&self) {
        if let Some(terminal) = self.active_terminal() {
            terminal.copy_clipboard_format(vte::Format::Text);
        }
    }

    pub fn paste(&self) {
        let pane = self.active_pane_id().and_then(|id| self.panes.borrow().get(&id).cloned());
        if let Some(pane) = pane {
            pane.paste();
        }
    }

    pub fn interrupt(&self) {
        if let Some(terminal) = self.active_terminal() {
            terminal.feed_child(b"\x03");
        }
    }

    pub fn copy_text(self: &Rc<Self>, text: &str, notice: &str) {
        if let Some(window) = self.main_window() {
            window.window.clipboard().set_text(text);
            self.workspace.borrow_mut().show_notice(notice);
            self.changed();
        }
    }

    pub fn copy_path(self: &Rc<Self>, path: Option<String>) {
        if let Some(path) = path.or_else(|| self.selected_path()) {
            self.copy_text(&path, "Copied worktree path");
        }
    }

    pub fn copy_branch(self: &Rc<Self>) {
        let branch = self.workspace.borrow().selected.as_ref().map(|tree| tree.branch.clone());
        if let Some(branch) = branch {
            self.copy_text(&branch, &format!("Copied branch name “{branch}”"));
        }
    }

    // MARK: Find in terminal

    pub fn find(&self) {
        if let Some(window) = self.main_window() {
            window.find_bar.set_search_mode(true);
            window.find_entry.grab_focus();
        }
    }

    pub fn find_text(&self, text: &str, backwards: bool) {
        let found = self.active_pane().map(|pane| pane.search(text, backwards)).unwrap_or(false);
        self.last_find.set((!text.is_empty()).then_some(found));
        if let Some(window) = self.main_window() {
            window.set_find_status(if text.is_empty() || found { "" } else { "Not found" });
        }
    }

    pub fn find_again(&self, backwards: bool) {
        let text = self.main_window().map(|window| window.find_entry.text().to_string()).unwrap_or_default();
        self.find_text(&text, backwards);
    }

    pub fn find_closed(&self) {
        if let Some(pane) = self.active_pane() {
            pane.search("", false);
        }
        self.focus_terminal();
    }

    // MARK: Changes and files

    pub fn set_changes_visible(self: &Rc<Self>, visible: bool) {
        if self.changes_visible.replace(visible) == visible {
            return;
        }
        if let Some(window) = self.main_window() {
            window.show_changes(visible);
        }
        if visible {
            self.refresh_changes();
        } else {
            self.focus_terminal_soon();
        }
        self.changed();
    }

    pub fn set_files_visible(self: &Rc<Self>, visible: bool) {
        self.files_visible.set(visible);
        if let Some(window) = self.main_window() {
            window.files_panel.set_visible(visible);
            if let (true, Some(path)) = (visible, self.selected_path()) {
                window.files.set_root(&path);
            }
        }
        self.changed();
    }

    /// Switches the Changes view between uncommitted work and everything since the base.
    pub fn set_since_base(self: &Rc<Self>, since_base: bool) {
        if self.since_base.replace(since_base) != since_base {
            self.refresh_changes();
        }
    }

    /// Reloads the Changes text of the selected worktree (the full diff only while the view is shown).
    pub fn refresh_changes(self: &Rc<Self>) {
        let target = {
            let workspace = self.workspace.borrow();
            workspace.selected.as_ref().filter(|tree| workspace.root_for(tree).is_some_and(|root| !Workspace::is_folder(&root))).map(|tree| tree.path.clone())
        };
        let Some(path) = target else { return };
        let include_diff = self.changes_visible.get();
        let since_base = self.since_base.get();
        let base = if since_base { self.workspace.borrow().base_for(&path) } else { None };
        glib::spawn_future_local(glib::clone!(
            #[weak(rename_to = app)]
            self,
            async move {
                let scan = path.clone();
                let result = gio::spawn_blocking(move || git::changes(&scan, include_diff, base.as_ref()))
                    .await
                    .unwrap_or_else(|_| Err("The worker thread failed.".into()));
                // The scope changed meanwhile: a newer refresh is on its way.
                if app.since_base.get() != since_base {
                    return;
                }
                app.workspace.borrow_mut().apply_changes(&path, result);
                app.changed();
            }
        ));
    }

    /// Refreshes every worktree's Git summary now.
    fn refresh_diff_stats(self: &Rc<Self>) {
        self.diff_polls.borrow_mut().reset();
        self.poll_diff_stats();
    }

    /// Refreshes the Git summaries that are due: the selected worktree and those with terminal output
    /// at the tier's interval, quiet ones later each time.
    fn poll_diff_stats(self: &Rc<Self>) {
        if self.slow_running.replace(true) {
            return;
        }
        // The tick count is the clock, in seconds.
        let (now, interval) = (self.ticks.get(), self.tier().slow_ticks());
        let mut active = self.active_paths.take();
        active.extend(self.selected_path());
        let paths = {
            let workspace = self.workspace.borrow();
            self.diff_polls.borrow_mut().due(&workspace.visible_paths(), &active, now, interval)
        };
        // Output seen before a worktree is due still counts when it is.
        self.active_paths.borrow_mut().extend(active.iter().filter(|path| !paths.contains(path)).cloned());
        if paths.is_empty() {
            self.slow_running.set(false);
            return;
        }
        let jobs: Vec<(String, Option<git::Base>)> = {
            let workspace = self.workspace.borrow();
            paths.iter().map(|path| (path.clone(), workspace.base_for(path))).collect()
        };
        let line_counts = self.tier().line_counts();
        glib::spawn_future_local(glib::clone!(
            #[weak(rename_to = app)]
            self,
            async move {
                let stats = gio::spawn_blocking(move || {
                    jobs.iter()
                        .filter_map(|(path, base)| git::diff_summary(path, line_counts, base.as_ref()).map(|summary| (path.clone(), summary)))
                        .collect::<BTreeMap<_, _>>()
                })
                .await
                .unwrap_or_default();
                let changed = app.workspace.borrow_mut().apply_diff_stats(&paths, &stats);
                for path in &paths {
                    app.diff_polls.borrow_mut().record(path, changed.contains(path) || active.contains(path), now, interval);
                }
                app.slow_running.set(false);
                app.changed();
            }
        ));
    }

    /// Opens a file from the browser; one that can run code asks first.
    pub fn open_file(self: &Rc<Self>, path: String) {
        let parent = self.gtk_window();
        glib::spawn_future_local(async move {
            if files::may_run_code(Path::new(&path)) {
                let name = Path::new(&path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                let detail = "This file can run code on your computer. Files checked out with Git are not checked by anything before they open. Only open it if you trust this repository.";
                match dialogs::choose(&parent, &format!("Open “{name}”?"), detail, &["Cancel", "Open", "Show in File Manager"]).await {
                    Some(1) => {}
                    Some(2) => return reveal_file(&parent, &path).await,
                    _ => return,
                }
            }
            let file = gio::File::for_path(&path);
            let _ = gtk::FileLauncher::new(Some(&file)).launch_future(Some(&parent)).await;
        });
    }

    /// Opens a folder in the file manager (a file: its folder, with the file selected).
    pub fn reveal_path(self: &Rc<Self>, path: String) {
        let parent = self.gtk_window();
        glib::spawn_future_local(async move {
            if Path::new(&path).is_dir() {
                let folder = gio::File::for_path(&path);
                let _ = gtk::FileLauncher::new(Some(&folder)).launch_future(Some(&parent)).await;
            } else {
                reveal_file(&parent, &path).await;
            }
        });
    }

    pub fn reveal_file(self: &Rc<Self>, path: String) {
        let parent = self.gtk_window();
        glib::spawn_future_local(async move { reveal_file(&parent, &path).await });
    }

    // MARK: Open in

    fn search_path() -> String {
        std::env::var("PATH").unwrap_or_else(|_| "/usr/local/bin:/usr/bin:/bin".into())
    }

    pub fn open_title(&self) -> String {
        let target = open_target::primary(&self.settings.borrow().open_application, &App::search_path());
        format!("Open in {}", target.title())
    }

    /// Opens the selected worktree with `target` (None: the preferred one). Choosing a target remembers it.
    pub fn open_in(self: &Rc<Self>, target: Option<&str>) {
        let Some(path) = self.require_selected() else { return };
        if let Some(id) = target {
            self.update_settings(|settings| settings.open_application = id.to_string());
        }
        let target = match target.and_then(Target::from_id) {
            Some(target) => target,
            None => open_target::primary(&self.settings.borrow().open_application, &App::search_path()),
        };
        if let Err(message) = open_target::check_directory(&path) {
            return self.report(message);
        }
        if target == Target::Files {
            return self.reveal_path(path);
        }
        let Some(program) = open_target::resolve(target, &App::search_path()) else {
            return self.report(format!("{} is not installed or is not on PATH.", target.title()));
        };
        let (program, args, directory) = open_target::command(target, &program, &path);
        let spawned = std::process::Command::new(&program)
            .args(&args)
            .current_dir(&directory)
            .env_remove("TMUX")
            .env_remove("TMUX_PANE")
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .process_group(0)
            .spawn();
        match spawned {
            Ok(mut child) => {
                // Reap the launcher when it exits so it does not linger as a zombie.
                std::thread::spawn(move || {
                    let _ = child.wait();
                });
            }
            Err(error) => self.report(format!("Could not open {}: {error}", target.title())),
        }
    }

    pub fn open_pull_request(self: &Rc<Self>, path: &str) {
        let link = self.workspace.borrow().pull_requests.get(path).and_then(|summary| summary.link().map(str::to_string));
        if let Some(link) = link {
            let parent = self.gtk_window();
            glib::spawn_future_local(async move {
                let _ = gtk::UriLauncher::new(&link).launch_future(Some(&parent)).await;
            });
        }
    }

    // MARK: Settings

    /// Changes settings, saves them and applies them to the terminals, the theme and the workspace.
    pub fn update_settings(self: &Rc<Self>, change: impl FnOnce(&mut Settings)) {
        let before = self.settings.borrow().clone();
        {
            let mut settings = self.settings.borrow_mut();
            change(&mut settings);
            *settings = settings.clone().sanitized();
        }
        let after = self.settings.borrow().clone();
        if before == after {
            return;
        }
        if before.appearance != after.appearance {
            self.apply_theme();
        }
        if before.performance_profile != after.performance_profile {
            self.apply_tier();
            self.refresh_diff_stats();
        }
        let look = self.look();
        for pane in self.panes.borrow().values() {
            pane.apply_look(&look);
        }
        {
            let mut workspace = self.workspace.borrow_mut();
            workspace.base_ref = after.base_ref.clone();
            workspace.fetch_before_create = after.fetch_before_create;
            workspace.triage_sort = after.triage_sort;
            workspace.show_archived = after.show_archived;
            if !after.pull_requests_enabled() {
                workspace.forget_pull_requests();
            }
        }
        if before.base_ref != after.base_ref {
            self.refresh_diff_stats();
            self.refresh_changes();
        }
        if before.persistent_terminals != after.persistent_terminals {
            self.update_persistence_notice();
        }
        if before.notifications_enabled() && !after.notifications_enabled() {
            let waiting = self.workspace.borrow().waiting_paths();
            for path in waiting {
                self.application.withdraw_notification(&notification_id(&path));
            }
        }
        if let Err(message) = settings::save(&self.settings_path, &after) {
            self.workspace.borrow_mut().error = Some(message);
        }
        self.changed();
    }

    /// Resets the saved workspace (files and worktrees are kept; tmux sessions keep running).
    pub fn reset_metadata(self: &Rc<Self>, delete_recovery_copy: bool) {
        let panes = self.workspace.borrow_mut().reset_metadata(delete_recovery_copy);
        self.drop_panes(&panes);
        self.update_persistence_notice();
        self.workspace.borrow_mut().show_notice("Workspace metadata was reset. Your files, branches and worktrees are unchanged.");
        self.changed();
    }

    // MARK: Palette

    pub fn palette(self: &Rc<Self>) {
        let Some(window) = self.main_window() else { return };
        let mut items = vec![
            palette::Item::new("New terminal tab", Some("Ctrl+Shift+T"), "win.new-tab"),
            palette::Item::new("Create worktree…", Some("Ctrl+Shift+N"), "win.new-worktree"),
            palette::Item::new("Add folder or repository", Some("Ctrl+Shift+O"), "win.add-repository"),
            palette::Item::new("Clone repository…", None, "win.clone-repository"),
            palette::Item::new("Run primary script", Some("Ctrl+Shift+R"), "win.run-primary-script"),
            palette::Item::new("Stop primary script", Some("Ctrl+Shift+X"), "win.stop-primary-script"),
            palette::Item::new("Refresh repositories", None, "win.refresh"),
            palette::Item::new("Next worktree needing attention", Some("Ctrl+Shift+A"), "win.next-attention"),
            palette::Item::new("Copy worktree path", Some("Ctrl+Alt+C"), "win.copy-path"),
            palette::Item::new("Copy branch name", Some("Ctrl+Alt+B"), "win.copy-branch"),
            palette::Item::new("Split terminal left / right", Some("Ctrl+Shift+D"), "win.split-right"),
            palette::Item::new("Split terminal top / bottom", Some("Ctrl+Shift+E"), "win.split-down"),
            palette::Item::new("Close pane or tab", Some("Ctrl+Shift+W"), "win.close-tab"),
            palette::Item::new("Find in terminal", Some("Ctrl+Shift+F"), "win.find"),
            palette::Item::new("Show changes", Some("Ctrl+Shift+G"), "win.toggle-changes"),
            palette::Item::new("Browse files", Some("Ctrl+Shift+B"), "win.toggle-files"),
            palette::Item::new("Open in…", None, "win.open-in"),
            palette::Item::new("Rename branch…", None, "win.rename-branch"),
            palette::Item::new("Pin / unpin worktree", None, "win.pin-worktree"),
            palette::Item::new("Archive / unarchive worktree", None, "win.archive-worktree"),
            palette::Item::new("Remove worktree…", Some("Ctrl+Shift+Delete"), "win.remove-worktree"),
            palette::Item::new("Import repository scripts (stirro.json)…", None, "win.import-scripts"),
            palette::Item::new("Settings", Some("Ctrl+,"), "win.settings"),
            palette::Item::new("Keyboard shortcuts", Some("Ctrl+?"), "win.shortcuts"),
        ];
        {
            let workspace = self.workspace.borrow();
            let home = glib::home_dir().to_string_lossy().into_owned();
            for root in workspace.roots() {
                let name = Path::new(root).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| root.clone());
                for tree in workspace.trees.get(root).into_iter().flatten() {
                    let mut item = palette::Item::with_target(format!("Go to {name} / {}", tree.branch), "win.select-path", tree.path.to_variant());
                    item.subtitle = Some(stirro_core::window_state::abbreviate_home(&tree.path, &home));
                    item.waiting = workspace.stable_status(&tree.path) == stirro_core::status::WorktreeStatus::AwaitingInput;
                    items.push(item);
                }
            }
            for script in workspace.available_scripts() {
                let mut item = palette::Item::with_target(format!("Run script: {}", script.name), "win.run-script", script.id.upper().to_variant());
                if let Some((_, _, icon)) = stirro_core::scripts::ICONS.iter().find(|(symbol, _, _)| *symbol == script.icon) {
                    item.icon = icon.to_string();
                }
                items.push(item);
            }
        }
        palette::open(&window.window, items);
    }

    // MARK: Links and notifications

    /// Handles a `stirro://` link: selects, adds a tab or split, or asks before adding a folder or creating a worktree.
    pub fn handle_link(self: &Rc<Self>, url: String) {
        let link = match deeplink::parse(&url) {
            Ok(link) => link,
            Err(message) => return self.report(message),
        };
        glib::spawn_future_local(glib::clone!(
            #[weak(rename_to = app)]
            self,
            async move {
                app.list_and_apply().await;
                let action = app.workspace.borrow_mut().apply_link(&link);
                let parent = app.gtk_window();
                match action {
                    LinkAction::Done | LinkAction::Changed => {}
                    LinkAction::Relist(root) => app.add_path(root),
                    LinkAction::ConfirmAdd(path) => {
                        let name = Path::new(&path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| path.clone());
                        let detail = format!("A link or the stirro command asked to add {path}. Stirro runs Git in added folders, and a repository can configure programs that Git runs. Only continue if you trust this folder.");
                        if dialogs::confirm(&parent, &format!("Add “{name}” to Stirro?"), &detail, "Add Folder").await {
                            app.add_path(path);
                        }
                    }
                    LinkAction::ConfirmNewWorktree { branch, path } => {
                        let detail = format!("A link or the stirro command asked to create a worktree from {path}. Creating a worktree runs the repository's Git hooks and your Setup scripts. Only continue if you expected this.");
                        if dialogs::confirm(&parent, &format!("Create worktree “{branch}”?"), &detail, "Create Worktree").await {
                            if app.workspace.borrow_mut().select_path(&path) {
                                app.create_worktree(branch);
                            } else {
                                app.workspace.borrow_mut().error = Some("That worktree is no longer in this workspace.".into());
                            }
                        }
                    }
                }
                app.changed();
                app.focus_terminal_soon();
            }
        ));
    }

    /// From a clicked notification: bring the worktree to the front.
    pub fn reveal(self: &Rc<Self>, path: &str) {
        if let Some(window) = self.main_window() {
            window.window.present();
        }
        self.select(path);
    }

    fn notify(&self, arrivals: &[(String, AttentionKind)], answered: &[String]) {
        for path in answered {
            self.application.withdraw_notification(&notification_id(path));
        }
        if !self.settings.borrow().notifications_enabled() {
            return;
        }
        for (path, kind) in arrivals {
            let workspace = self.workspace.borrow();
            let Some(tree) = workspace.tree_for_path(path) else { continue };
            let (title, body) = kind.message(&tree.branch, &workspace.repository_name(path));
            let notification = gio::Notification::new(&title);
            notification.set_body(Some(&body));
            notification.set_default_action_and_target_value("app.reveal", Some(&path.to_variant()));
            self.application.send_notification(Some(&notification_id(path)), &notification);
            if self.verification.is_some() {
                self.sent_notifications.borrow_mut().push(path.clone());
            }
        }
    }

    // MARK: Quit

    pub fn quit_and_end_sessions(self: &Rc<Self>) {
        let parent = self.gtk_window();
        glib::spawn_future_local(glib::clone!(
            #[weak(rename_to = app)]
            self,
            async move {
                let detail = "This stops processes running in those sessions. Regular Quit (Ctrl+Shift+Q) keeps persistent sessions alive.";
                if !dialogs::confirm(&parent, "End all saved Stirro terminal sessions?", detail, "End Sessions and Quit").await {
                    return;
                }
                let job = stirro_core::workspace::EndJob { backend: app.workspace.borrow().backend.clone(), panes: app.workspace.borrow().all_pane_ids() };
                let panes = job.panes.clone();
                match gio::spawn_blocking(move || job.run()).await.unwrap_or_else(|_| Err("The worker thread failed.".into())) {
                    Ok(()) => {
                        app.end_panes(&panes);
                        app.application.quit();
                    }
                    Err(message) => app.report(format!("Some terminal sessions could not be ended: {message}")),
                }
            }
        ));
    }

    // MARK: Refresh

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

    /// Creates terminals for the saved panes to start (`spawnable_panes`), then applies the WindowState.
    pub fn refresh(self: &Rc<Self>) {
        let Some(window) = self.main_window() else { return };
        // Collect first: the loop body borrows the workspace mutably.
        let saved_panes = self.workspace.borrow().spawnable_panes();
        let launch = self.launch();
        let look = self.look();
        for (path, record) in saved_panes {
            if self.panes.borrow().contains_key(&record.id) {
                continue;
            }
            let context = self.pane_context(&path, record.id);
            let weak = Rc::downgrade(self);
            let on_change: Rc<dyn Fn()> = Rc::new(move || {
                if let Some(app) = weak.upgrade() {
                    app.changed();
                }
            });
            let weak = Rc::downgrade(self);
            let on_focus: Rc<dyn Fn(Id)> = Rc::new(move |id| {
                if let Some(app) = weak.upgrade() {
                    app.note_focus(id);
                }
            });
            let pane = Pane::spawn(&record, context, &launch, &look, on_change, on_focus);
            self.panes.borrow_mut().insert(record.id, pane);
            self.workspace.borrow_mut().clear_command(record.id);
        }
        let options = {
            let settings = self.settings.borrow();
            SidebarOptions { compact: settings.compact_sidebar, pull_requests: settings.pull_requests_enabled() }
        };
        let state = WindowState::build(&self.workspace.borrow(), &options);
        let extras = Extras {
            notifications: self.settings.borrow().notifications_enabled(),
            open_title: self.open_title(),
            changes_visible: self.changes_visible.get(),
            tier: Some(self.tier()),
            triggers: self.performance_triggers().into_iter().map(String::from).collect(),
            links: self
                .workspace
                .borrow()
                .pull_requests
                .iter()
                .filter_map(|(path, summary)| summary.link().map(|link| (path.clone(), link.to_string())))
                .collect(),
        };
        {
            let panes = self.panes.borrow();
            window.apply(&state, &extras, &|id| panes.get(&id).map(|pane| pane.page.clone().upcast()));
            let active = self.active_pane_id();
            for (_, tabs, _) in &state.notebooks {
                for tab in tabs {
                    let split = tab.panes.len() > 1;
                    for id in &tab.panes {
                        if let Some(pane) = panes.get(id) {
                            pane.set_split(split);
                            pane.set_focused(split && Some(*id) == active);
                        }
                    }
                }
            }
        }
        if self.changes_visible.get() {
            let (status, diff) = {
                let workspace = self.workspace.borrow();
                (workspace.status_text.clone(), workspace.diff_text.clone())
            };
            window.changes.show(&status, &diff);
        }
        if self.files_visible.get() {
            if let Some(path) = &state.selected {
                window.files.set_root(path);
            }
        }
        self.write_runtime(&state);
        self.schedule_notice_clear();
        self.show_error_if_needed();
    }

    /// The context of a new pane: its tab and the variables scripts can read.
    fn pane_context(&self, path: &str, pane: Id) -> Context {
        let workspace = self.workspace.borrow();
        let tab = workspace.tabs(path).iter().find(|tab| tab.panes.iter().any(|candidate| candidate.id == pane)).cloned();
        let tree = workspace.tree_for_path(path);
        let root = tree.as_ref().and_then(|tree| workspace.root_for(tree));
        let tab_id = tab.as_ref().map(|tab| tab.id).unwrap_or_default();
        let environment =
            scripts::environment(tab_id, root.as_deref().or(Some(path)), tree.as_ref().map(|tree| tree.branch.as_str()), tab.and_then(|tab| tab.script_id));
        Context { path: path.to_string(), tab: tab_id, environment }
    }

    /// Clears a short notice a few seconds after it appeared, unless a newer one replaced it.
    fn schedule_notice_clear(self: &Rc<Self>) {
        let serial = self.workspace.borrow().notice_serial();
        if serial == 0 || self.notice_timer.replace(serial) == serial {
            return;
        }
        glib::timeout_add_local_once(
            Duration::from_secs(4),
            glib::clone!(
                #[weak(rename_to = app)]
                self,
                move || {
                    app.workspace.borrow_mut().clear_notice(serial);
                    app.changed();
                }
            ),
        );
    }

    pub fn dismiss_notice(self: &Rc<Self>) {
        let mut workspace = self.workspace.borrow_mut();
        workspace.notice = None;
        workspace.background_error = None;
        drop(workspace);
        self.changed();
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
                let title = stirro_core::workspace::dialog_title(&message);
                dialogs::error(&parent, title, &stirro_core::workspace::explain(&message)).await;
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
        let detect = self.settings.borrow().detect_awaiting_input;
        let dormant = self.workspace.borrow().dormant_panes().clone();
        move |id| {
            let panes = self.panes.borrow();
            let Some(pane) = panes.get(&id) else {
                // Nothing runs in a pane on hold; any other one is about to start.
                return PaneSample { state: dormant.contains(&id).then_some(TerminalState::Ended), ..PaneSample::default() };
            };
            let state = pane.state();
            let prompt = detect && state.samples_screen() && agent_prompt::awaits_input(&self.screen(pane));
            let live = detect && state.samples_screen();
            PaneSample {
                state: Some(state),
                prompt_on_screen: prompt,
                working: live && self.working.borrow().contains(&id),
                finished: live && self.finished.borrow().contains(&id),
            }
        }
    }

    /// The bottom rows of a pane's screen, from the last sample.
    fn screen(&self, pane: &Pane) -> Vec<String> {
        let rows = match &pane.session {
            Some(_) => self.captured.borrow().get(&pane.id).cloned().unwrap_or_default(),
            None => pane.vte_rows(),
        };
        scan_window(&rows, agent_prompt::ROWS_TO_SCAN)
    }

    /// Follows every terminal's agent after a new sample: working, or finished until its worktree is
    /// looked at. `focused` is the selected worktree while the window is active.
    fn follow_agents(&self, focused: Option<&str>) {
        let detect = self.settings.borrow().detect_awaiting_input;
        let panes = self.panes.borrow();
        let mut activity = self.activity.borrow_mut();
        activity.retain(|id, _| panes.contains_key(id));
        let (mut working, mut finished) = (BTreeSet::new(), BTreeSet::new());
        let now = self.started.elapsed().as_millis() as u64;
        for (id, pane) in panes.iter() {
            if !detect || !pane.state().samples_screen() {
                activity.remove(id);
                continue;
            }
            let rows = self.screen(pane);
            let busy = agent_prompt::is_working(&rows);
            if busy {
                working.insert(*id);
            }
            let viewed = focused == Some(pane.context.path.as_str());
            if activity.entry(*id).or_default().update(now, busy, agent_prompt::awaits_input(&rows), viewed) {
                finished.insert(*id);
            }
        }
        *self.working.borrow_mut() = working;
        *self.finished.borrow_mut() = finished;
    }

    /// Every second: list worktrees (only while the window is active) and sample the terminals. The two
    /// run apart, so many or slow repositories never delay a waiting-for-input alert. Every fifth tick
    /// also refreshes the sidebar's change counts, the Changes text and pull requests.
    pub fn tick(self: &Rc<Self>) {
        self.run_verification_commands();
        let count = self.ticks.get() + 1;
        self.ticks.set(count);
        let active = self.main_window().is_some_and(|w| w.window.is_active()) || self.verification.is_some();
        self.sample_statuses();
        if !active {
            return;
        }
        if count.is_multiple_of(self.tier().slow_ticks()) {
            self.poll_diff_stats();
            self.refresh_changes();
        }
        self.poll_pull_requests();
        if self.listing.replace(true) {
            return;
        }
        glib::spawn_future_local(glib::clone!(
            #[weak(rename_to = app)]
            self,
            async move {
                app.list_and_apply().await;
                app.listing.set(false);
                app.changed();
            }
        ));
    }

    /// Captures tmux screens on a worker thread, commits a status sample and sends waiting-for-input
    /// notifications. A status counts once two samples agree, so after a change the second follows quickly.
    fn sample_statuses(self: &Rc<Self>) {
        if self.sampling.replace(true) {
            return;
        }
        let sessions: Vec<(Id, String)> = self.panes.borrow().values().filter_map(|p| p.session.clone().map(|s| (p.id, s))).collect();
        let tmux_path = match &self.available.backend {
            Backend::Tmux(path) if self.settings.borrow().detect_awaiting_input => Some(path.clone()),
            _ => None,
        };
        glib::spawn_future_local(glib::clone!(
            #[weak(rename_to = app)]
            self,
            async move {
                let work = gio::spawn_blocking(move || match &tmux_path {
                    Some(tmux) => sessions.iter().filter_map(|(id, name)| tmux::capture_rows(name, tmux).map(|rows| (*id, rows))).collect(),
                    None => BTreeMap::new(),
                });
                let captured = work.await;
                app.sampling.set(false);
                let Ok(captured) = captured else { return };
                {
                    // Terminal output is the sign that a worktree's files may have changed.
                    let (panes, before) = (app.panes.borrow(), app.captured.borrow());
                    let active = panes.values().filter(|pane| pane.session.is_none() || captured.get(&pane.id) != before.get(&pane.id));
                    app.active_paths.borrow_mut().extend(active.map(|pane| pane.context.path.clone()));
                }
                *app.captured.borrow_mut() = captured;
                let focused = if app.main_window().is_some_and(|w| w.window.is_active()) { app.selected_path() } else { None };
                app.follow_agents(focused.as_deref());
                let sample = app.sample();
                app.workspace.borrow_mut().record_status_snapshot(&sample);
                drop(sample);
                let (arrivals, answered) = app.workspace.borrow_mut().attention_update(focused.as_deref());
                app.notify(&arrivals, &answered);
                app.changed();
                if app.workspace.borrow().status_unsettled() && !app.confirming.replace(true) {
                    let weak = Rc::downgrade(&app);
                    glib::timeout_add_local_once(CONFIRM_DELAY, move || {
                        if let Some(app) = weak.upgrade() {
                            app.confirming.set(false);
                            app.sample_statuses();
                        }
                    });
                }
            }
        ));
    }

    fn poll_pull_requests(self: &Rc<Self>) {
        if !self.settings.borrow().pull_requests_enabled() || self.polling_pull_requests.replace(true) {
            return;
        }
        let lookups = self.workspace.borrow_mut().pull_requests_due(Instant::now());
        if lookups.is_empty() {
            self.polling_pull_requests.set(false);
            return;
        }
        glib::spawn_future_local(glib::clone!(
            #[weak(rename_to = app)]
            self,
            async move {
                // Sequential: a bounded number of `gh` processes, never a fan-out.
                let results = gio::spawn_blocking(move || lookups.into_iter().map(|lookup| (lookup.path.clone(), lookup.run())).collect::<Vec<_>>())
                    .await
                    .unwrap_or_default();
                if app.settings.borrow().pull_requests_enabled() {
                    for (path, result) in results {
                        app.workspace.borrow_mut().apply_pull_request(&path, result);
                    }
                }
                app.polling_pull_requests.set(false);
                app.changed();
            }
        ));
    }

    // MARK: Verification

    /// Verification only: actions from `<STIRRO_VERIFY_PATH>/stirro-control`: `select <path>`,
    /// `action win.<name>`, `action-v win.<name> <GVariant text>`, `link <url>` and
    /// `changes-file <path>` (a click on that file in the Changes list).
    fn run_verification_commands(self: &Rc<Self>) {
        let Some(directory) = self.verification.clone() else { return };
        let control = directory.join("stirro-control");
        let Ok(text) = std::fs::read_to_string(&control) else { return };
        let _ = std::fs::remove_file(&control);
        let Some(window) = self.main_window() else { return };
        for line in text.lines() {
            if let Some(path) = line.strip_prefix("select ") {
                self.select(path);
            } else if let Some(path) = line.strip_prefix("changes-file ") {
                if !window.changes.activate_file(path) {
                    eprintln!("stirro: no changed file {path:?} in the Changes list");
                }
            } else if let Some(url) = line.strip_prefix("link ") {
                self.handle_link(url.to_string());
            } else if let Some(rest) = line.strip_prefix("action-v ") {
                if let Some((action, value)) = rest.split_once(' ') {
                    match glib::Variant::parse(None, value) {
                        Ok(variant) => {
                            let _ = WidgetExt::activate_action(&window.window, action, Some(&variant));
                        }
                        Err(error) => eprintln!("stirro: bad verification value {value:?}: {error}"),
                    }
                }
            } else if let Some(action) = line.strip_prefix("action ") {
                let _ = WidgetExt::activate_action(&window.window, action, None);
            }
        }
    }

    /// Verification only: a JSON snapshot of what the window shows, read by Checks/linux_app_check.py.
    fn write_runtime(&self, state: &WindowState) {
        let Some(directory) = &self.verification else { return };
        let panes: Vec<serde_json::Value> = self
            .panes
            .borrow()
            .values()
            .map(|pane| serde_json::json!({ "id": pane.id.upper(), "state": pane.state().as_mac_state(), "session": pane.session, "tab": pane.context.tab.upper() }))
            .collect();
        let sidebar: Vec<serde_json::Value> = state
            .sidebar
            .iter()
            .map(|row| serde_json::json!({ "accessible": row.accessible_label(), "key": row.key(), "detail": row.detail(), "selected": matches!(row, stirro_core::window_state::SidebarRow::Worktree { selected: true, .. }) }))
            .collect();
        let workspace = self.workspace.borrow();
        let tabs: Vec<serde_json::Value> = state
            .notebooks
            .iter()
            .map(|(path, tabs, active)| {
                serde_json::json!({
                    "path": path,
                    "tabs": tabs.len(),
                    "active": active,
                    "names": tabs.iter().map(|tab| tab.name.clone()).collect::<Vec<_>>(),
                    "panes": tabs.iter().map(|tab| tab.panes.len()).collect::<Vec<_>>(),
                    "scripts": tabs.iter().map(|tab| tab.script.is_some()).collect::<Vec<_>>(),
                })
            })
            .collect();
        let terminal_width = self.active_terminal().map(|terminal| terminal.width());
        let changes_top = self
            .main_window()
            .and_then(|window| window.changes.top_row())
            .map(|(file, header, offset)| serde_json::json!({ "file": file, "header": header, "offset": offset }));
        let files = self.main_window().filter(|_| self.files_visible.get()).map(|window| {
            let (location, message, entries) = window.files.snapshot();
            serde_json::json!({ "location": location, "message": message, "entries": entries })
        });
        let document = serde_json::json!({
            "title": state.title,
            "selected": state.selected,
            "header": state.header,
            "sidebar": sidebar,
            "panes": panes,
            "notice": state.notice,
            "persistentNotice": state.persistent_notice,
            "progress": state.progress,
            "error": workspace.error,
            "activeTerminalWidth": terminal_width,
            "activePane": self.active_pane_id().map(|id| id.upper()),
            "tabsPerWorktree": tabs,
            "changesVisible": self.changes_visible.get(),
            "filesVisible": self.files_visible.get(),
            "files": files,
            "statusText": workspace.status_text,
            "diffLength": workspace.diff_text.len(),
            "sinceBase": self.since_base.get(),
            "changesTop": changes_top,
            "scripts": workspace.saved.scripts.iter().map(|script| script.name.clone()).collect::<Vec<_>>(),
            "pinned": workspace.saved.pinned.iter().cloned().collect::<Vec<_>>(),
            "archived": workspace.saved.archived.iter().cloned().collect::<Vec<_>>(),
            "notifications": self.sent_notifications.borrow().clone(),
            "toolbarScriptTab": state.toolbar.script_tab,
            "lastFind": self.last_find.get(),
        });
        // Renamed into place, so the check reading it never sees half a file.
        let partial = directory.join("stirro-runtime.json.partial");
        if std::fs::write(&partial, document.to_string()).is_ok() {
            let _ = std::fs::rename(&partial, directory.join("stirro-runtime.json"));
        }
    }
}

fn notification_id(path: &str) -> String {
    format!("awaiting-input:{path}")
}

async fn reveal_file(parent: &gtk::Window, path: &str) {
    let file = gio::File::for_path(path);
    let _ = gtk::FileLauncher::new(Some(&file)).open_containing_folder_future(Some(parent)).await;
}
