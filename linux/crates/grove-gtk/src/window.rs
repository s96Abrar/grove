//! Widgets, and `apply`, which makes them match a `WindowState`. All decisions
//! (what rows, which pages, which title) are made in grove-core's `window_state`.
use grove_core::state::Id;
use grove_core::window_state::{plan_pages, same_rows, PageOp, SidebarRow, WindowState};
use gtk::gio;
use gtk::prelude::*;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

pub struct Notebook {
    pub widget: gtk::Notebook,
    pub pages: Vec<Id>,
}

/// Callbacks set by main.rs; kept in RefCells so the window holds no strong App reference.
pub type PathCallback = RefCell<Option<Box<dyn Fn(String)>>>;
pub type TabCallback = RefCell<Option<Box<dyn Fn(String, Id)>>>;

pub struct Window {
    pub window: gtk::ApplicationWindow,
    sidebar: gtk::ListBox,
    rows: RefCell<Vec<(SidebarRow, gtk::Label)>>,
    stack: gtk::Stack,
    branch: gtk::Label,
    path: gtk::Label,
    notice: gtk::Label,
    persistent_notice: gtk::Label,
    pub notebooks: RefCell<BTreeMap<String, Notebook>>,
    /// True while `apply` changes widgets, so their signals are not taken as user actions.
    syncing: Cell<bool>,
    pub on_select: PathCallback,
    pub on_switch_tab: TabCallback,
    pub on_close_tab: TabCallback,
}

fn menu() -> gio::Menu {
    let menu = gio::Menu::new();
    let workspace = gio::Menu::new();
    workspace.append(Some("Add Repository or Folder…"), Some("win.add-repository"));
    workspace.append(Some("New Worktree…"), Some("win.new-worktree"));
    workspace.append(Some("Remove Worktree…"), Some("win.remove-worktree"));
    workspace.append(Some("Remove Repository from Grove…"), Some("win.remove-repository"));
    menu.append_section(None, &workspace);
    let tabs = gio::Menu::new();
    tabs.append(Some("New Tab"), Some("win.new-tab"));
    tabs.append(Some("Close Tab"), Some("win.close-tab"));
    tabs.append(Some("Next Worktree Needing Attention"), Some("win.next-attention"));
    menu.append_section(None, &tabs);
    let view = gio::Menu::new();
    view.append(Some("Zoom In"), Some("win.zoom-in"));
    view.append(Some("Zoom Out"), Some("win.zoom-out"));
    view.append(Some("Normal Size"), Some("win.zoom-reset"));
    menu.append_section(None, &view);
    let app = gio::Menu::new();
    app.append(Some("Keyboard Shortcuts"), Some("win.shortcuts"));
    app.append(Some("Quit (terminals keep running)"), Some("app.quit"));
    menu.append_section(None, &app);
    menu
}

impl Window {
    pub fn new(application: &gtk::Application) -> Rc<Window> {
        let window = gtk::ApplicationWindow::builder().application(application).title("Grove").default_width(1100).default_height(700).build();
        let header = gtk::HeaderBar::new();
        let add = gtk::Button::from_icon_name("list-add-symbolic");
        add.set_action_name(Some("win.add-repository"));
        add.set_tooltip_text(Some("Add a repository or folder (Ctrl+Shift+O)"));
        add.update_property(&[gtk::accessible::Property::Label("Add repository or folder")]);
        let new_worktree = gtk::Button::with_label("New worktree");
        new_worktree.set_action_name(Some("win.new-worktree"));
        new_worktree.set_tooltip_text(Some("Create a branch with its own checkout (Ctrl+Shift+N)"));
        header.pack_start(&add);
        header.pack_start(&new_worktree);
        let menu_button = gtk::MenuButton::builder().icon_name("open-menu-symbolic").menu_model(&menu()).tooltip_text("Menu").build();
        menu_button.update_property(&[gtk::accessible::Property::Label("Main menu")]);
        let new_tab = gtk::Button::from_icon_name("tab-new-symbolic");
        new_tab.set_action_name(Some("win.new-tab"));
        new_tab.set_tooltip_text(Some("New terminal tab (Ctrl+Shift+T)"));
        new_tab.update_property(&[gtk::accessible::Property::Label("New terminal tab")]);
        header.pack_end(&menu_button);
        header.pack_end(&new_tab);
        window.set_titlebar(Some(&header));

        let sidebar = gtk::ListBox::new();
        sidebar.add_css_class("navigation-sidebar");
        sidebar.update_property(&[gtk::accessible::Property::Label("Repositories and worktrees")]);
        let sidebar_scroll = gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).vexpand(true).child(&sidebar).build();

        let branch = gtk::Label::builder().xalign(0.0).build();
        branch.add_css_class("heading");
        let path = gtk::Label::builder().xalign(0.0).ellipsize(gtk::pango::EllipsizeMode::Middle).selectable(true).build();
        path.add_css_class("dim-label");
        path.add_css_class("monospace");
        let heading =
            gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(2).margin_start(12).margin_end(12).margin_top(8).margin_bottom(8).build();
        heading.append(&branch);
        heading.append(&path);

        let stack = gtk::Stack::new();
        stack.set_vexpand(true);
        stack.add_named(&empty_state(), Some("empty"));

        let notice = gtk::Label::builder().visible(false).xalign(0.0).wrap(true).margin_start(12).margin_end(12).margin_top(4).margin_bottom(4).build();
        let persistent_notice =
            gtk::Label::builder().visible(false).xalign(0.0).wrap(true).margin_start(12).margin_end(12).margin_top(4).margin_bottom(4).build();
        persistent_notice.add_css_class("warning");
        let main = gtk::Box::new(gtk::Orientation::Vertical, 0);
        main.append(&heading);
        main.append(&stack);
        main.append(&notice);
        main.append(&persistent_notice);

        let paned = gtk::Paned::builder()
            .orientation(gtk::Orientation::Horizontal)
            .start_child(&sidebar_scroll)
            .end_child(&main)
            .position(260)
            .shrink_start_child(false)
            .resize_start_child(false)
            .shrink_end_child(false)
            .build();
        window.set_child(Some(&paned));

        let this = Rc::new(Window {
            window,
            sidebar,
            rows: RefCell::new(Vec::new()),
            stack,
            branch,
            path,
            notice,
            persistent_notice,
            notebooks: RefCell::new(BTreeMap::new()),
            syncing: Cell::new(false),
            on_select: RefCell::new(None),
            on_switch_tab: RefCell::new(None),
            on_close_tab: RefCell::new(None),
        });
        let weak = Rc::downgrade(&this);
        this.sidebar.connect_row_selected(move |_, row| {
            let (Some(this), Some(row)) = (weak.upgrade(), row) else { return };
            if this.syncing.get() {
                return;
            }
            let path = match this.rows.borrow().get(row.index() as usize) {
                Some((SidebarRow::Worktree { path, .. }, _)) => path.clone(),
                _ => return,
            };
            let callback = this.on_select.borrow();
            if let Some(select) = callback.as_ref() {
                select(path);
            }
        });
        this
    }

    /// Makes the widgets match `state`. `page` returns the notebook page widget of a pane.
    pub fn apply(self: &Rc<Self>, state: &WindowState, page: &dyn Fn(Id) -> Option<gtk::Widget>) {
        self.syncing.set(true);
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
            }
            _ => {
                self.stack.set_visible_child_name("empty");
                self.branch.set_label("");
                self.path.set_label("");
            }
        }
        self.notice.set_visible(state.notice.is_some());
        self.notice.set_label(state.notice.as_deref().unwrap_or(""));
        self.persistent_notice.set_visible(state.persistent_notice.is_some());
        self.persistent_notice.set_label(state.persistent_notice.as_deref().unwrap_or(""));
        self.syncing.set(false);
    }

    fn apply_sidebar(&self, desired: &[SidebarRow]) {
        let mut rows = self.rows.borrow_mut();
        let current: Vec<SidebarRow> = rows.iter().map(|(row, _)| row.clone()).collect();
        if !same_rows(&current, desired) {
            // Structure changed: rebuild. Otherwise labels are updated in place to keep focus.
            self.sidebar.remove_all();
            rows.clear();
            for row in desired {
                let label = gtk::Label::builder().xalign(0.0).margin_start(if matches!(row, SidebarRow::Worktree { .. }) { 12 } else { 0 }).build();
                let item = gtk::ListBoxRow::builder().child(&label).build();
                if let SidebarRow::Heading { .. } = row {
                    item.set_selectable(false);
                    item.set_activatable(false);
                }
                self.sidebar.append(&item);
                rows.push((SidebarRow::Heading { root: String::new(), name: String::new() }, label));
            }
        }
        for (index, row) in desired.iter().enumerate() {
            let (stored, label) = &mut rows[index];
            if stored != row {
                label.set_markup(&row.markup());
                label.set_tooltip_text(Some(&row.tooltip()));
                if let Some(item) = self.sidebar.row_at_index(index as i32) {
                    item.update_property(&[gtk::accessible::Property::Label(&row.accessible_label())]);
                }
                *stored = row.clone();
            }
            if let SidebarRow::Worktree { selected: true, .. } = row {
                let item = self.sidebar.row_at_index(index as i32);
                if self.sidebar.selected_row() != item {
                    self.sidebar.select_row(item.as_ref());
                }
            }
        }
        if !desired.iter().any(|r| matches!(r, SidebarRow::Worktree { selected: true, .. })) {
            self.sidebar.unselect_all();
        }
    }

    fn apply_notebook(
        self: &Rc<Self>,
        path: &str,
        tabs: &[grove_core::window_state::TabView],
        active: Option<usize>,
        page: &dyn Fn(Id) -> Option<gtk::Widget>,
    ) {
        if !self.notebooks.borrow().contains_key(path) {
            let widget = gtk::Notebook::builder().scrollable(true).build();
            let weak = Rc::downgrade(self);
            let owner = path.to_string();
            widget.connect_switch_page(move |_, _, index| {
                let Some(this) = weak.upgrade() else { return };
                if this.syncing.get() {
                    return;
                }
                let id = this.notebooks.borrow().get(&owner).and_then(|n| n.pages.get(index as usize).copied());
                let callback = this.on_switch_tab.borrow();
                if let (Some(id), Some(switch)) = (id, callback.as_ref()) {
                    switch(owner.clone(), id);
                }
            });
            self.stack.add_named(&widget, Some(path));
            self.notebooks.borrow_mut().insert(path.to_string(), Notebook { widget, pages: Vec::new() });
        }
        let mut notebooks = self.notebooks.borrow_mut();
        let notebook = notebooks.get_mut(path).expect("notebook");
        let desired: Vec<Id> = tabs.iter().map(|t| t.id).collect();
        for op in plan_pages(&notebook.pages, &desired) {
            match op {
                PageOp::Remove(index) => {
                    notebook.widget.remove_page(Some(index as u32));
                    notebook.pages.remove(index);
                }
                PageOp::Append(id) => {
                    let tab = tabs.iter().find(|t| t.id == id).expect("tab");
                    let Some(child) = page(tab.pane) else { continue };
                    if let Some(parent) = child.parent().and_downcast::<gtk::Notebook>() {
                        parent.detach_tab(&child);
                    }
                    notebook.widget.append_page(&child, Some(&self.tab_label(path, tab)));
                    notebook.pages.push(id);
                }
            }
        }
        if let Some(index) = active {
            if notebook.widget.current_page() != Some(index as u32) {
                notebook.widget.set_current_page(Some(index as u32));
            }
        }
    }

    fn tab_label(self: &Rc<Self>, path: &str, tab: &grove_core::window_state::TabView) -> gtk::Box {
        let label = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        label.append(&gtk::Label::new(Some(&tab.name)));
        let close = gtk::Button::from_icon_name("window-close-symbolic");
        close.set_has_frame(false);
        close.set_tooltip_text(Some("Close tab (Ctrl+Shift+W)"));
        close.update_property(&[gtk::accessible::Property::Label("Close tab")]);
        let (weak, path, id) = (Rc::downgrade(self), path.to_string(), tab.id);
        close.connect_clicked(move |_| {
            let Some(this) = weak.upgrade() else { return };
            let callback = this.on_close_tab.borrow();
            if let Some(close) = callback.as_ref() {
                close(path.clone(), id);
            }
        });
        label.append(&close);
        label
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
    let shortcuts = gtk::Label::builder()
        .label("Ctrl+Shift+O add repository · Ctrl+Shift+N new worktree · Ctrl+Shift+T new tab · Ctrl+Shift+A next waiting worktree")
        .wrap(true)
        .justify(gtk::Justification::Center)
        .build();
    shortcuts.add_css_class("dim-label");
    content.append(&title);
    content.append(&text);
    content.append(&button);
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
