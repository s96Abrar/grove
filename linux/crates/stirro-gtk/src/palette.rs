//! The command palette (Ctrl+Shift+P): every command, worktree and script,
//! filtered by stirro-core's subsequence match. Up/Down/Home/End move, Return
//! runs, Escape clears the query or closes. Running an item activates its
//! window action, so the palette itself changes nothing. The layout follows
//! the macOS PaletteView: a search row, "Worktrees & actions" with an icon,
//! a path under each worktree and its shortcut, and a footer of key hints.
use gtk::glib;
use gtk::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use stirro_core::palette::{matches, moved, Move};

#[derive(Clone, Debug)]
pub struct Item {
    pub name: String,
    pub shortcut: Option<&'static str>,
    pub action: String,
    pub target: Option<glib::Variant>,
    pub icon: String,
    /// A worktree's path, with ~ for the home folder.
    pub subtitle: Option<String>,
    /// A worktree waiting for input: a "?" chip instead of the icon.
    pub waiting: bool,
}

impl Item {
    pub fn new(name: &str, shortcut: Option<&'static str>, action: &str) -> Item {
        Item { name: name.to_string(), shortcut, action: action.to_string(), target: None, icon: icon_for(action).to_string(), subtitle: None, waiting: false }
    }

    pub fn with_target(name: String, action: &str, target: glib::Variant) -> Item {
        Item { name, shortcut: None, action: action.to_string(), target: Some(target), icon: icon_for(action).to_string(), subtitle: None, waiting: false }
    }
}

/// A symbolic icon for each command (the Mac's SF Symbols, from the icon theme).
fn icon_for(action: &str) -> &'static str {
    match action.trim_start_matches("win.") {
        "new-tab" => "tab-new-symbolic",
        "new-worktree" => "list-add-symbolic",
        "add-repository" => "folder-new-symbolic",
        "clone-repository" => "folder-download-symbolic",
        "run-primary-script" | "run-script" => "media-playback-start-symbolic",
        "stop-primary-script" => "media-playback-stop-symbolic",
        "refresh" => "view-refresh-symbolic",
        "next-attention" => "go-next-symbolic",
        "copy-path" | "copy-branch" => "edit-copy-symbolic",
        "split-right" | "split-down" => "view-dual-symbolic",
        "close-tab" => "window-close-symbolic",
        "find" => "edit-find-symbolic",
        "toggle-changes" => "document-edit-symbolic",
        "toggle-files" => "folder-symbolic",
        "open-in" | "import-scripts" => "document-open-symbolic",
        "rename-branch" => "document-edit-symbolic",
        "pin-worktree" => "view-pin-symbolic",
        "archive-worktree" => "folder-symbolic",
        "remove-worktree" => "user-trash-symbolic",
        "settings" => "preferences-system-symbolic",
        "shortcuts" => "input-keyboard-symbolic",
        "select-path" => "go-jump-symbolic",
        _ => "system-run-symbolic",
    }
}

struct Palette {
    window: gtk::Window,
    parent: gtk::ApplicationWindow,
    entry: gtk::SearchEntry,
    list: gtk::ListBox,
    empty: gtk::Label,
    items: Vec<Item>,
    shown: RefCell<Vec<usize>>,
    selection: Cell<usize>,
}

impl Palette {
    fn filter(&self) {
        let query = self.entry.text().to_string();
        let shown: Vec<usize> = (0..self.items.len()).filter(|index| matches(&query, &self.items[*index].name)).collect();
        self.list.remove_all();
        for index in &shown {
            self.list.append(&row(&self.items[*index]));
        }
        self.empty.set_visible(shown.is_empty());
        *self.shown.borrow_mut() = shown;
        self.select(0);
    }

    fn select(&self, index: usize) {
        self.selection.set(index);
        if let Some(row) = self.list.row_at_index(index as i32) {
            self.list.select_row(Some(&row));
            // Keep the highlighted row in view while moving past the edge.
            if let Some(adjustment) = self.list.adjustment() {
                if let Some(bounds) = row.compute_bounds(&self.list) {
                    let (top, height) = (f64::from(bounds.y()), f64::from(bounds.height()));
                    if top < adjustment.value() {
                        adjustment.set_value(top);
                    } else if top + height > adjustment.value() + adjustment.page_size() {
                        adjustment.set_value(top + height - adjustment.page_size());
                    }
                }
            }
        } else {
            self.list.unselect_all();
        }
    }

    fn run(&self, position: usize) {
        let Some(index) = self.shown.borrow().get(position).copied() else { return };
        let item = self.items[index].clone();
        self.window.close();
        let parent = self.parent.clone();
        glib::idle_add_local_once(move || {
            let _ = WidgetExt::activate_action(&parent, &item.action, item.target.as_ref());
        });
    }
}

/// One palette row: the icon (or a "?" chip for a waiting worktree), the name with the path under
/// it, and the shortcut in a key chip.
fn row(item: &Item) -> gtk::ListBoxRow {
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    let lead: gtk::Widget = if item.waiting {
        let chip = gtk::Label::new(Some("?"));
        chip.add_css_class("stirro-chip");
        chip.add_css_class("attention");
        chip.upcast()
    } else {
        let icon = gtk::Image::from_icon_name(&item.icon);
        icon.add_css_class("stirro-quiet");
        icon.upcast()
    };
    lead.set_size_request(20, -1);
    lead.set_valign(gtk::Align::Center);
    content.append(&lead);
    let text = gtk::Box::new(gtk::Orientation::Vertical, 2);
    text.set_hexpand(true);
    let name = gtk::Label::builder().label(&item.name).xalign(0.0).ellipsize(gtk::pango::EllipsizeMode::End).build();
    name.add_css_class("stirro-label");
    text.append(&name);
    if let Some(subtitle) = &item.subtitle {
        let path = gtk::Label::builder().label(subtitle).xalign(0.0).ellipsize(gtk::pango::EllipsizeMode::Middle).build();
        path.add_css_class("stirro-mono-sm");
        path.add_css_class("stirro-quiet");
        text.append(&path);
    }
    content.append(&text);
    if let Some(shortcut) = item.shortcut {
        let keys = crate::window::key_chip(shortcut);
        keys.set_valign(gtk::Align::Center);
        content.append(&keys);
    }
    let row = gtk::ListBoxRow::builder().child(&content).build();
    let mut label = item.name.clone();
    if item.waiting {
        label.push_str(", Awaiting input");
    }
    row.update_property(&[gtk::accessible::Property::Label(&label)]);
    row
}

/// Opens the palette over `parent` with `items`.
pub fn open(parent: &gtk::ApplicationWindow, items: Vec<Item>) {
    let window = gtk::Window::builder().transient_for(parent).modal(true).title("Command palette").default_width(576).default_height(440).build();
    window.add_css_class("stirro-palette");
    window.set_titlebar(Some(&gtk::Box::builder().visible(false).build()));
    let entry = gtk::SearchEntry::builder().placeholder_text("Where do you want to go?").hexpand(true).build();
    entry.update_property(&[gtk::accessible::Property::Label("Search commands")]);
    let search = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    search.add_css_class("stirro-palette-search");
    search.append(&entry);
    search.append(&crate::window::key_chip("Esc"));
    let section = gtk::Label::builder().label("WORKTREES & ACTIONS").xalign(0.0).build();
    section.add_css_class("stirro-label-sm");
    section.add_css_class("stirro-quiet");
    section.add_css_class("stirro-palette-section");
    let list = gtk::ListBox::new();
    list.set_selection_mode(gtk::SelectionMode::Single);
    list.update_property(&[gtk::accessible::Property::Label("Commands")]);
    let empty = gtk::Label::builder().label("No matching worktree or action.").visible(false).margin_top(24).build();
    empty.add_css_class("stirro-quiet");
    let results = gtk::Box::new(gtk::Orientation::Vertical, 0);
    results.append(&list);
    results.append(&empty);
    let scroller = gtk::ScrolledWindow::builder().child(&results).vexpand(true).hscrollbar_policy(gtk::PolicyType::Never).build();
    let hints = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    hints.add_css_class("stirro-palette-footer");
    for (text, xalign, expand) in [("↑↓ Navigate · Home/End · Return Open", 0.0, true), ("Esc clear or close", 1.0, false)] {
        let label = gtk::Label::builder().label(text).xalign(xalign).hexpand(expand).build();
        label.add_css_class("stirro-mono-sm");
        label.add_css_class("stirro-quiet");
        hints.append(&label);
    }
    let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
    content.append(&gtk::WindowHandle::builder().child(&search).build());
    content.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
    content.append(&section);
    content.append(&scroller);
    content.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
    content.append(&hints);
    window.set_child(Some(&content));
    let palette = Rc::new(Palette {
        window: window.clone(),
        parent: parent.clone(),
        entry: entry.clone(),
        list: list.clone(),
        empty,
        items,
        shown: RefCell::new(Vec::new()),
        selection: Cell::new(0),
    });
    palette.filter();
    let weak = Rc::downgrade(&palette);
    entry.connect_search_changed(move |_| {
        if let Some(palette) = weak.upgrade() {
            palette.filter();
        }
    });
    let weak = Rc::downgrade(&palette);
    list.connect_row_activated(move |_, row| {
        if let Some(palette) = weak.upgrade() {
            palette.run(row.index() as usize);
        }
    });
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    let weak = Rc::downgrade(&palette);
    keys.connect_key_pressed(move |_, key, _, modifiers| {
        let Some(palette) = weak.upgrade() else { return glib::Propagation::Proceed };
        if modifiers.intersects(gtk::gdk::ModifierType::CONTROL_MASK | gtk::gdk::ModifierType::ALT_MASK) {
            return glib::Propagation::Proceed;
        }
        let count = palette.shown.borrow().len();
        let step = match key {
            gtk::gdk::Key::Down => Some(Move::Down),
            gtk::gdk::Key::Up => Some(Move::Up),
            gtk::gdk::Key::Home if palette.entry.text().is_empty() || palette.list.has_focus() => Some(Move::Home),
            gtk::gdk::Key::End if palette.entry.text().is_empty() || palette.list.has_focus() => Some(Move::End),
            gtk::gdk::Key::Page_Down => Some(Move::End),
            gtk::gdk::Key::Page_Up => Some(Move::Home),
            _ => None,
        };
        if let Some(step) = step {
            palette.select(moved(palette.selection.get(), count, step));
            return glib::Propagation::Stop;
        }
        match key {
            gtk::gdk::Key::Return | gtk::gdk::Key::KP_Enter => {
                palette.run(palette.selection.get());
                glib::Propagation::Stop
            }
            gtk::gdk::Key::Escape => {
                if palette.entry.text().is_empty() {
                    palette.window.close();
                } else {
                    palette.entry.set_text("");
                }
                glib::Propagation::Stop
            }
            _ => glib::Propagation::Proceed,
        }
    });
    window.add_controller(keys);
    // The palette lives as long as its window; the handlers above hold it only weakly.
    let keep = RefCell::new(Some(palette));
    window.connect_destroy(move |_| {
        keep.borrow_mut().take();
    });
    window.present();
    entry.grab_focus();
}
