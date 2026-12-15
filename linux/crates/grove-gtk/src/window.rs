//! Widgets, and `apply`, which makes them match a `WindowState`. All decisions
//! (what rows, which pages, which layout, which title) are made in grove-core's
//! `window_state`. Widgets talk back only through `win.*` actions (main.rs).
use crate::changes::ChangesView;
use crate::files::FileBrowser;
use grove_core::state::{Id, SplitNode};
use grove_core::window_state::{plan_pages, reorder, same_rows, PageOp, SidebarRow, TabView, WindowState};
use gtk::gio;
use gtk::glib;
use gtk::prelude::*;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

/// The page of one tab: a box holding the tab's split layout.
pub struct TabPage {
    pub container: gtk::Box,
    layout: Option<SplitNode>,
    label: gtk::Label,
}

pub struct Notebook {
    pub widget: gtk::Notebook,
    pub pages: Vec<Id>,
    tabs: BTreeMap<Id, TabPage>,
}

struct RowWidgets {
    item: gtk::ListBoxRow,
    /// Status mark (worktrees) or disclosure arrow (repositories).
    mark: gtk::Label,
    chevron: gtk::Image,
    title: gtk::Label,
    detail: gtk::Label,
    chip: gtk::Label,
    badge: gtk::Label,
    count: gtk::Label,
    pin: gtk::Image,
}

/// Values the window needs beyond the `WindowState`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Extras {
    /// Offer "Mute notifications" in the worktree menu.
    pub notifications: bool,
    /// "Open in X" for the toolbar button.
    pub open_title: String,
    /// Pull request links by worktree path, for "Open Pull Request".
    pub links: BTreeMap<String, String>,
}

pub struct Window {
    pub window: gtk::ApplicationWindow,
    sidebar: gtk::ListBox,
    rows: RefCell<Vec<(SidebarRow, RowWidgets)>>,
    stack: gtk::Stack,
    content: gtk::Stack,
    pub files_panel: gtk::Box,
    branch: gtk::Label,
    path: gtk::Label,
    toolbar: gtk::Box,
    open_button: gtk::Button,
    changes_toggle: gtk::ToggleButton,
    stop_button: gtk::Button,
    restart_button: gtk::Button,
    scripts_menu: gio::Menu,
    scripts_shown: RefCell<Vec<(Id, String, String)>>,
    pub find_bar: gtk::SearchBar,
    pub find_entry: gtk::SearchEntry,
    find_status: gtk::Label,
    notice_bar: gtk::Box,
    notice: gtk::Label,
    persistent_notice: gtk::Label,
    progress_bar: gtk::Box,
    progress: gtk::Label,
    pub notebooks: RefCell<BTreeMap<String, Notebook>>,
    pub changes: Rc<ChangesView>,
    pub files: Rc<FileBrowser>,
    extras: RefCell<Extras>,
    /// True while `apply` changes widgets, so their signals are not taken as user actions.
    syncing: Cell<bool>,
}

fn item(label: &str, action: &str) -> gio::MenuItem {
    gio::MenuItem::new(Some(label), Some(action))
}

fn target_item(label: &str, action: &str, target: &glib::Variant) -> gio::MenuItem {
    let item = gio::MenuItem::new(Some(label), None);
    item.set_action_and_target_value(Some(action), Some(target));
    item
}

fn section(items: &[(&str, &str)]) -> gio::Menu {
    let menu = gio::Menu::new();
    for (label, action) in items {
        menu.append_item(&item(label, action));
    }
    menu
}

fn main_menu() -> gio::Menu {
    let menu = gio::Menu::new();
    menu.append_section(
        None,
        &section(&[
            ("Add Repository or Folder…", "win.add-repository"),
            ("Clone Repository…", "win.clone-repository"),
            ("New Worktree…", "win.new-worktree"),
            ("Remove Worktree…", "win.remove-worktree"),
            ("Remove Repository from Grove…", "win.remove-repository"),
        ]),
    );
    menu.append_section(
        None,
        &section(&[
            ("Rename Branch…", "win.rename-branch"),
            ("Pin / Unpin Worktree", "win.pin-worktree"),
            ("Archive / Unarchive Worktree", "win.archive-worktree"),
            ("Show Archived Worktrees", "win.show-archived"),
            ("Copy Worktree Path", "win.copy-path"),
            ("Copy Branch Name", "win.copy-branch"),
            ("Refresh Repositories", "win.refresh"),
        ]),
    );
    menu.append_section(
        None,
        &section(&[
            ("New Tab", "win.new-tab"),
            ("Close Pane or Tab", "win.close-tab"),
            ("Split Left / Right", "win.split-right"),
            ("Split Top / Bottom", "win.split-down"),
            ("Find in Terminal…", "win.find"),
            ("Send Interrupt (Ctrl+C)", "win.interrupt"),
            ("Next Worktree Needing Attention", "win.next-attention"),
        ]),
    );
    menu.append_section(
        None,
        &section(&[
            ("Run Primary Script", "win.run-primary-script"),
            ("Stop Primary Script", "win.stop-primary-script"),
            ("Import grove.json Scripts…", "win.import-scripts"),
        ]),
    );
    menu.append_section(None, &section(&[("Zoom In", "win.zoom-in"), ("Zoom Out", "win.zoom-out"), ("Normal Size", "win.zoom-reset")]));
    menu.append_section(None, &section(&[("Command Palette…", "win.palette"), ("Settings…", "win.settings"), ("Keyboard Shortcuts", "win.shortcuts")]));
    menu.append_section(None, &section(&[("Quit (terminals keep running)", "app.quit"), ("Quit and End Grove Sessions…", "win.quit-end-sessions")]));
    menu
}

fn icon_button(icon: &str, action: &str, tooltip: &str, label: &str) -> gtk::Button {
    let button = gtk::Button::from_icon_name(icon);
    button.set_action_name(Some(action));
    button.set_tooltip_text(Some(tooltip));
    button.update_property(&[gtk::accessible::Property::Label(label)]);
    button
}

impl Window {
    pub fn new(application: &gtk::Application) -> Rc<Window> {
        let window = gtk::ApplicationWindow::builder().application(application).title("Grove").default_width(1180).default_height(740).build();
        let header = gtk::HeaderBar::new();
        header.pack_start(&icon_button("list-add-symbolic", "win.add-repository", "Add a repository or folder (Ctrl+Shift+O)", "Add repository or folder"));
        let new_worktree = gtk::Button::with_label("New worktree");
        new_worktree.set_action_name(Some("win.new-worktree"));
        new_worktree.set_tooltip_text(Some("Create a branch with its own checkout (Ctrl+Shift+N)"));
        header.pack_start(&new_worktree);
        let menu_button = gtk::MenuButton::builder().icon_name("open-menu-symbolic").menu_model(&main_menu()).tooltip_text("Menu").build();
        menu_button.update_property(&[gtk::accessible::Property::Label("Main menu")]);
        header.pack_end(&menu_button);
        header.pack_end(&icon_button("tab-new-symbolic", "win.new-tab", "New terminal tab (Ctrl+Shift+T)", "New terminal tab"));
        header.pack_end(&icon_button("system-search-symbolic", "win.palette", "Command palette (Ctrl+Shift+P)", "Command palette"));
        window.set_titlebar(Some(&header));

        // Sidebar: search, repositories and worktrees, then New worktree and Add repository.
        let search = gtk::SearchEntry::builder().placeholder_text("Find a worktree…").margin_start(8).margin_end(8).margin_top(8).build();
        search.update_property(&[gtk::accessible::Property::Label("Search worktrees")]);
        search.connect_search_changed(|entry| {
            let _ = entry.activate_action("win.sidebar-search", Some(&entry.text().to_string().to_variant()));
        });
        let sidebar = gtk::ListBox::builder().margin_start(8).margin_end(8).margin_bottom(8).build();
        sidebar.update_property(&[gtk::accessible::Property::Label("Repositories and worktrees")]);
        let sidebar_scroll = gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).vexpand(true).child(&sidebar).build();
        let archived = gtk::CheckButton::with_label("Show archived");
        archived.set_action_name(Some("win.show-archived"));
        archived.set_margin_start(8);
        let footer = gtk::Box::new(gtk::Orientation::Vertical, 4);
        footer.add_css_class("grove-sidebar-footer");
        footer.append(&footer_row(
            "New worktree",
            "list-add-symbolic",
            "Ctrl+Shift+N",
            "win.new-worktree",
            "Create a branch with its own checkout (Ctrl+Shift+N)",
        ));
        let add = footer_row("Add repository", "folder-new-symbolic", "Ctrl+Shift+O", "win.add-repository", "Add a repository or folder (Ctrl+Shift+O)");
        add.update_property(&[gtk::accessible::Property::Label("Add repository or folder")]);
        footer.append(&add);
        footer.append(&archived);
        let side = gtk::Box::new(gtk::Orientation::Vertical, 8);
        side.add_css_class("grove-sidebar");
        side.set_size_request(crate::style::SIDEBAR_WIDTH, -1);
        side.append(&search);
        side.append(&sidebar_scroll);
        side.append(&footer);

        // Heading and toolbar of the selected worktree.
        let branch = gtk::Label::builder().xalign(0.0).build();
        branch.add_css_class("heading");
        let path = gtk::Label::builder().xalign(0.0).ellipsize(gtk::pango::EllipsizeMode::Middle).selectable(true).build();
        path.add_css_class("dim-label");
        path.add_css_class("monospace");
        let names = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(2).hexpand(true).build();
        names.append(&branch);
        names.append(&path);
        let open_button = gtk::Button::with_label("Open");
        open_button.set_action_name(Some("win.open-in"));
        open_button.set_tooltip_text(Some("Open the worktree in the chosen app; the arrow chooses another"));
        let open_menu = gtk::MenuButton::builder().icon_name("pan-down-symbolic").tooltip_text("Open in another app").build();
        open_menu.update_property(&[gtk::accessible::Property::Label("Choose an app to open the worktree in")]);
        let targets = gio::Menu::new();
        for target in grove_core::open_target::ALL {
            targets.append_item(&target_item(target.title(), "win.open-with", &target.id().to_variant()));
        }
        open_menu.set_menu_model(Some(&targets));
        let open_group = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        open_group.add_css_class("linked");
        open_group.append(&open_button);
        open_group.append(&open_menu);
        let files_toggle = gtk::ToggleButton::builder().icon_name("view-list-symbolic").tooltip_text("Browse files (Ctrl+Shift+B)").build();
        files_toggle.set_action_name(Some("win.toggle-files"));
        files_toggle.update_property(&[gtk::accessible::Property::Label("Browse files")]);
        let changes_toggle = gtk::ToggleButton::with_label("Changes");
        changes_toggle.set_action_name(Some("win.toggle-changes"));
        changes_toggle.set_tooltip_text(Some("Review the working tree's changes (Ctrl+Shift+G)"));
        let split_menu = gtk::MenuButton::builder().icon_name("view-dual-symbolic").tooltip_text("Split the terminal").build();
        split_menu.update_property(&[gtk::accessible::Property::Label("Split pane")]);
        split_menu.set_menu_model(Some(&section(&[("Split Left / Right", "win.split-right"), ("Split Top / Bottom", "win.split-down")])));
        let scripts_menu = gio::Menu::new();
        let scripts_button = gtk::MenuButton::builder().label("Scripts").menu_model(&scripts_menu).tooltip_text("Run a saved script in this worktree").build();
        let stop_button = gtk::Button::with_label("Stop");
        stop_button.set_action_name(Some("win.stop-script"));
        stop_button.set_tooltip_text(Some("End this script tab's processes"));
        let restart_button = gtk::Button::with_label("Restart");
        restart_button.set_action_name(Some("win.restart-script"));
        restart_button.set_tooltip_text(Some("Run the saved command again"));
        let toolbar = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        for widget in [
            open_group.upcast_ref::<gtk::Widget>(),
            files_toggle.upcast_ref(),
            changes_toggle.upcast_ref(),
            split_menu.upcast_ref(),
            scripts_button.upcast_ref(),
        ] {
            toolbar.append(widget);
        }
        toolbar.append(&stop_button);
        toolbar.append(&restart_button);
        let heading =
            gtk::Box::builder().orientation(gtk::Orientation::Horizontal).spacing(8).margin_start(12).margin_end(12).margin_top(8).margin_bottom(8).build();
        heading.append(&names);
        heading.append(&toolbar);

        // Find bar for the active terminal.
        let find_entry = gtk::SearchEntry::builder().placeholder_text("Find in terminal").width_chars(30).build();
        find_entry.update_property(&[gtk::accessible::Property::Label("Find in terminal")]);
        let find_previous = icon_button("go-up-symbolic", "win.find-previous", "Previous match (Shift+Enter)", "Previous match");
        let find_next = icon_button("go-down-symbolic", "win.find-next", "Next match (Enter)", "Next match");
        let find_status = gtk::Label::new(None);
        find_status.add_css_class("dim-label");
        let find_box = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        find_box.append(&find_entry);
        find_box.append(&find_previous);
        find_box.append(&find_next);
        find_box.append(&find_status);
        let find_bar = gtk::SearchBar::builder().child(&find_box).show_close_button(true).build();
        find_bar.connect_entry(&find_entry);
        find_entry.connect_search_changed(|entry| {
            let _ = entry.activate_action("win.find-text", Some(&entry.text().to_string().to_variant()));
        });
        find_entry.connect_activate(|entry| {
            let _ = entry.activate_action("win.find-next", None);
        });
        find_entry.connect_next_match(|entry| {
            let _ = entry.activate_action("win.find-next", None);
        });
        find_entry.connect_previous_match(|entry| {
            let _ = entry.activate_action("win.find-previous", None);
        });
        let shift_enter = gtk::EventControllerKey::new();
        shift_enter.connect_key_pressed(|controller, key, _, modifiers| {
            if key == gtk::gdk::Key::Return && modifiers.contains(gtk::gdk::ModifierType::SHIFT_MASK) {
                if let Some(widget) = controller.widget() {
                    let _ = widget.activate_action("win.find-previous", None);
                }
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        find_entry.add_controller(shift_enter);
        find_entry.connect_stop_search(|entry| {
            let _ = entry.activate_action("win.find-closed", None);
        });

        let stack = gtk::Stack::new();
        stack.set_vexpand(true);
        stack.set_hexpand(true);
        stack.add_named(&empty_state(), Some("empty"));
        let files = FileBrowser::new();
        let files_panel = gtk::Box::new(gtk::Orientation::Vertical, 0);
        files_panel.append(&gtk::Separator::new(gtk::Orientation::Vertical));
        files_panel.append(&files.widget);
        files_panel.set_visible(false);
        let terminals = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        terminals.append(&stack);
        terminals.append(&files_panel);
        let changes = ChangesView::new();
        let content = gtk::Stack::new();
        content.set_vexpand(true);
        content.add_named(&terminals, Some("terminals"));
        content.add_named(&changes.widget, Some("changes"));

        let notice = gtk::Label::builder().xalign(0.0).wrap(true).hexpand(true).build();
        let dismiss = icon_button("window-close-symbolic", "win.dismiss-notice", "Dismiss", "Dismiss notice");
        dismiss.set_has_frame(false);
        let notice_bar = gtk::Box::builder().spacing(8).visible(false).build();
        notice_bar.add_css_class("grove-notice");
        notice_bar.append(&notice);
        notice_bar.append(&dismiss);
        let spinner = gtk::Spinner::new();
        spinner.start();
        let progress = gtk::Label::builder().xalign(0.0).hexpand(true).ellipsize(gtk::pango::EllipsizeMode::Middle).build();
        let cancel = gtk::Button::with_label("Cancel");
        cancel.set_action_name(Some("win.cancel-progress"));
        let progress_bar = gtk::Box::builder().spacing(8).margin_start(12).margin_end(12).margin_top(4).margin_bottom(4).visible(false).build();
        progress_bar.append(&spinner);
        progress_bar.append(&progress);
        progress_bar.append(&cancel);
        // Neutral, not orange: orange means only "waiting for input".
        let persistent_notice = gtk::Label::builder().visible(false).xalign(0.0).wrap(true).build();
        persistent_notice.add_css_class("grove-notice");
        persistent_notice.add_css_class("persistent");
        let main = gtk::Box::new(gtk::Orientation::Vertical, 0);
        main.add_css_class("grove-main");
        main.append(&heading);
        main.append(&find_bar);
        main.append(&content);
        main.append(&progress_bar);
        main.append(&notice_bar);
        main.append(&persistent_notice);

        let paned = gtk::Paned::builder()
            .orientation(gtk::Orientation::Horizontal)
            .start_child(&side)
            .end_child(&main)
            .position(crate::style::SIDEBAR_WIDTH)
            .shrink_start_child(false)
            .resize_start_child(false)
            .shrink_end_child(false)
            .build();
        window.add_css_class("grove-window");
        window.set_child(Some(&paned));

        let this = Rc::new(Window {
            window,
            sidebar,
            rows: RefCell::new(Vec::new()),
            stack,
            content,
            files_panel,
            branch,
            path,
            toolbar,
            open_button,
            changes_toggle,
            stop_button,
            restart_button,
            scripts_menu,
            scripts_shown: RefCell::new(Vec::new()),
            find_bar,
            find_entry,
            find_status,
            notice_bar,
            notice,
            persistent_notice,
            progress_bar,
            progress,
            notebooks: RefCell::new(BTreeMap::new()),
            changes,
            files,
            extras: RefCell::new(Extras::default()),
            syncing: Cell::new(false),
        });
        this.connect_sidebar();
        this
    }

    fn connect_sidebar(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        self.sidebar.connect_row_selected(move |list, row| {
            let (Some(this), Some(row)) = (weak.upgrade(), row) else { return };
            if this.syncing.get() {
                return;
            }
            let path = match this.rows.borrow().get(row.index() as usize) {
                Some((SidebarRow::Worktree { path, .. }, _)) => path.clone(),
                _ => return,
            };
            let _ = list.activate_action("win.select-path", Some(&path.to_variant()));
        });
        let weak = Rc::downgrade(self);
        self.sidebar.connect_row_activated(move |list, row| {
            let Some(this) = weak.upgrade() else { return };
            let root = match this.rows.borrow().get(row.index() as usize) {
                Some((SidebarRow::Heading { root, .. }, _)) => root.clone(),
                _ => return,
            };
            let _ = list.activate_action("win.toggle-collapse", Some(&root.to_variant()));
        });
        // Right-click, the Menu key or Shift+F10 opens the row's menu.
        let click = gtk::GestureClick::new();
        click.set_button(3);
        let weak = Rc::downgrade(self);
        click.connect_pressed(move |_, _, x, y| {
            let Some(this) = weak.upgrade() else { return };
            if let Some(row) = this.sidebar.row_at_y(y as i32) {
                this.show_row_menu(row.index() as usize, x, y);
            }
        });
        self.sidebar.add_controller(click);
        let keys = gtk::EventControllerKey::new();
        let weak = Rc::downgrade(self);
        keys.connect_key_pressed(move |_, key, _, modifiers| {
            let Some(this) = weak.upgrade() else { return glib::Propagation::Proceed };
            let menu_key = key == gtk::gdk::Key::Menu || (key == gtk::gdk::Key::F10 && modifiers.contains(gtk::gdk::ModifierType::SHIFT_MASK));
            if !menu_key {
                return glib::Propagation::Proceed;
            }
            let row = this.sidebar.focus_child().and_downcast::<gtk::ListBoxRow>().or_else(|| this.sidebar.selected_row());
            if let Some(row) = row {
                let bounds = row
                    .compute_bounds(&this.sidebar)
                    .map(|rect| (f64::from(rect.x()) + 24.0, f64::from(rect.y() + rect.height() / 2.0)))
                    .unwrap_or((24.0, 12.0));
                this.show_row_menu(row.index() as usize, bounds.0, bounds.1);
            }
            glib::Propagation::Stop
        });
        self.sidebar.add_controller(keys);
    }

    /// The menu of a sidebar row.
    fn row_menu(&self, row: &SidebarRow) -> Option<gio::Menu> {
        let extras = self.extras.borrow();
        let menu = gio::Menu::new();
        match row {
            SidebarRow::Worktree { path, pinned, archived, muted, .. } => {
                let target = path.to_variant();
                let first = gio::Menu::new();
                first.append_item(&target_item(if *pinned { "Unpin" } else { "Pin" }, "win.pin-path", &target));
                first.append_item(&target_item(if *archived { "Unarchive" } else { "Archive" }, "win.archive-path", &target));
                if extras.notifications {
                    first.append_item(&target_item(if *muted { "Unmute Notifications" } else { "Mute Notifications" }, "win.mute-path", &target));
                }
                if extras.links.contains_key(path) {
                    first.append_item(&target_item("Open Pull Request", "win.open-pull-request", &target));
                }
                menu.append_section(None, &first);
                let second = gio::Menu::new();
                second.append_item(&target_item("Rename Branch…", "win.rename-path", &target));
                second.append_item(&target_item("Copy Path", "win.copy-path-of", &target));
                second.append_item(&target_item("Open Folder", "win.reveal-path", &target));
                second.append_item(&target_item("Remove Worktree…", "win.remove-path", &target));
                menu.append_section(None, &second);
            }
            SidebarRow::Heading { root, collapsed, .. } => {
                let target = root.to_variant();
                menu.append_item(&target_item(if *collapsed { "Show Worktrees" } else { "Hide Worktrees" }, "win.toggle-collapse", &target));
                menu.append_item(&target_item("Open Folder", "win.reveal-path", &target));
                menu.append_item(&target_item("Remove from Grove…", "win.remove-root", &target));
            }
            SidebarRow::Empty { .. } => return None,
        }
        Some(menu)
    }

    fn show_row_menu(&self, index: usize, x: f64, y: f64) {
        let row = match self.rows.borrow().get(index) {
            Some((row, _)) => row.clone(),
            None => return,
        };
        let Some(menu) = self.row_menu(&row) else { return };
        let popover = gtk::PopoverMenu::from_model(Some(&menu));
        popover.set_parent(&self.sidebar);
        popover.set_has_arrow(false);
        popover.set_pointing_to(Some(&gtk::gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
        popover.connect_closed(|popover| {
            let popover = popover.clone();
            glib::idle_add_local_once(move || popover.unparent());
        });
        popover.popup();
    }

    /// Makes the widgets match `state`. `page` returns the page widget of a pane.
    pub fn apply(self: &Rc<Self>, state: &WindowState, extras: &Extras, page: &dyn Fn(Id) -> Option<gtk::Widget>) {
        self.syncing.set(true);
        *self.extras.borrow_mut() = extras.clone();
        self.window.set_title(Some(&state.title));
        self.apply_sidebar(&state.sidebar);
        for (path, tabs, active) in &state.notebooks {
            self.apply_notebook(path, tabs, *active, page);
        }
        let wanted: Vec<&String> = state.notebooks.iter().map(|(p, _, _)| p).collect();
        let gone: Vec<String> = self.notebooks.borrow().keys().filter(|p| !wanted.contains(p)).cloned().collect();
        for path in gone {
            if let Some(notebook) = self.notebooks.borrow_mut().remove(&path) {
                self.stack.remove(&notebook.widget);
            }
        }
        match (&state.selected, &state.header) {
            (Some(path), Some((branch, full))) if self.notebooks.borrow().contains_key(path) => {
                self.stack.set_visible_child_name(path);
                self.branch.set_label(branch);
                self.path.set_label(full);
                self.toolbar.set_visible(true);
            }
            _ => {
                self.stack.set_visible_child_name("empty");
                self.branch.set_label("");
                self.path.set_label("");
                self.toolbar.set_visible(false);
                self.content.set_visible_child_name("terminals");
            }
        }
        self.apply_toolbar(state, extras);
        self.notice_bar.set_visible(state.notice.is_some());
        self.notice.set_label(state.notice.as_deref().unwrap_or(""));
        self.persistent_notice.set_visible(state.persistent_notice.is_some());
        self.persistent_notice.set_label(state.persistent_notice.as_deref().unwrap_or(""));
        self.progress_bar.set_visible(state.progress.is_some());
        self.progress.set_label(state.progress.as_deref().unwrap_or(""));
        self.syncing.set(false);
    }

    fn apply_toolbar(&self, state: &WindowState, extras: &Extras) {
        let toolbar = &state.toolbar;
        self.stop_button.set_visible(toolbar.script_tab);
        self.restart_button.set_visible(toolbar.script_tab);
        self.changes_toggle.set_visible(!toolbar.folder);
        self.open_button.set_label(&extras.open_title);
        if *self.scripts_shown.borrow() != toolbar.scripts {
            self.scripts_menu.remove_all();
            let scripts = gio::Menu::new();
            for (id, name, _) in &toolbar.scripts {
                scripts.append_item(&target_item(name, "win.run-script", &id.upper().to_variant()));
            }
            if !toolbar.scripts.is_empty() {
                self.scripts_menu.append_section(None, &scripts);
            }
            self.scripts_menu.append_section(None, &section(&[("Manage Scripts…", "win.manage-scripts"), ("Import grove.json…", "win.import-scripts")]));
            *self.scripts_shown.borrow_mut() = toolbar.scripts.clone();
        }
    }

    /// Shows the terminals or the Changes view.
    pub fn show_changes(&self, visible: bool) {
        self.content.set_visible_child_name(if visible { "changes" } else { "terminals" });
    }

    pub fn set_find_status(&self, text: &str) {
        self.find_status.set_label(text);
    }

    fn apply_sidebar(&self, desired: &[SidebarRow]) {
        let mut rows = self.rows.borrow_mut();
        let current: Vec<SidebarRow> = rows.iter().map(|(row, _)| row.clone()).collect();
        if !same_rows(&current, desired) {
            // Structure changed: rebuild. Otherwise labels are updated in place to keep focus.
            self.sidebar.remove_all();
            rows.clear();
            for row in desired {
                let widgets = row_widgets(row);
                self.sidebar.append(&widgets.item);
                rows.push((SidebarRow::Empty { text: String::new() }, widgets));
            }
        }
        for (index, row) in desired.iter().enumerate() {
            let (stored, widgets) = &mut rows[index];
            if stored != row {
                widgets.title.set_markup(&row.markup());
                set_class(&widgets.title, "quiet", row.quiet());
                if let Some((symbol, class)) = row.mark() {
                    widgets.mark.set_label(symbol);
                    replace_classes(&widgets.mark, &[class], "status-");
                }
                if let SidebarRow::Heading { collapsed, .. } = row {
                    widgets.chevron.set_icon_name(Some(if *collapsed { "pan-end-symbolic" } else { "pan-down-symbolic" }));
                }
                let detail = row.detail();
                widgets.detail.set_label(&detail);
                widgets.detail.set_visible(!detail.is_empty());
                match row.chip() {
                    Some((text, class)) => {
                        widgets.chip.set_label(text);
                        replace_classes(&widgets.chip, &[class], "");
                        widgets.chip.add_css_class("grove-chip");
                        widgets.chip.set_visible(true);
                    }
                    None => widgets.chip.set_visible(false),
                }
                match row.badge() {
                    Some((text, tone)) => {
                        widgets.badge.set_label(&text);
                        replace_classes(&widgets.badge, &[tone], "tone-");
                        widgets.badge.set_visible(true);
                    }
                    None => widgets.badge.set_visible(false),
                }
                if let Some(count) = row.count() {
                    widgets.count.set_label(&count.to_string());
                }
                set_class(&widgets.item, "compact", matches!(row, SidebarRow::Worktree { compact: true, .. }));
                widgets.pin.set_visible(row.pinned());
                widgets.item.set_tooltip_text(Some(&row.tooltip()));
                widgets.item.update_property(&[gtk::accessible::Property::Label(&row.accessible_label())]);
                *stored = row.clone();
            }
            if let SidebarRow::Worktree { selected: true, .. } = row {
                if self.sidebar.selected_row().as_ref() != Some(&widgets.item) {
                    self.sidebar.select_row(Some(&widgets.item));
                }
            }
        }
        if !desired.iter().any(|r| matches!(r, SidebarRow::Worktree { selected: true, .. })) {
            self.sidebar.unselect_all();
        }
    }

    fn apply_notebook(self: &Rc<Self>, path: &str, tabs: &[TabView], active: Option<usize>, page: &dyn Fn(Id) -> Option<gtk::Widget>) {
        if !self.notebooks.borrow().contains_key(path) {
            let widget = gtk::Notebook::builder().scrollable(true).build();
            let weak = Rc::downgrade(self);
            let owner = path.to_string();
            widget.connect_switch_page(move |notebook, _, index| {
                let Some(this) = weak.upgrade() else { return };
                if this.syncing.get() {
                    return;
                }
                let id = this.notebooks.borrow().get(&owner).and_then(|n| n.pages.get(index as usize).copied());
                if let Some(id) = id {
                    let _ = notebook.activate_action("win.switch-tab", Some(&(owner.clone(), id.upper()).to_variant()));
                }
            });
            self.stack.add_named(&widget, Some(path));
            self.notebooks.borrow_mut().insert(path.to_string(), Notebook { widget, pages: Vec::new(), tabs: BTreeMap::new() });
        }
        let mut notebooks = self.notebooks.borrow_mut();
        let notebook = notebooks.get_mut(path).expect("notebook");
        let desired: Vec<Id> = tabs.iter().map(|t| t.id).collect();
        for op in plan_pages(&notebook.pages, &desired) {
            match op {
                PageOp::Remove(index) => {
                    notebook.widget.remove_page(Some(index as u32));
                    let id = notebook.pages.remove(index);
                    notebook.tabs.remove(&id);
                }
                PageOp::Append(id) => {
                    let tab = tabs.iter().find(|t| t.id == id).expect("tab");
                    let container = gtk::Box::new(gtk::Orientation::Vertical, 0);
                    container.set_hexpand(true);
                    container.set_vexpand(true);
                    let (label_box, label) = tab_label(path, tab);
                    notebook.widget.append_page(&container, Some(&label_box));
                    notebook.pages.push(id);
                    notebook.tabs.insert(id, TabPage { container, layout: None, label });
                }
            }
        }
        for (id, index) in reorder(&notebook.pages, &desired) {
            if let Some(tab) = notebook.tabs.get(&id) {
                notebook.widget.reorder_child(&tab.container, Some(index as u32));
            }
        }
        notebook.pages = desired;
        for tab in tabs {
            let Some(page_state) = notebook.tabs.get_mut(&tab.id) else { continue };
            if page_state.label.label() != tab.name {
                page_state.label.set_label(&tab.name);
            }
            if page_state.layout.as_ref() != Some(&tab.layout) {
                // Missing pane widgets (not spawned yet) are filled in on the next refresh.
                if tab.panes.iter().all(|id| page(*id).is_some()) {
                    rebuild_layout(&page_state.container, &tab.layout, page);
                    page_state.layout = Some(tab.layout.clone());
                }
            }
        }
        if let Some(index) = active {
            if notebook.widget.current_page() != Some(index as u32) {
                notebook.widget.set_current_page(Some(index as u32));
            }
        }
    }
}

fn row_widgets(row: &SidebarRow) -> RowWidgets {
    let mark = gtk::Label::builder().visible(matches!(row, SidebarRow::Worktree { .. })).build();
    mark.add_css_class("grove-mark");
    let chevron = gtk::Image::builder().pixel_size(12).visible(matches!(row, SidebarRow::Heading { .. })).build();
    chevron.add_css_class("grove-quiet");
    let title = gtk::Label::builder().xalign(0.0).ellipsize(gtk::pango::EllipsizeMode::Middle).build();
    let detail = gtk::Label::builder().visible(false).build();
    detail.add_css_class("grove-detail");
    let spacer = gtk::Box::builder().hexpand(true).build();
    let chip = gtk::Label::builder().visible(false).build();
    let badge = gtk::Label::builder().visible(false).build();
    badge.add_css_class("grove-mono-sm");
    let count = gtk::Label::builder().visible(matches!(row, SidebarRow::Heading { .. })).build();
    count.add_css_class("grove-mono-sm");
    count.add_css_class("grove-quiet");
    let pin = gtk::Image::from_icon_name("view-pin-symbolic");
    pin.add_css_class("grove-pin");
    pin.set_pixel_size(12);
    pin.set_visible(false);
    pin.set_tooltip_text(Some("Pinned"));
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    for widget in [
        mark.upcast_ref::<gtk::Widget>(),
        chevron.upcast_ref(),
        title.upcast_ref(),
        detail.upcast_ref(),
        spacer.upcast_ref(),
        chip.upcast_ref(),
        badge.upcast_ref(),
        count.upcast_ref(),
        pin.upcast_ref(),
    ] {
        content.append(widget);
    }
    let item = gtk::ListBoxRow::builder().child(&content).build();
    match row {
        SidebarRow::Heading { .. } => {
            title.add_css_class("grove-title");
            title.set_ellipsize(gtk::pango::EllipsizeMode::End);
            item.add_css_class("grove-heading");
            item.set_selectable(false);
            item.set_activatable(true);
        }
        SidebarRow::Empty { .. } => {
            title.add_css_class("grove-quiet");
            title.add_css_class("grove-body-sm");
            title.set_wrap(true);
            title.set_ellipsize(gtk::pango::EllipsizeMode::None);
            item.set_selectable(false);
            item.set_activatable(false);
        }
        SidebarRow::Worktree { .. } => title.add_css_class("grove-branch"),
    }
    RowWidgets { item, mark, chevron, title, detail, chip, badge, count, pin }
}

/// Adds or removes one CSS class.
pub fn set_class(widget: &impl IsA<gtk::Widget>, class: &str, on: bool) {
    if on {
        widget.add_css_class(class);
    } else {
        widget.remove_css_class(class);
    }
}

/// Removes the classes that start with `prefix` (every class when it is empty, except Grove's own), then adds `classes`.
pub fn replace_classes(widget: &impl IsA<gtk::Widget>, classes: &[&str], prefix: &str) {
    for class in widget.css_classes() {
        let keep = if prefix.is_empty() { class.starts_with("grove-") } else { !class.starts_with(prefix) };
        if !keep {
            widget.remove_css_class(&class);
        }
    }
    for class in classes {
        widget.add_css_class(class);
    }
}

/// A sidebar footer action: icon, label and its shortcut in a key chip.
fn footer_row(label: &str, icon: &str, keys: &str, action: &str, tooltip: &str) -> gtk::Button {
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    content.append(&gtk::Image::from_icon_name(icon));
    content.append(&gtk::Label::builder().label(label).xalign(0.0).hexpand(true).build());
    content.append(&key_chip(keys));
    let button = gtk::Button::builder().child(&content).action_name(action).tooltip_text(tooltip).build();
    button.add_css_class("grove-footer-row");
    button.update_property(&[gtk::accessible::Property::Label(label)]);
    button
}

/// A keyboard shortcut in a quiet monospace chip.
pub fn key_chip(keys: &str) -> gtk::Label {
    let chip = gtk::Label::new(Some(keys));
    chip.add_css_class("grove-keychip");
    chip
}

fn tab_label(path: &str, tab: &TabView) -> (gtk::Box, gtk::Label) {
    let target = (path.to_string(), tab.id.upper()).to_variant();
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    if let Some(_script) = tab.script {
        content.append(&gtk::Image::from_icon_name("media-playback-start-symbolic"));
    }
    let label = gtk::Label::new(Some(&tab.name));
    content.append(&label);
    let close = gtk::Button::from_icon_name("window-close-symbolic");
    close.set_has_frame(false);
    close.set_tooltip_text(Some("Close tab (Ctrl+Shift+W)"));
    close.update_property(&[gtk::accessible::Property::Label("Close tab")]);
    close.set_action_name(Some("win.close-tab-id"));
    close.set_action_target_value(Some(&target));
    content.append(&close);
    let menu = gio::Menu::new();
    menu.append_item(&target_item("Rename Tab…", "win.rename-tab", &target));
    menu.append_item(&target_item("Move Left", "win.move-tab-left", &target));
    menu.append_item(&target_item("Move Right", "win.move-tab-right", &target));
    menu.append_item(&target_item("Close Tab", "win.close-tab-id", &target));
    let click = gtk::GestureClick::new();
    click.set_button(3);
    let owner = content.clone();
    click.connect_pressed(move |_, _, x, y| {
        let popover = gtk::PopoverMenu::from_model(Some(&menu));
        popover.set_parent(&owner);
        popover.set_has_arrow(false);
        popover.set_pointing_to(Some(&gtk::gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
        popover.connect_closed(|popover| {
            let popover = popover.clone();
            glib::idle_add_local_once(move || popover.unparent());
        });
        popover.popup();
    });
    content.add_controller(click);
    (content, label)
}

/// Takes a pane's page out of whatever split or box holds it.
fn detach(widget: &gtk::Widget) {
    let Some(parent) = widget.parent() else { return };
    if let Some(paned) = parent.downcast_ref::<gtk::Paned>() {
        if paned.start_child().as_ref() == Some(widget) {
            paned.set_start_child(None::<&gtk::Widget>);
        } else {
            paned.set_end_child(None::<&gtk::Widget>);
        }
    } else if let Some(container) = parent.downcast_ref::<gtk::Box>() {
        container.remove(widget);
    } else {
        widget.unparent();
    }
}

/// Replaces the tab page's content with `layout`: panes are moved, never recreated.
fn rebuild_layout(container: &gtk::Box, layout: &SplitNode, page: &dyn Fn(Id) -> Option<gtk::Widget>) {
    while let Some(child) = container.first_child() {
        container.remove(&child);
    }
    for id in layout.leaves() {
        if let Some(widget) = page(id) {
            detach(&widget);
        }
    }
    if let Some(widget) = build(layout, page) {
        container.append(&widget);
    }
}

fn build(node: &SplitNode, page: &dyn Fn(Id) -> Option<gtk::Widget>) -> Option<gtk::Widget> {
    match node {
        SplitNode::Pane { id } => page(*id),
        SplitNode::Split { vertical, first, second } => {
            // `vertical` is a left / right split (the Mac's HSplitView).
            let orientation = if *vertical { gtk::Orientation::Horizontal } else { gtk::Orientation::Vertical };
            let paned = gtk::Paned::builder()
                .orientation(orientation)
                .wide_handle(true)
                .resize_start_child(true)
                .resize_end_child(true)
                .shrink_start_child(false)
                .shrink_end_child(false)
                .hexpand(true)
                .vexpand(true)
                .build();
            paned.set_start_child(build(first, page).as_ref());
            paned.set_end_child(build(second, page).as_ref());
            // Start half and half once the split has a size.
            paned.add_tick_callback(move |paned, _| {
                let size = if paned.orientation() == gtk::Orientation::Horizontal { paned.width() } else { paned.height() };
                if size > 0 {
                    paned.set_position(size / 2);
                    glib::ControlFlow::Break
                } else {
                    glib::ControlFlow::Continue
                }
            });
            Some(paned.upcast())
        }
    }
}

/// The empty-state text. Tmux is promised only as far as it is on: the notice above a terminal says when it is off.
const EMPTY_STATE_TEXT: &str = "Grove gives each coding task its own Git worktree and terminal.\nAdd a repository to start. Terminals keep running in tmux after you quit, unless the notice above a terminal says tmux is off.";

fn empty_state() -> gtk::Box {
    let content = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(12).valign(gtk::Align::Center).halign(gtk::Align::Center).build();
    let title = gtk::Label::builder().label("Room to branch out.").build();
    title.add_css_class("title-1");
    let text = gtk::Label::builder().label(EMPTY_STATE_TEXT).justify(gtk::Justification::Center).wrap(true).build();
    text.add_css_class("dim-label");
    let button = gtk::Button::with_label("Add a repository or folder…");
    button.set_action_name(Some("win.add-repository"));
    button.add_css_class("suggested-action");
    button.add_css_class("pill");
    let clone = gtk::Button::with_label("Clone a repository…");
    clone.set_action_name(Some("win.clone-repository"));
    clone.add_css_class("pill");
    let shortcuts = gtk::Label::builder()
        .label("Ctrl+Shift+O add repository · Ctrl+Shift+N new worktree · Ctrl+Shift+T new tab · Ctrl+Shift+P command palette · Ctrl+Shift+A next waiting worktree")
        .wrap(true)
        .justify(gtk::Justification::Center)
        .build();
    shortcuts.add_css_class("dim-label");
    content.append(&title);
    content.append(&text);
    content.append(&button);
    content.append(&clone);
    content.append(&shortcuts);
    content
}

/// A modal list of every shortcut (menu "Keyboard Shortcuts", Ctrl+?).
pub fn show_shortcuts(parent: &gtk::Window) {
    crate::dialogs::shortcuts(parent, crate::SHORTCUTS);
}

#[cfg(test)]
mod tests {
    use super::EMPTY_STATE_TEXT;

    #[test]
    fn the_empty_state_does_not_promise_tmux_unconditionally() {
        assert!(!EMPTY_STATE_TEXT.contains("keep running in tmux after you quit."));
        assert!(EMPTY_STATE_TEXT.contains("notice above a terminal"));
    }
}
