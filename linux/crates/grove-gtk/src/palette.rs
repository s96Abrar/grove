//! The command palette (Ctrl+Shift+P): every command, worktree and script,
//! filtered by grove-core's subsequence match. Up/Down/Home/End move, Return
//! runs, Escape clears the query or closes. Running an item activates its
//! window action, so the palette itself changes nothing.
use grove_core::palette::{matches, moved, Move};
use gtk::glib;
use gtk::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

#[derive(Clone, Debug)]
pub struct Item {
    pub name: String,
    pub shortcut: Option<&'static str>,
    pub action: String,
    pub target: Option<glib::Variant>,
}

impl Item {
    pub fn new(name: &str, shortcut: Option<&'static str>, action: &str) -> Item {
        Item { name: name.to_string(), shortcut, action: action.to_string(), target: None }
    }

    pub fn with_target(name: String, action: &str, target: glib::Variant) -> Item {
        Item { name, shortcut: None, action: action.to_string(), target: Some(target) }
    }
}

struct Palette {
    window: gtk::Window,
    parent: gtk::ApplicationWindow,
    entry: gtk::SearchEntry,
    list: gtk::ListBox,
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
            let item = &self.items[*index];
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            row.set_margin_start(6);
            row.set_margin_end(6);
            row.append(&gtk::Label::builder().label(&item.name).xalign(0.0).hexpand(true).ellipsize(gtk::pango::EllipsizeMode::End).build());
            if let Some(shortcut) = item.shortcut {
                let keys = gtk::Label::new(Some(shortcut));
                keys.add_css_class("dim-label");
                keys.add_css_class("monospace");
                row.append(&keys);
            }
            self.list.append(&gtk::ListBoxRow::builder().child(&row).build());
        }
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

/// Opens the palette over `parent` with `items`.
pub fn open(parent: &gtk::ApplicationWindow, items: Vec<Item>) {
    let window = gtk::Window::builder().transient_for(parent).modal(true).title("Command palette").default_width(560).default_height(420).build();
    let entry = gtk::SearchEntry::builder().placeholder_text("Where do you want to go?").build();
    entry.update_property(&[gtk::accessible::Property::Label("Search commands")]);
    let list = gtk::ListBox::new();
    list.set_selection_mode(gtk::SelectionMode::Single);
    list.update_property(&[gtk::accessible::Property::Label("Commands")]);
    let scroller = gtk::ScrolledWindow::builder().child(&list).vexpand(true).hscrollbar_policy(gtk::PolicyType::Never).build();
    let hint = gtk::Label::builder().label("↑↓ navigate · Home/End · Return run · Escape clear or close").xalign(1.0).build();
    hint.add_css_class("dim-label");
    hint.add_css_class("caption");
    let content = gtk::Box::new(gtk::Orientation::Vertical, 8);
    content.set_margin_start(12);
    content.set_margin_end(12);
    content.set_margin_top(12);
    content.set_margin_bottom(12);
    content.append(&entry);
    content.append(&scroller);
    content.append(&hint);
    window.set_child(Some(&content));
    let palette = Rc::new(Palette {
        window: window.clone(),
        parent: parent.clone(),
        entry: entry.clone(),
        list: list.clone(),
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
