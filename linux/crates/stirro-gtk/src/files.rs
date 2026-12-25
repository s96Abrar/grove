//! The file browser beside the terminals: the selected worktree's folders
//! with Git status markers. Opening a file that can run code asks first
//! (win.open-file); folders open in place. Styled like the rest of the window
//! (style.rs, "File browser"): a header level with the tab bar, then 24 px rows.
use gtk::gio;
use gtk::glib;
use gtk::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;
use stirro_core::files::{self, Entry, StatusIndex};

pub struct FileBrowser {
    pub widget: gtk::Box,
    up: gtk::Button,
    title: gtk::Label,
    list: gtk::ListBox,
    message: gtk::Label,
    root: RefCell<String>,
    directory: RefCell<String>,
    entries: RefCell<Vec<Entry>>,
    index: RefCell<StatusIndex>,
}

impl FileBrowser {
    pub fn new() -> Rc<FileBrowser> {
        let up = header_button("go-up-symbolic", "Parent folder");
        // Cut at the start, so the current folder stays readable. One character wide by itself, so a
        // long path never widens the panel.
        let title = gtk::Label::builder().xalign(0.0).hexpand(true).max_width_chars(1).ellipsize(gtk::pango::EllipsizeMode::Start).build();
        title.add_css_class("stirro-label");
        let reload = header_button("view-refresh-symbolic", "Reload files");
        let header = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        header.add_css_class("stirro-files-header");
        header.append(&up);
        header.append(&title);
        header.append(&reload);
        let list = gtk::ListBox::new();
        list.update_property(&[gtk::accessible::Property::Label("Files")]);
        let scroller = gtk::ScrolledWindow::builder().child(&list).vexpand(true).hscrollbar_policy(gtk::PolicyType::Never).build();
        let message = gtk::Label::builder()
            .wrap(true)
            .wrap_mode(gtk::pango::WrapMode::WordChar)
            .justify(gtk::Justification::Center)
            .halign(gtk::Align::Center)
            .valign(gtk::Align::Center)
            .visible(false)
            .build();
        message.add_css_class("stirro-files-message");
        let body = gtk::Overlay::builder().child(&scroller).build();
        body.add_overlay(&message);
        let widget = gtk::Box::new(gtk::Orientation::Vertical, 0);
        widget.add_css_class("stirro-files");
        widget.set_size_request(240, -1);
        // The title and names expand inside the panel; the panel itself leaves the room to the terminals.
        widget.set_hexpand(false);
        widget.append(&header);
        widget.append(&body);
        let browser = Rc::new(FileBrowser {
            widget,
            up,
            title,
            list,
            message,
            root: RefCell::new(String::new()),
            directory: RefCell::new(String::new()),
            entries: RefCell::new(Vec::new()),
            index: RefCell::new(StatusIndex::default()),
        });
        let weak = Rc::downgrade(&browser);
        browser.up.connect_clicked(move |_| {
            if let Some(browser) = weak.upgrade() {
                let parent = files::parent_within(&browser.directory.borrow(), &browser.root.borrow());
                if let Some(parent) = parent {
                    *browser.directory.borrow_mut() = parent;
                    browser.reload();
                }
            }
        });
        let weak = Rc::downgrade(&browser);
        reload.connect_clicked(move |_| {
            if let Some(browser) = weak.upgrade() {
                browser.reload();
            }
        });
        let weak = Rc::downgrade(&browser);
        browser.list.connect_row_activated(move |list, row| {
            let Some(browser) = weak.upgrade() else { return };
            let entry = browser.entries.borrow().get(row.index() as usize).cloned();
            match entry {
                Some(entry) if entry.directory => {
                    *browser.directory.borrow_mut() = entry.path;
                    browser.reload();
                }
                Some(entry) => {
                    let _ = list.activate_action("win.open-file", Some(&entry.path.to_variant()));
                }
                None => {}
            }
        });
        let click = gtk::GestureClick::new();
        click.set_button(3);
        let weak = Rc::downgrade(&browser);
        click.connect_pressed(move |_, _, x, y| {
            let Some(browser) = weak.upgrade() else { return };
            let Some(row) = browser.list.row_at_y(y as i32) else { return };
            let Some(entry) = browser.entries.borrow().get(row.index() as usize).cloned() else { return };
            let menu = gio::Menu::new();
            let open = gio::MenuItem::new(Some(if entry.directory { "Open Folder" } else { "Open" }), None);
            open.set_action_and_target_value(Some(if entry.directory { "win.reveal-path" } else { "win.open-file" }), Some(&entry.path.to_variant()));
            menu.append_item(&open);
            let reveal = gio::MenuItem::new(Some("Show in File Manager"), None);
            reveal.set_action_and_target_value(Some("win.reveal-file"), Some(&entry.path.to_variant()));
            menu.append_item(&reveal);
            let popover = gtk::PopoverMenu::from_model(Some(&menu));
            popover.set_parent(&browser.list);
            popover.set_has_arrow(false);
            popover.set_pointing_to(Some(&gtk::gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
            popover.connect_closed(|popover| {
                let popover = popover.clone();
                glib::idle_add_local_once(move || popover.unparent());
            });
            popover.popup();
        });
        browser.list.add_controller(click);
        browser
    }

    /// Shows `root` (the selected worktree), starting at its top, unless it is already shown.
    pub fn set_root(self: &Rc<Self>, root: &str) {
        if *self.root.borrow() == root {
            return;
        }
        *self.root.borrow_mut() = root.to_string();
        *self.directory.borrow_mut() = root.to_string();
        self.reload();
    }

    /// Lists the current folder, then loads Git status markers on a worker thread.
    pub fn reload(self: &Rc<Self>) {
        let directory = self.directory.borrow().clone();
        if directory.is_empty() {
            return;
        }
        let root = self.root.borrow().clone();
        let was_on_up = FileBrowser::has_focus(&self.up);
        self.up.set_sensitive(directory != root);
        self.title.set_label(&files::location(&directory, &root));
        self.title.set_tooltip_text(Some(&directory));
        let (entries, message, failed) = match files::list(&directory) {
            Ok(entries) => (entries, "No visible files in this folder.".to_string(), false),
            Err(error) => (Vec::new(), stirro_core::workspace::explain(&error), true),
        };
        self.message.set_label(&message);
        self.message.set_visible(entries.is_empty());
        self.message.set_selectable(failed);
        crate::window::set_class(&self.message, "error", failed);
        *self.entries.borrow_mut() = entries;
        self.render();
        if was_on_up && directory == root {
            // Parent folder is off at the top: keyboard focus goes on to the list.
            if let Some(row) = self.list.row_at_index(0) {
                row.grab_focus();
            }
        }
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let scan = root.clone();
            let Ok(index) = gio::spawn_blocking(move || stirro_core::git::status_index(&scan)).await else { return };
            let Some(browser) = weak.upgrade() else { return };
            if *browser.root.borrow() == root && *browser.index.borrow() != index {
                *browser.index.borrow_mut() = index;
                browser.render();
            }
        });
    }

    /// What the panel shows, for the verification snapshot: location, message (when shown) and entry names.
    pub fn snapshot(&self) -> (String, Option<String>, Vec<String>) {
        let message = self.message.is_visible().then(|| self.message.label().to_string());
        (self.title.label().to_string(), message, self.entries.borrow().iter().map(|entry| entry.name.clone()).collect())
    }

    /// Whether keyboard focus is on `widget` or inside it.
    fn has_focus(widget: &impl IsA<gtk::Widget>) -> bool {
        widget.root().and_then(|root| root.focus()).is_some_and(|focus| &focus == widget.upcast_ref() || focus.is_ancestor(widget))
    }

    fn render(&self) {
        // Rebuilding drops the focused row: put keyboard focus back on the same entry, or the first one in another folder.
        let focused = FileBrowser::has_focus(&self.list).then(|| self.list.focus_child().map(|row| row.widget_name().to_string()).unwrap_or_default());
        self.list.remove_all();
        let root = self.root.borrow().clone();
        let index = self.index.borrow();
        for entry in self.entries.borrow().iter() {
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            let icon = gtk::Image::from_icon_name(if entry.directory { "folder-symbolic" } else { "text-x-generic-symbolic" });
            icon.add_css_class("stirro-quiet");
            row.append(&icon);
            let name =
                gtk::Label::builder().label(&entry.name).xalign(0.0).hexpand(true).max_width_chars(1).ellipsize(gtk::pango::EllipsizeMode::Middle).build();
            row.append(&name);
            let mut accessible = entry.name.clone();
            if let Some((symbol, description)) = index.marker_for(&entry.path, &root) {
                let marker = gtk::Label::new(None);
                marker.add_css_class("stirro-mono-sm");
                marker.set_markup(&format!("<span foreground=\"{}\"><b>{}</b></span>", files::marker_colour(symbol), glib::markup_escape_text(symbol)));
                marker.set_tooltip_text(Some(description));
                row.append(&marker);
                accessible = format!("{accessible}, {description}");
            }
            let item = gtk::ListBoxRow::builder().child(&row).name(&entry.path).build();
            item.update_property(&[gtk::accessible::Property::Label(&accessible)]);
            self.list.append(&item);
        }
        if let Some(path) = focused {
            let same = self.entries.borrow().iter().position(|entry| entry.path == path).unwrap_or(0);
            match self.list.row_at_index(same as i32) {
                Some(row) => _ = row.grab_focus(),
                // An empty folder: Parent folder is the way back.
                None => _ = self.up.grab_focus(),
            }
        }
    }
}

/// A 28 px icon button in the header.
fn header_button(icon: &str, label: &str) -> gtk::Button {
    let button = gtk::Button::from_icon_name(icon);
    button.add_css_class("stirro-icon");
    button.set_valign(gtk::Align::Center);
    button.set_tooltip_text(Some(label));
    button.update_property(&[gtk::accessible::Property::Label(label)]);
    button
}
