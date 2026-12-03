//! The file browser beside the terminals: the selected worktree's folders
//! with Git status markers. Opening a file that can run code asks first
//! (win.open-file); folders open in place.
use grove_core::files::{self, Entry, StatusIndex};
use gtk::gio;
use gtk::glib;
use gtk::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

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
        let up = gtk::Button::from_icon_name("go-up-symbolic");
        up.set_has_frame(false);
        up.set_tooltip_text(Some("Parent folder"));
        up.update_property(&[gtk::accessible::Property::Label("Parent folder")]);
        let title = gtk::Label::builder().xalign(0.0).hexpand(true).ellipsize(gtk::pango::EllipsizeMode::Middle).build();
        title.add_css_class("caption-heading");
        let reload = gtk::Button::from_icon_name("view-refresh-symbolic");
        reload.set_has_frame(false);
        reload.set_tooltip_text(Some("Reload files"));
        reload.update_property(&[gtk::accessible::Property::Label("Reload files")]);
        let header = gtk::Box::builder().spacing(4).margin_start(6).margin_end(6).margin_top(6).margin_bottom(6).build();
        header.append(&up);
        header.append(&title);
        header.append(&reload);
        let list = gtk::ListBox::new();
        list.add_css_class("navigation-sidebar");
        list.update_property(&[gtk::accessible::Property::Label("Files")]);
        let scroller = gtk::ScrolledWindow::builder().child(&list).vexpand(true).hscrollbar_policy(gtk::PolicyType::Never).build();
        let message = gtk::Label::builder().wrap(true).xalign(0.0).margin_start(8).margin_end(8).margin_bottom(8).visible(false).build();
        message.add_css_class("dim-label");
        let widget = gtk::Box::new(gtk::Orientation::Vertical, 0);
        widget.set_size_request(240, -1);
        widget.append(&header);
        widget.append(&scroller);
        widget.append(&message);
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
        self.up.set_sensitive(directory != root);
        self.title.set_label(&std::path::Path::new(&directory).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or(directory.clone()));
        match files::list(&directory) {
            Ok(entries) => {
                self.message.set_visible(entries.is_empty());
                self.message.set_label("No visible files in this folder.");
                *self.entries.borrow_mut() = entries;
            }
            Err(error) => {
                self.message.set_visible(true);
                self.message.set_label(&grove_core::workspace::explain(&error));
                self.entries.borrow_mut().clear();
            }
        }
        self.render();
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let scan = root.clone();
            let Ok(index) = gio::spawn_blocking(move || grove_core::git::status_index(&scan)).await else { return };
            let Some(browser) = weak.upgrade() else { return };
            if *browser.root.borrow() == root && *browser.index.borrow() != index {
                *browser.index.borrow_mut() = index;
                browser.render();
            }
        });
    }

    fn render(&self) {
        self.list.remove_all();
        let root = self.root.borrow().clone();
        let index = self.index.borrow();
        for entry in self.entries.borrow().iter() {
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
            row.append(&gtk::Image::from_icon_name(if entry.directory { "folder-symbolic" } else { "text-x-generic-symbolic" }));
            let name = gtk::Label::builder().label(&entry.name).xalign(0.0).hexpand(true).ellipsize(gtk::pango::EllipsizeMode::Middle).build();
            row.append(&name);
            let mut accessible = entry.name.clone();
            if let Some((symbol, description)) = index.marker_for(&entry.path, &root) {
                let marker = gtk::Label::new(None);
                marker.set_markup(&format!("<span foreground=\"{}\"><b>{}</b></span>", files::marker_colour(symbol), glib::markup_escape_text(symbol)));
                marker.set_tooltip_text(Some(description));
                row.append(&marker);
                accessible = format!("{accessible}, {description}");
            }
            let item = gtk::ListBoxRow::builder().child(&row).build();
            item.update_property(&[gtk::accessible::Property::Label(&accessible)]);
            self.list.append(&item);
        }
    }
}
