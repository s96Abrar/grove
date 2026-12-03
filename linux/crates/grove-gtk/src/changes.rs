//! The Changes view: `git status --short` and the diff against HEAD, per file,
//! unified or side by side. Parsing is grove-core's `diff` (shared fixtures);
//! this only draws it. Rebuilt only when the text or the layout changes.
use grove_core::diff::{self, DiffFile, DiffLine, LineKind};
use gtk::prelude::*;
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;

/// Lines drawn at most; a larger diff is cut with a note (open it with git diff in a terminal).
const MAX_LINES: usize = 20_000;

pub struct ChangesView {
    pub widget: gtk::Box,
    status: gtk::Label,
    split: gtk::ToggleButton,
    files: gtk::Box,
    shown: RefCell<Option<(String, String, bool)>>,
    collapsed: RefCell<BTreeSet<String>>,
}

impl ChangesView {
    pub fn new() -> Rc<ChangesView> {
        let status = gtk::Label::builder().xalign(0.0).hexpand(true).wrap(true).lines(3).ellipsize(gtk::pango::EllipsizeMode::End).build();
        status.add_css_class("monospace");
        status.add_css_class("dim-label");
        let unified = gtk::ToggleButton::with_label("Unified");
        let split = gtk::ToggleButton::with_label("Split");
        split.set_group(Some(&unified));
        unified.set_active(true);
        let layout = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        layout.add_css_class("linked");
        layout.append(&unified);
        layout.append(&split);
        layout.update_property(&[gtk::accessible::Property::Label("Diff layout")]);
        let refresh = gtk::Button::with_label("Refresh");
        refresh.set_action_name(Some("win.refresh"));
        let header = gtk::Box::builder().spacing(8).margin_start(16).margin_end(16).margin_top(8).margin_bottom(8).build();
        header.append(&status);
        header.append(&layout);
        header.append(&refresh);
        let files =
            gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(14).margin_start(16).margin_end(16).margin_top(8).margin_bottom(16).build();
        let scroller = gtk::ScrolledWindow::builder().child(&files).vexpand(true).hexpand(true).build();
        let widget = gtk::Box::new(gtk::Orientation::Vertical, 0);
        widget.append(&header);
        widget.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        widget.append(&scroller);
        let view = Rc::new(ChangesView { widget, status, split, files, shown: RefCell::new(None), collapsed: RefCell::new(BTreeSet::new()) });
        let weak = Rc::downgrade(&view);
        view.split.connect_toggled(move |_| {
            if let Some(view) = weak.upgrade() {
                let shown = view.shown.borrow().clone();
                if let Some((status, diff, _)) = shown {
                    view.show(&status, &diff);
                }
            }
        });
        view
    }

    /// Draws `status` and `diff` unless they are what is already shown.
    pub fn show(self: &Rc<Self>, status: &str, diff: &str) {
        let split = self.split.is_active();
        let key = (status.to_string(), diff.to_string(), split);
        if self.shown.borrow().as_ref() == Some(&key) {
            return;
        }
        *self.shown.borrow_mut() = Some(key);
        self.status.set_label(if status.trim().is_empty() { "Working tree is clean." } else { status.trim_end() });
        while let Some(child) = self.files.first_child() {
            self.files.remove(&child);
        }
        let files = diff::parse(diff);
        if files.is_empty() {
            let text =
                if diff.trim().is_empty() { "No tracked changes. Untracked files appear above; add them with Git to include them in the diff." } else { diff };
            let label = gtk::Label::builder().label(text).xalign(0.0).wrap(true).selectable(true).build();
            label.add_css_class("monospace");
            self.files.append(&label);
            return;
        }
        let mut budget = MAX_LINES;
        for file in &files {
            if budget == 0 {
                let rest = gtk::Label::builder().label("The diff is too long to show in full. Run git diff in a terminal to see the rest.").xalign(0.0).build();
                rest.add_css_class("dim-label");
                self.files.append(&rest);
                break;
            }
            self.files.append(&self.file_section(file, split, &mut budget));
        }
    }

    fn file_section(self: &Rc<Self>, file: &DiffFile, split: bool, budget: &mut usize) -> gtk::Expander {
        let title = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        for (flag, show, class) in [
            ("NEW", file.new_file, "success"),
            ("DELETED", file.deleted_file, "error"),
            ("RENAMED", file.renamed, "warning"),
            ("BINARY", file.binary, "dim-label"),
        ] {
            if show {
                let label = gtk::Label::new(Some(flag));
                label.add_css_class("caption-heading");
                label.add_css_class(class);
                title.append(&label);
            }
        }
        let name = gtk::Label::builder().label(file.title()).xalign(0.0).hexpand(true).ellipsize(gtk::pango::EllipsizeMode::Middle).build();
        name.add_css_class("monospace");
        title.append(&name);
        let counts = gtk::Label::new(None);
        counts.set_markup(&format!("<span foreground=\"#7bd88f\">+{}</span> <span foreground=\"#f06060\">−{}</span>", file.additions, file.deletions));
        title.append(&counts);
        let expander = gtk::Expander::builder().label_widget(&title).expanded(!self.collapsed.borrow().contains(&file.path)).build();
        expander.update_property(&[gtk::accessible::Property::Label(&format!(
            "File {}, {} additions, {} deletions",
            file.title(),
            file.additions,
            file.deletions
        ))]);
        let weak = Rc::downgrade(self);
        let path = file.path.clone();
        expander.connect_expanded_notify(move |expander| {
            if let Some(view) = weak.upgrade() {
                if expander.is_expanded() {
                    view.collapsed.borrow_mut().remove(&path);
                } else {
                    view.collapsed.borrow_mut().insert(path.clone());
                }
            }
        });
        let body: gtk::Widget = if file.binary {
            dim("Binary file not shown.").upcast()
        } else if file.hunks.is_empty() {
            dim(&if file.metadata.is_empty() { "No text changes.".to_string() } else { file.metadata.join("\n") }).upcast()
        } else if split {
            split_body(file, budget)
        } else {
            unified_body(file, budget)
        };
        let frame = gtk::Frame::builder().child(&body).margin_top(4).build();
        expander.set_child(Some(&frame));
        expander
    }
}

fn dim(text: &str) -> gtk::Label {
    let label = gtk::Label::builder().label(text).xalign(0.0).margin_start(8).margin_top(6).margin_bottom(6).build();
    label.add_css_class("dim-label");
    label.add_css_class("monospace");
    label
}

fn text_view() -> (gtk::TextView, gtk::TextBuffer) {
    let buffer = gtk::TextBuffer::new(None);
    let table = buffer.tag_table();
    for (name, background, foreground) in [
        ("addition", Some("rgba(123,216,143,0.28)"), Some("#9be8a8")),
        ("deletion", Some("rgba(240,96,96,0.28)"), Some("#ff9c9c")),
        ("hunk", Some("rgba(90,169,230,0.12)"), Some("#5aa9e6")),
        ("meta", None, Some("#999999")),
        ("empty", Some("rgba(128,128,128,0.06)"), None),
        ("number", None, Some("#888888")),
    ] {
        let tag = gtk::TextTag::new(Some(name));
        if let Some(background) = background {
            tag.set_paragraph_background(Some(background));
        }
        if let Some(foreground) = foreground {
            tag.set_foreground(Some(foreground));
        }
        table.add(&tag);
    }
    let view = gtk::TextView::builder().buffer(&buffer).editable(false).cursor_visible(false).monospace(true).wrap_mode(gtk::WrapMode::None).build();
    (view, buffer)
}

fn kind_tag(kind: LineKind) -> Option<&'static str> {
    match kind {
        LineKind::Addition => Some("addition"),
        LineKind::Deletion => Some("deletion"),
        LineKind::HunkHeader => Some("hunk"),
        LineKind::Meta => Some("meta"),
        LineKind::Context => None,
    }
}

fn prefix(kind: LineKind) -> &'static str {
    match kind {
        LineKind::Addition => "+ ",
        LineKind::Deletion => "- ",
        LineKind::Context => "  ",
        LineKind::HunkHeader | LineKind::Meta => "",
    }
}

fn number(value: Option<usize>) -> String {
    value.map(|n| n.to_string()).unwrap_or_default()
}

fn append(buffer: &gtk::TextBuffer, numbers: &str, text: &str, tag: Option<&str>) {
    let mut end = buffer.end_iter();
    buffer.insert_with_tags_by_name(&mut end, numbers, &["number"]);
    let mut end = buffer.end_iter();
    match tag {
        Some(tag) => buffer.insert_with_tags_by_name(&mut end, &format!("{text}\n"), &[tag]),
        None => buffer.insert(&mut end, &format!("{text}\n")),
    }
}

fn scroll(child: &impl IsA<gtk::Widget>) -> gtk::ScrolledWindow {
    gtk::ScrolledWindow::builder().child(child).vscrollbar_policy(gtk::PolicyType::Never).propagate_natural_height(true).hexpand(true).build()
}

fn unified_body(file: &DiffFile, budget: &mut usize) -> gtk::Widget {
    let (view, buffer) = text_view();
    for hunk in &file.hunks {
        append(&buffer, "", &hunk.header, Some("hunk"));
        for line in &hunk.lines {
            if *budget == 0 {
                break;
            }
            *budget -= 1;
            append(
                &buffer,
                &format!("{:>5} {:>5}  ", number(line.old_number), number(line.new_number)),
                &format!("{}{}", prefix(line.kind), line.text),
                kind_tag(line.kind),
            );
        }
    }
    trim_last_newline(&buffer);
    scroll(&view).upcast()
}

fn split_cell(buffer: &gtk::TextBuffer, line: Option<&DiffLine>, old_side: bool) {
    match line {
        None => append(buffer, "      ", "", Some("empty")),
        Some(line) => {
            let value = if old_side { line.old_number } else { line.new_number };
            append(buffer, &format!("{:>5} ", number(value)), &format!("{}{}", prefix(line.kind), line.text), kind_tag(line.kind));
        }
    }
}

fn split_body(file: &DiffFile, budget: &mut usize) -> gtk::Widget {
    let (left, left_buffer) = text_view();
    let (right, right_buffer) = text_view();
    for hunk in &file.hunks {
        append(&left_buffer, "", &hunk.header, Some("hunk"));
        append(&right_buffer, "", &hunk.header, Some("hunk"));
        for row in diff::split_rows(&hunk.lines) {
            if *budget == 0 {
                break;
            }
            *budget -= 1;
            split_cell(&left_buffer, row.left.as_ref(), true);
            split_cell(&right_buffer, row.right.as_ref(), false);
        }
    }
    trim_last_newline(&left_buffer);
    trim_last_newline(&right_buffer);
    let columns = gtk::Box::builder().homogeneous(true).spacing(1).build();
    columns.append(&scroll(&left));
    columns.append(&scroll(&right));
    columns.upcast()
}

fn trim_last_newline(buffer: &gtk::TextBuffer) {
    let mut end = buffer.end_iter();
    let mut before = end;
    if before.backward_char() && before.char() == '\n' {
        buffer.delete(&mut before, &mut end);
    }
}
