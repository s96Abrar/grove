//! Widgets, and `apply`, which makes them match a `WindowState`. All decisions
//! (what rows, which pages, which layout, which title) are made in grove-core's
//! `window_state`. Widgets talk back only through `win.*` actions (main.rs).
use crate::changes::ChangesView;
use crate::files::FileBrowser;
use grove_core::performance::Tier;
use grove_core::state::{Id, SplitNode};
use grove_core::status::WorktreeStatus;
use grove_core::window_state::{
    abbreviate_home, change_count_label, landing, plan_pages, reorder, same_rows, DraggedRow, Landing, Moves, PageOp, SidebarRow, TabView, WindowState,
};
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
    dot: gtk::Box,
    status: Option<WorktreeStatus>,
}

pub struct Notebook {
    pub widget: gtk::Notebook,
    pub pages: Vec<Id>,
    tabs: BTreeMap<Id, TabPage>,
    /// Stop and Restart beside the tabs, shown for a script tab.
    script_buttons: gtk::Box,
}

/// The Mac's minimum window size.
pub const MIN_WIDTH: i32 = 1000;
pub const MIN_HEIGHT: i32 = 640;

/// The main header's widgets.
struct Header {
    crumbs: gtk::Box,
    repo: gtk::Box,
    root: gtk::Label,
    branch: gtk::Label,
    path: gtk::Label,
    switcher: gtk::Box,
    terminal: gtk::ToggleButton,
    changes: gtk::ToggleButton,
    changes_count: gtk::Label,
    attention: gtk::Button,
    attention_label: gtk::Label,
    attention_keys: gtk::Label,
    palette: gtk::Button,
    palette_keys: gtk::Label,
    performance: gtk::MenuButton,
    performance_icon: gtk::Image,
    performance_label: gtk::Label,
    performance_note: gtk::Label,
    open: gtk::Box,
    open_label: gtk::Label,
}

impl Header {
    fn new() -> Header {
        let root = gtk::Label::builder().ellipsize(gtk::pango::EllipsizeMode::End).build();
        root.add_css_class("grove-breadcrumb-root");
        let separator = gtk::Label::new(Some("›"));
        separator.add_css_class("grove-breadcrumb-root");
        let branch = gtk::Label::builder().ellipsize(gtk::pango::EllipsizeMode::Middle).build();
        branch.add_css_class("grove-breadcrumb-branch");
        let path = gtk::Label::builder().ellipsize(gtk::pango::EllipsizeMode::Middle).build();
        path.add_css_class("grove-path-chip");
        let repo = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        repo.append(&root);
        repo.append(&separator);
        let crumbs = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        crumbs.set_margin_start(8);
        crumbs.append(&repo);
        crumbs.append(&branch);
        crumbs.append(&path);

        let terminal = segment("Terminal", None);
        terminal.set_tooltip_text(Some("Show the terminals"));
        let changes_count = gtk::Label::new(None);
        changes_count.add_css_class("grove-count");
        let changes = segment("Changes", Some(&changes_count));
        changes.set_group(Some(&terminal));
        changes.set_tooltip_text(Some("Review the working tree's changes (Ctrl+Shift+G)"));
        changes.update_property(&[gtk::accessible::Property::Label("Changes")]);
        terminal.set_active(true);
        for (button, show) in [(&terminal, false), (&changes, true)] {
            button.connect_toggled(move |button| {
                // Only a click that changes the view: the action keeps Ctrl+Shift+G, the palette and this in step.
                if button.is_active() {
                    let _ = button.activate_action("win.show-changes", Some(&show.to_variant()));
                }
            });
        }
        let files = gtk::ToggleButton::builder().icon_name("folder-symbolic").action_name("win.toggle-files").valign(gtk::Align::Center).build();
        files.add_css_class("grove-icon");
        files.set_tooltip_text(Some("Browse files (Ctrl+Shift+B)"));
        files.update_property(&[gtk::accessible::Property::Label("Browse files")]);
        let switcher = gtk::Box::new(gtk::Orientation::Horizontal, 2);
        switcher.add_css_class("grove-switcher");
        switcher.update_property(&[gtk::accessible::Property::Label("Workspace views")]);
        switcher.set_valign(gtk::Align::Center);
        switcher.append(&terminal);
        switcher.append(&changes);
        let views = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        views.append(&switcher);
        views.append(&files);

        // Every label in the header may shorten, so the header fits the 1000 px minimum width;
        // the breadcrumb's path shortens first.
        let attention_label = gtk::Label::new(None);
        let attention_keys = gtk::Label::builder().label("Ctrl+Shift+A").ellipsize(gtk::pango::EllipsizeMode::End).build();
        attention_keys.add_css_class("grove-mono-sm");
        attention_keys.set_opacity(0.8);
        let attention_content = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        attention_content.append(&attention_label);
        attention_content.append(&attention_keys);
        let attention = gtk::Button::builder().child(&attention_content).action_name("win.next-attention").visible(false).build();
        attention.add_css_class("grove-attention-pill");
        attention.set_valign(gtk::Align::Center);
        attention.set_tooltip_text(Some("Next worktree that needs attention (Ctrl+Shift+A)"));

        let palette_content = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        palette_content.append(&gtk::Image::from_icon_name("system-search-symbolic"));
        let palette_keys = gtk::Label::builder().label("Ctrl+Shift+P").ellipsize(gtk::pango::EllipsizeMode::End).build();
        palette_keys.add_css_class("grove-mono-sm");
        palette_content.append(&palette_keys);
        let palette = gtk::Button::builder().child(&palette_content).action_name("win.palette").tooltip_text("Command palette (Ctrl+Shift+P)").build();
        palette.add_css_class("grove-palette-chip");
        palette.set_valign(gtk::Align::Center);
        palette.update_property(&[gtk::accessible::Property::Label("Command palette")]);

        let performance_icon = gtk::Image::from_icon_name("power-profile-performance-symbolic");
        let performance_label = gtk::Label::builder().xalign(0.0).ellipsize(gtk::pango::EllipsizeMode::End).build();
        let performance_content = gtk::Box::new(gtk::Orientation::Horizontal, 5);
        performance_content.append(&performance_icon);
        performance_content.append(&performance_label);
        let performance_note = gtk::Label::builder().xalign(0.0).wrap(true).max_width_chars(36).build();
        performance_note.add_css_class("grove-body-sm");
        performance_note.add_css_class("grove-quiet");
        let performance =
            gtk::MenuButton::builder().child(&performance_content).popover(&performance_popover(&performance_note)).tooltip_text("Performance profile").build();
        performance.add_css_class("grove-pill");
        performance.set_has_frame(false);
        performance.set_valign(gtk::Align::Center);

        let open_label = gtk::Label::builder().ellipsize(gtk::pango::EllipsizeMode::End).build();
        let open_button = gtk::Button::builder()
            .child(&open_label)
            .action_name("win.open-in")
            .tooltip_text("Open the worktree in the chosen app; the arrow chooses another")
            .build();
        let open_menu = gtk::MenuButton::builder().icon_name("pan-down-symbolic").tooltip_text("Open in another app").build();
        open_menu.update_property(&[gtk::accessible::Property::Label("Choose an app to open the worktree in")]);
        let targets = gio::Menu::new();
        for target in grove_core::open_target::ALL {
            targets.append_item(&target_item(target.title(), "win.open-with", &target.id().to_variant()));
        }
        open_menu.set_menu_model(Some(&targets));
        let open = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        open.add_css_class("linked");
        open.set_valign(gtk::Align::Center);
        open.append(&open_button);
        open.append(&open_menu);

        Header {
            crumbs,
            repo,
            root,
            branch,
            path,
            switcher: views,
            terminal,
            changes,
            changes_count,
            attention,
            attention_label,
            attention_keys,
            palette,
            palette_keys,
            performance,
            performance_icon,
            performance_label,
            performance_note,
            open,
            open_label,
        }
    }
}

/// One segment of the Terminal | Changes switch: a label and an optional count.
fn segment(label: &str, count: Option<&gtk::Label>) -> gtk::ToggleButton {
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    content.append(&gtk::Label::new(Some(label)));
    if let Some(count) = count {
        content.append(count);
    }
    let button = gtk::ToggleButton::builder().child(&content).build();
    button.add_css_class("grove-segment");
    button
}

/// The performance pill's popover: Auto, High Performance or Efficient, and what Efficient changes.
fn performance_popover(note: &gtk::Label) -> gtk::Popover {
    let content = gtk::Box::new(gtk::Orientation::Vertical, 10);
    content.set_margin_start(12);
    content.set_margin_end(12);
    content.set_margin_top(12);
    content.set_margin_bottom(12);
    let title = gtk::Label::builder().label("Performance").xalign(0.0).build();
    title.add_css_class("grove-title");
    content.append(&title);
    let mut group: Option<gtk::CheckButton> = None;
    for profile in grove_core::performance::PROFILES {
        let choice = gtk::CheckButton::builder().label(profile.label()).action_name("win.performance-profile").build();
        choice.set_action_target_value(Some(&profile.id().to_variant()));
        if let Some(first) = &group {
            choice.set_group(Some(first));
        } else {
            group = Some(choice.clone());
        }
        content.append(&choice);
    }
    let explanation = gtk::Label::builder().label(grove_core::performance::EXPLANATION).xalign(0.0).wrap(true).max_width_chars(36).build();
    explanation.add_css_class("grove-body-sm");
    explanation.add_css_class("grove-quiet");
    content.append(&explanation);
    content.append(note);
    gtk::Popover::builder().child(&content).build()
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
    /// The Changes view is shown (the Terminal | Changes switch).
    pub changes_visible: bool,
    /// The performance tier in effect, and why (Auto's triggers).
    pub tier: Option<grove_core::performance::Tier>,
    pub triggers: Vec<String>,
    /// The home folder, shown as ~ in the header's path.
    pub home: String,
}

pub struct Window {
    pub window: gtk::ApplicationWindow,
    sidebar: gtk::ListBox,
    rows: RefCell<Vec<(SidebarRow, RowWidgets)>>,
    stack: gtk::Stack,
    content: gtk::Stack,
    pub files_panel: gtk::Box,
    header: Header,
    main_header: crate::fit::FitBox,
    /// What the header showed when it was last fitted to its width.
    header_key: RefCell<String>,
    /// The Scripts menu of every tab bar.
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
    /// The sidebar is filtered, so its rows cannot be dragged.
    searching: Cell<bool>,
    /// The sidebar row being dragged, and the row that shows where it would land.
    dragged: RefCell<Option<DraggedRow>>,
    drop_line: RefCell<Option<gtk::ListBoxRow>>,
}

/// What a dragged sidebar row offers: Grove's own type, so a terminal or another app does not
/// accept it and typing a path by accident is not possible.
const ROW_MIME_TYPE: &str = "application/x-grove-sidebar-row";

fn item(label: &str, action: &str) -> gio::MenuItem {
    gio::MenuItem::new(Some(label), Some(action))
}

fn target_item(label: &str, action: &str, target: &glib::Variant) -> gio::MenuItem {
    let item = gio::MenuItem::new(Some(label), None);
    item.set_action_and_target_value(Some(action), Some(target));
    item
}

/// Move Up and Move Down, the menu alternative to dragging; greyed out where a row cannot move.
fn move_items(moves: Moves, up: &str, down: &str, target: &glib::Variant) -> gio::Menu {
    let menu = gio::Menu::new();
    for (label, action, possible) in [("Move Up", up, moves.up), ("Move Down", down, moves.down)] {
        menu.append_item(&if possible { target_item(label, action, target) } else { item(label, "win.unavailable") });
    }
    menu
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
            ("Move Worktree Up", "win.move-worktree-up"),
            ("Move Worktree Down", "win.move-worktree-down"),
            ("Archive / Unarchive Worktree", "win.archive-worktree"),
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

/// The left / right split icon turned a quarter, for top / bottom.
fn rotated_split_icon() -> gtk::Widget {
    let image = gtk::Image::from_icon_name("view-dual-symbolic");
    image.add_css_class("grove-rotate");
    image.upcast()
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
        let window = gtk::ApplicationWindow::builder().application(application).title("Grove").default_width(1280).default_height(800).build();
        // The Mac's minimum window size.
        window.set_size_request(MIN_WIDTH, MIN_HEIGHT);
        // Client-side decorations without a title bar: the sidebar and the main area each have a header.
        window.set_titlebar(Some(&gtk::Box::builder().visible(false).build()));

        // Sidebar header: window controls on the left (when the layout puts them there), "Grove"
        // and the main menu. New worktree is in the footer.
        let menu_button = gtk::MenuButton::builder().icon_name("open-menu-symbolic").menu_model(&main_menu()).tooltip_text("Menu").build();
        menu_button.set_has_frame(false);
        menu_button.update_property(&[gtk::accessible::Property::Label("Main menu")]);
        let app_title = gtk::Label::builder().label("Grove").xalign(0.0).hexpand(true).build();
        app_title.add_css_class("grove-app-title");
        let sidebar_header = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        sidebar_header.add_css_class("grove-header");
        sidebar_header.append(&gtk::WindowControls::new(gtk::PackType::Start));
        sidebar_header.append(&app_title);
        sidebar_header.append(&menu_button);

        // Sidebar: search, repositories and worktrees, then New worktree and Add repository.
        let search = gtk::SearchEntry::builder().placeholder_text("Find a worktree…").margin_start(8).margin_end(8).margin_top(8).build();
        search.update_property(&[gtk::accessible::Property::Label("Search worktrees")]);
        search.connect_search_changed(|entry| {
            let _ = entry.activate_action("win.sidebar-search", Some(&entry.text().to_string().to_variant()));
        });
        let sidebar = gtk::ListBox::builder().margin_start(8).margin_end(8).margin_bottom(8).build();
        sidebar.update_property(&[gtk::accessible::Property::Label("Repositories and worktrees")]);
        let sidebar_scroll = gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).vexpand(true).child(&sidebar).build();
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
        let side = gtk::Box::new(gtk::Orientation::Vertical, 8);
        side.add_css_class("grove-sidebar");
        side.set_size_request(crate::style::SIDEBAR_WIDTH, -1);
        side.append(&gtk::WindowHandle::builder().child(&sidebar_header).build());
        side.append(&search);
        side.append(&sidebar_scroll);
        side.append(&footer);

        // Main header: breadcrumb, Terminal | Changes | Files, attention, palette, performance, Open.
        let header = Header::new();
        let main_header = crate::fit::FitBox::new(6);
        main_header.add_css_class("grove-header");
        main_header.append(&header.crumbs);
        main_header.append(&header.switcher);
        main_header.append(&gtk::Box::builder().hexpand(true).build());
        main_header.append(&header.attention);
        main_header.append(&header.palette);
        main_header.append(&header.performance);
        main_header.append(&header.open);
        main_header.append(&gtk::WindowControls::new(gtk::PackType::End));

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
        let files_panel = gtk::Box::new(gtk::Orientation::Horizontal, 0);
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
        main.append(&gtk::WindowHandle::builder().child(&main_header).build());
        let fitted_header = main_header.clone();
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
            header,
            main_header: fitted_header,
            header_key: RefCell::new(String::new()),
            scripts_menu: gio::Menu::new(),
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
            searching: Cell::new(false),
            dragged: RefCell::new(None),
            drop_line: RefCell::new(None),
        });
        this.connect_sidebar();
        this.connect_sidebar_drag();
        let weak = Rc::downgrade(&this);
        this.main_header.connect_width(move |_| {
            if let Some(this) = weak.upgrade() {
                this.fit_header();
            }
        });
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
                // Tab into the list selects the selected row again: keep focus there, for the arrows and the Menu key.
                Some((SidebarRow::Worktree { path, selected: false, .. }, _)) => path.clone(),
                _ => return,
            };
            let _ = list.activate_action("win.select-path", Some(&path.to_variant()));
        });
        let weak = Rc::downgrade(self);
        self.sidebar.connect_row_activated(move |list, row| {
            let Some(this) = weak.upgrade() else { return };
            let (action, target) = match this.rows.borrow().get(row.index() as usize) {
                Some((SidebarRow::Heading { root, .. }, _)) => ("win.toggle-collapse", root.to_variant()),
                // A click or Return on the row that is already selected goes to its terminal.
                Some((SidebarRow::Worktree { path, selected: true, .. }, _)) => ("win.select-path", path.to_variant()),
                _ => return,
            };
            let _ = list.activate_action(action, Some(&target));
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

    /// Drag to reorder. The controllers are on the list, not on its rows, so they survive a rebuild.
    fn connect_sidebar_drag(self: &Rc<Self>) {
        let source = gtk::DragSource::builder().actions(gtk::gdk::DragAction::MOVE).build();
        let weak = Rc::downgrade(self);
        source.connect_prepare(move |source, _, y| {
            let this = weak.upgrade().filter(|this| !this.searching.get())?;
            let row = this.sidebar.row_at_y(y as i32)?;
            let dragged = DraggedRow::from_row(&this.rows.borrow().get(row.index() as usize)?.0)?;
            // Hung from the pointer, so the line where the row lands stays visible.
            source.set_icon(Some(&gtk::WidgetPaintable::new(Some(&row))), 0, 0);
            // The drag image shows the row itself, so this also keeps it readable over other rows.
            row.add_css_class("grove-dragging");
            *this.dragged.borrow_mut() = Some(dragged);
            Some(gtk::gdk::ContentProvider::for_bytes(ROW_MIME_TYPE, &glib::Bytes::from_static(b"")))
        });
        let weak = Rc::downgrade(self);
        source.connect_drag_end(move |_, _, _| {
            if let Some(this) = weak.upgrade() {
                this.dragged.take();
                this.show_drop_line(None);
                this.rows.borrow().iter().for_each(|(_, widgets)| widgets.item.remove_css_class("grove-dragging"));
            }
        });
        self.sidebar.add_controller(source);

        let formats = gtk::gdk::ContentFormats::new(&[ROW_MIME_TYPE]);
        let target = gtk::DropTargetAsync::new(Some(formats), gtk::gdk::DragAction::MOVE);
        let weak = Rc::downgrade(self);
        target.connect_drag_motion(move |_, _, _, y| {
            let landing = weak.upgrade().and_then(|this| {
                let landing = this.landing_at(y);
                this.show_drop_line(landing.as_ref());
                landing
            });
            landing.map_or(gtk::gdk::DragAction::empty(), |_| gtk::gdk::DragAction::MOVE)
        });
        let weak = Rc::downgrade(self);
        target.connect_drag_leave(move |_, _| {
            if let Some(this) = weak.upgrade() {
                this.show_drop_line(None);
            }
        });
        let weak = Rc::downgrade(self);
        target.connect_drop(move |_, drop, _, y| {
            let Some(this) = weak.upgrade() else { return false };
            this.show_drop_line(None);
            let (landing, dragged) = (this.landing_at(y), this.dragged.take());
            let (Some(landing), Some(dragged)) = (landing, dragged) else { return false };
            drop.finish(gtk::gdk::DragAction::MOVE);
            let _ = match (dragged, landing.tree) {
                (DraggedRow::Worktree(path), Some(tree)) => this.sidebar.activate_action("win.move-tree", Some(&(landing.root, path, tree).to_variant())),
                (DraggedRow::Repository(root), _) => this.sidebar.activate_action("win.move-root", Some(&(root, landing.root).to_variant())),
                (DraggedRow::Worktree(_), None) => Ok(()),
            };
            true
        });
        self.sidebar.add_controller(target);
    }

    /// Where the dragged row lands when it is dropped at `y` in the sidebar list.
    fn landing_at(&self, y: f64) -> Option<Landing> {
        let over = self.sidebar.row_at_y(y as i32)?.index() as usize;
        let rows: Vec<SidebarRow> = self.rows.borrow().iter().map(|(row, _)| row.clone()).collect();
        landing(&rows, self.dragged.borrow().as_ref()?, over)
    }

    /// Draws the line where the dragged row would land, or removes it.
    fn show_drop_line(&self, landing: Option<&Landing>) {
        let row = landing.and_then(|landing| self.sidebar.row_at_index(landing.line as i32));
        if let Some(previous) = self.drop_line.replace(row.clone()) {
            previous.remove_css_class("grove-drop-above");
            previous.remove_css_class("grove-drop-below");
        }
        if let (Some(row), Some(landing)) = (row, landing) {
            row.add_css_class(if landing.below { "grove-drop-below" } else { "grove-drop-above" });
        }
    }

    /// The menu of a sidebar row.
    fn row_menu(&self, row: &SidebarRow) -> Option<gio::Menu> {
        let extras = self.extras.borrow();
        let menu = gio::Menu::new();
        match row {
            SidebarRow::Worktree { path, pinned, archived, muted, moves, manual, .. } => {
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
                let order = move_items(*moves, "win.move-path-up", "win.move-path-down", &target);
                if *manual {
                    order.append_item(&target_item("Reset Order", "win.reset-order", &target));
                }
                menu.append_section(None, &order);
                let second = gio::Menu::new();
                second.append_item(&target_item("Rename Branch…", "win.rename-path", &target));
                second.append_item(&target_item("Copy Path", "win.copy-path-of", &target));
                second.append_item(&target_item("Open Folder", "win.reveal-path", &target));
                second.append_item(&target_item("Remove Worktree…", "win.remove-path", &target));
                menu.append_section(None, &second);
            }
            SidebarRow::Heading { root, collapsed, moves, .. } => {
                let target = root.to_variant();
                menu.append_section(None, &move_items(*moves, "win.move-root-up", "win.move-root-down", &target));
                menu.append_item(&target_item(if *collapsed { "Show Worktrees" } else { "Hide Worktrees" }, "win.toggle-collapse", &target));
                menu.append_item(&target_item("Open Folder", "win.reveal-path", &target));
                menu.append_item(&target_item("Remove from Grove…", "win.remove-root", &target));
            }
            SidebarRow::Empty { .. } => return None,
        }
        Some(menu)
    }

    fn show_row_menu(self: &Rc<Self>, index: usize, x: f64, y: f64) {
        let row = match self.rows.borrow().get(index) {
            Some((row, _)) => row.clone(),
            None => return,
        };
        let Some(menu) = self.row_menu(&row) else { return };
        let popover = gtk::PopoverMenu::from_model(Some(&menu));
        popover.set_parent(&self.sidebar);
        popover.set_has_arrow(false);
        popover.set_pointing_to(Some(&gtk::gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
        let before = gtk::prelude::RootExt::focus(&self.window);
        let weak = Rc::downgrade(self);
        popover.connect_closed(move |popover| {
            let (popover, weak, key, before) = (popover.clone(), weak.clone(), row.key(), before.clone());
            glib::idle_add_local_once(move || {
                popover.unparent();
                if let Some(this) = weak.upgrade() {
                    this.focus_after_menu(&key, before);
                }
            });
        });
        popover.popup();
    }

    /// A closed menu leaves keyboard focus nowhere: gives it back to the sidebar row the menu was for
    /// (which may have moved), or to what had it before. A dialog the menu opened keeps it.
    fn focus_after_menu(&self, key: &str, before: Option<gtk::Widget>) {
        let sidebar = self.sidebar.upcast_ref::<gtk::Widget>();
        if gtk::prelude::RootExt::focus(&self.window).is_some_and(|focus| &focus != sidebar) {
            return;
        }
        match before {
            Some(widget) if &widget != sidebar && !widget.is_ancestor(sidebar) && widget.root().is_some() => {
                widget.grab_focus();
            }
            _ => {
                let item = self.rows.borrow().iter().find(|(row, _)| row.key() == key).map(|(_, widgets)| widgets.item.clone());
                if let Some(item) = item {
                    item.grab_focus();
                }
            }
        }
    }

    /// Makes the widgets match `state`. `page` returns the page widget of a pane.
    pub fn apply(self: &Rc<Self>, state: &WindowState, extras: &Extras, page: &dyn Fn(Id) -> Option<gtk::Widget>) {
        self.syncing.set(true);
        *self.extras.borrow_mut() = extras.clone();
        self.window.set_title(Some(&state.title));
        self.searching.set(state.searching);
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
        let header = &self.header;
        match (&state.selected, &state.header) {
            (Some(path), Some((branch, full))) if self.notebooks.borrow().contains_key(path) => {
                self.stack.set_visible_child_name(path);
                header.root.set_label(state.breadcrumb.as_deref().unwrap_or(""));
                header.branch.set_label(branch);
                header.path.set_label(&abbreviate_home(full, &extras.home));
                header.path.set_tooltip_text(Some(full));
                header.crumbs.set_visible(true);
                header.switcher.set_visible(true);
                header.open.set_visible(true);
            }
            _ => {
                self.stack.set_visible_child_name("empty");
                header.crumbs.set_visible(false);
                header.switcher.set_visible(false);
                header.open.set_visible(false);
                self.content.set_visible_child_name("terminals");
            }
        }
        header.changes.set_visible(!state.toolbar.folder);
        header.changes_count.set_label(&state.changes.to_string());
        header.changes_count.set_visible(state.changes > 0);
        header.changes.update_property(&[gtk::accessible::Property::Description(&change_count_label(state.changes))]);
        let showing = if extras.changes_visible && !state.toolbar.folder { &header.changes } else { &header.terminal };
        if !showing.is_active() {
            showing.set_active(true);
        }
        header.attention.set_visible(state.attention > 0);
        header.attention_label.set_label(&format!("{} need attention", state.attention));
        header.attention.update_property(&[gtk::accessible::Property::Label(&format!("{} need attention, go to the next", state.attention))]);
        if let Some(tier) = extras.tier {
            let efficient = tier == Tier::Efficient;
            header.performance_icon.set_icon_name(Some(if efficient { "power-profile-power-saver-symbolic" } else { "power-profile-performance-symbolic" }));
            header.performance_label.set_label(tier.short_label());
            header.performance.update_property(&[gtk::accessible::Property::Label(&tier.accessible_label())]);
            header.performance_note.set_label(&extras.triggers.join(", "));
            header.performance_note.set_visible(!extras.triggers.is_empty());
        }
        self.apply_toolbar(state, extras);
        let key = format!(
            "{}|{}|{}|{}|{}|{}",
            header.root.label(),
            header.branch.label(),
            header.path.label(),
            state.attention,
            self.extras.borrow().open_title,
            header.performance_label.label()
        );
        if self.header_key.replace(key.clone()) != key {
            self.fit_header();
        }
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
        if let Some(notebook) = state.selected.as_ref().and_then(|path| self.notebooks.borrow().get(path).map(|n| n.script_buttons.clone())) {
            notebook.set_visible(toolbar.script_tab);
        }
        // The label itself is set by `fit_header` (it may shorten to "Open").
        if let Some(button) = self.header.open.first_child() {
            button.update_property(&[gtk::accessible::Property::Label(&extras.open_title)]);
        }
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

    /// Drops optional header labels, least useful first, until the header fits its width: the path
    /// chip, the attention shortcut, the palette shortcut, the performance label, then "Open in X"
    /// becomes "Open". The breadcrumb counts at most 160 px (it shortens itself beyond that).
    fn fit_header(&self) {
        let header = &self.header;
        // Dropped in order as the header narrows; then "Open in X" becomes "Open", and last the repository crumb goes.
        let optional: [gtk::Widget; 4] = [
            header.path.clone().upcast(),
            header.attention_keys.clone().upcast(),
            header.palette_keys.clone().upcast(),
            header.performance_label.clone().upcast(),
        ];
        let levels = optional.len() + 3;
        let open_title = self.extras.borrow().open_title.clone();
        let apply = |level: usize| {
            for (index, widget) in optional.iter().enumerate() {
                widget.set_visible(index >= level);
            }
            header.repo.set_visible(level < levels - 1);
            let open = if level > optional.len() { "Open" } else { open_title.as_str() };
            if header.open_label.label() != open {
                header.open_label.set_label(open);
            }
        };
        let width_at = |level: usize| {
            apply(level);
            let (_, natural, _, _) = self.main_header.measure(gtk::Orientation::Horizontal, -1);
            let (_, crumbs, _, _) = header.crumbs.measure(gtk::Orientation::Horizontal, -1);
            natural - crumbs + crumbs.min(160)
        };
        let available = self.main_header.width();
        if available > 0 {
            apply(crate::fit::level_for(available, levels, width_at));
        }
    }

    /// The tools beside a worktree's tabs: new tab, splits, Scripts, and Stop / Restart for a script tab.
    fn tab_tools(&self) -> (gtk::Box, gtk::Box) {
        let new_tab = icon_button("tab-new-symbolic", "win.new-tab", "New terminal tab (Ctrl+Shift+T)", "New terminal tab");
        let split_right = icon_button("view-dual-symbolic", "win.split-right", "Split left / right (Ctrl+Shift+D)", "Split left / right");
        let split_down =
            gtk::Button::builder().child(&rotated_split_icon()).action_name("win.split-down").tooltip_text("Split top / bottom (Ctrl+Shift+E)").build();
        split_down.update_property(&[gtk::accessible::Property::Label("Split top / bottom")]);
        let scripts = gtk::MenuButton::builder().label("Scripts").menu_model(&self.scripts_menu).tooltip_text("Run a saved script in this worktree").build();
        scripts.set_has_frame(false);
        let stop = gtk::Button::with_label("Stop");
        stop.set_action_name(Some("win.stop-script"));
        stop.set_tooltip_text(Some("End this script tab's processes"));
        let restart = gtk::Button::with_label("Restart");
        restart.set_action_name(Some("win.restart-script"));
        restart.set_tooltip_text(Some("Run the saved command again"));
        let script_buttons = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        script_buttons.append(&stop);
        script_buttons.append(&restart);
        script_buttons.set_visible(false);
        let tools = gtk::Box::new(gtk::Orientation::Horizontal, 2);
        tools.add_css_class("grove-tab-tools");
        tools.set_valign(gtk::Align::Center);
        for button in [&new_tab, &split_right, &split_down] {
            button.add_css_class("grove-icon");
            tools.append(button);
        }
        tools.append(&scripts);
        tools.append(&script_buttons);
        (tools, script_buttons)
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
            // Structure changed: rebuild, then give keyboard focus back to the same row (a moved one, say).
            // Otherwise labels are updated in place to keep focus.
            let focused = gtk::prelude::RootExt::focus(&self.window).filter(|focus| focus.is_ancestor(&self.sidebar)).and_then(|_| self.sidebar.focus_child());
            let focused = focused.and_then(|child| rows.iter().find(|(_, widgets)| widgets.item == child).map(|(row, _)| row.key()));
            self.drop_line.take();
            self.sidebar.remove_all();
            rows.clear();
            for row in desired {
                let widgets = row_widgets(row);
                self.sidebar.append(&widgets.item);
                rows.push((SidebarRow::Empty { text: String::new() }, widgets));
            }
            if let Some(place) = focused.and_then(|key| desired.iter().position(|row| row.key() == key)) {
                rows[place].1.item.grab_focus();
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
            widget.add_css_class("grove-tabs");
            let (tools, script_buttons) = self.tab_tools();
            widget.set_action_widget(&tools, gtk::PackType::End);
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
            self.notebooks.borrow_mut().insert(path.to_string(), Notebook { widget, pages: Vec::new(), tabs: BTreeMap::new(), script_buttons });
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
                    let (label_box, label, dot) = tab_label(path, tab);
                    notebook.widget.append_page(&container, Some(&label_box));
                    notebook.pages.push(id);
                    notebook.tabs.insert(id, TabPage { container, layout: None, label, dot, status: None });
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
            if page_state.status != Some(tab.status) {
                page_state.status = Some(tab.status);
                apply_tab_status(&page_state.dot, tab.status);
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

/// The tab's status dot: its colour, its accessible name, and the failed outline on the tab itself.
fn apply_tab_status(dot: &gtk::Box, status: WorktreeStatus) {
    replace_classes(dot, &[status.css_class()], "status-");
    dot.set_tooltip_text(Some(status.label()));
    dot.update_property(&[gtk::accessible::Property::Label(status.label())]);
    // The label box sits in the notebook's tab node once the page is added.
    if let Some(tab) = dot.parent().and_then(|content| content.parent()) {
        set_class(&tab, "failed", status == WorktreeStatus::Failed);
    }
}

fn tab_label(path: &str, tab: &TabView) -> (gtk::Box, gtk::Label, gtk::Box) {
    let target = (path.to_string(), tab.id.upper()).to_variant();
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let dot = gtk::Box::builder().valign(gtk::Align::Center).accessible_role(gtk::AccessibleRole::Img).build();
    dot.add_css_class("grove-dot");
    content.append(&dot);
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
    (content, label, dot)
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
const EMPTY_STATE_TEXT: &str = "Add a Git repository to run coding agents in parallel worktrees.";
const EMPTY_STATE_NOTE: &str = "Each worktree gets its own branch, checkout and terminals. Terminals keep running in tmux after you quit, unless the notice above a terminal says tmux is off.";

/// A button with a label and its shortcut in a key chip.
fn shortcut_button(label: &str, keys: Option<&str>, action: &str, primary: bool) -> gtk::Button {
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    content.append(&gtk::Label::new(Some(label)));
    if let Some(keys) = keys {
        content.append(&key_chip(keys));
    }
    let button = gtk::Button::builder().child(&content).action_name(action).build();
    button.update_property(&[gtk::accessible::Property::Label(label)]);
    if primary {
        button.add_css_class("suggested-action");
    }
    button.add_css_class("grove-empty-button");
    button
}

/// The first-launch screen: no repositories yet.
fn empty_state() -> gtk::Box {
    let content = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(12).valign(gtk::Align::Center).halign(gtk::Align::Center).build();
    content.set_size_request(420, -1);
    let icon = gtk::Image::builder().icon_name("folder-open-symbolic").pixel_size(32).halign(gtk::Align::Center).build();
    icon.add_css_class("grove-empty-icon");
    let title = gtk::Label::builder().label("No repositories open").build();
    title.add_css_class("grove-empty-title");
    let text = gtk::Label::builder().label(EMPTY_STATE_TEXT).justify(gtk::Justification::Center).wrap(true).build();
    text.add_css_class("grove-quiet");
    let add = shortcut_button("Add a repository", Some("Ctrl+Shift+O"), "win.add-repository", true);
    let clone = shortcut_button("Clone a repository…", None, "win.clone-repository", false);
    let buttons = gtk::Box::builder().spacing(8).halign(gtk::Align::Center).margin_top(8).build();
    buttons.append(&add);
    buttons.append(&clone);
    let note = gtk::Label::builder().label(EMPTY_STATE_NOTE).justify(gtk::Justification::Center).wrap(true).max_width_chars(60).margin_top(16).build();
    note.add_css_class("grove-body-sm");
    note.add_css_class("grove-quiet");
    content.append(&icon);
    content.append(&title);
    content.append(&text);
    content.append(&buttons);
    content.append(&note);
    content
}

/// A modal list of every shortcut (menu "Keyboard Shortcuts", Ctrl+?).
pub fn show_shortcuts(parent: &gtk::Window) {
    crate::dialogs::shortcuts(parent, crate::SHORTCUTS);
}

#[cfg(test)]
mod tests {
    use super::{EMPTY_STATE_NOTE, EMPTY_STATE_TEXT};

    #[test]
    fn the_empty_state_does_not_promise_tmux_unconditionally() {
        assert!(!EMPTY_STATE_NOTE.contains("keep running in tmux after you quit."));
        assert!(EMPTY_STATE_NOTE.contains("notice above a terminal"));
        assert!(EMPTY_STATE_TEXT.contains("Git repository"));
    }
}
