//! The Changes view (DiffView.swift): a 288 px file list grouped by change
//! (Modified, Added, Deleted, Renamed, then Untracked) beside the diff,
//! unified or side by side. Parsing and the row model are stirro-core's
//! (`diff`, `changes`); the diff is a `gtk::ListView` over row indices, so only
//! the rows on screen have widgets and a diff of tens of thousands of lines
//! opens at once.
use gtk::gio;
use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::rc::Rc;
use stirro_core::changes::{self, Row};
use stirro_core::diff::{self, DiffFile, DiffLine, LineKind};

/// A list model of `len` placeholder items: rows are drawn from their position.
mod model {
    use super::*;

    pub mod imp {
        use super::*;

        #[derive(Default)]
        pub struct RowModel {
            pub len: Cell<u32>,
        }

        #[glib::object_subclass]
        impl ObjectSubclass for RowModel {
            const NAME: &'static str = "StirroDiffRowModel";
            type Type = super::RowModel;
            type Interfaces = (gio::ListModel,);
        }

        impl ObjectImpl for RowModel {}

        impl ListModelImpl for RowModel {
            fn item_type(&self) -> glib::Type {
                glib::Object::static_type()
            }
            fn n_items(&self) -> u32 {
                self.len.get()
            }
            fn item(&self, position: u32) -> Option<glib::Object> {
                (position < self.len.get()).then(|| glib::Object::new::<glib::Object>())
            }
        }
    }

    glib::wrapper! {
        pub struct RowModel(ObjectSubclass<imp::RowModel>) @implements gio::ListModel;
    }

    impl RowModel {
        pub fn new() -> RowModel {
            glib::Object::new()
        }

        /// Replaces every row, so each visible one is drawn again.
        pub fn reset(&self, len: usize) {
            let old = self.imp().len.replace(len as u32);
            self.items_changed(0, old, len as u32);
        }
    }
}

use model::RowModel;

#[derive(Default)]
struct Data {
    files: Vec<DiffFile>,
    rows: Vec<Row>,
}

pub struct ChangesView {
    pub widget: gtk::Box,
    summary: gtk::Label,
    split: gtk::ToggleButton,
    side: gtk::Box,
    side_title: gtk::Label,
    side_additions: gtk::Label,
    side_deletions: gtk::Label,
    side_list: gtk::ListBox,
    /// The file index of each row of `side_list` (None: a heading or an untracked file).
    side_files: RefCell<Vec<Option<usize>>>,
    content: gtk::Stack,
    empty: gtk::Label,
    list: gtk::ListView,
    model: RowModel,
    data: RefCell<Data>,
    shown: RefCell<Option<(String, String)>>,
    /// Paths flipped from their default; see `changes::is_collapsed`.
    collapsed: RefCell<BTreeSet<String>>,
    /// The row each bound cell shows, so a jump can find its header's widget.
    cells: RefCell<Vec<(glib::WeakRef<gtk::Box>, usize)>>,
    /// Counts jumps; a jump still settling stops when a newer one starts.
    jumps: Cell<u64>,
}

impl ChangesView {
    pub fn new() -> Rc<ChangesView> {
        let summary = gtk::Label::builder().xalign(0.0).hexpand(true).ellipsize(gtk::pango::EllipsizeMode::End).build();
        summary.add_css_class("stirro-mono-sm");
        summary.add_css_class("stirro-quiet");
        let unified = gtk::ToggleButton::with_label("Unified");
        let split = gtk::ToggleButton::with_label("Split");
        split.set_group(Some(&unified));
        unified.set_active(true);
        let layout = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        layout.add_css_class("stirro-switcher");
        layout.set_valign(gtk::Align::Center);
        layout.append(&unified);
        layout.append(&split);
        layout.update_property(&[gtk::accessible::Property::Label("Diff layout")]);
        // The scope: work since the last commit, or everything since the branch left its base.
        let scope = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        scope.add_css_class("stirro-switcher");
        scope.set_valign(gtk::Align::Center);
        scope.update_property(&[gtk::accessible::Property::Label("Changes to show")]);
        for (label, id, tip) in [
            ("Uncommitted", "uncommitted", "Changes since the last commit, new files included"),
            ("Since base", "base", "Everything on this branch since it left its base: committed, uncommitted and new files"),
        ] {
            let button = gtk::ToggleButton::with_label(label);
            button.set_action_name(Some("win.changes-scope"));
            button.set_action_target_value(Some(&id.to_variant()));
            button.set_tooltip_text(Some(tip));
            scope.append(&button);
        }
        let refresh = gtk::Button::with_label("Refresh");
        refresh.set_action_name(Some("win.refresh"));
        refresh.set_valign(gtk::Align::Center);
        let header = gtk::Box::builder().spacing(8).build();
        header.add_css_class("stirro-changes-header");
        header.append(&summary);
        header.append(&scope);
        header.append(&layout);
        header.append(&refresh);

        let model = RowModel::new();
        let factory = gtk::SignalListItemFactory::new();
        let list = gtk::ListView::new(Some(gtk::NoSelection::new(Some(model.clone()))), Some(factory.clone()));
        list.add_css_class("stirro-diff");
        let scroller = gtk::ScrolledWindow::builder().child(&list).vexpand(true).hexpand(true).hscrollbar_policy(gtk::PolicyType::Never).build();
        let empty = gtk::Label::builder().xalign(0.0).yalign(0.0).wrap(true).selectable(true).build();
        empty.add_css_class("stirro-mono");
        empty.add_css_class("stirro-changes-empty");
        let content = gtk::Stack::new();
        content.add_named(&scroller, Some("diff"));
        content.add_named(&empty, Some("empty"));
        let main = gtk::Box::new(gtk::Orientation::Vertical, 0);
        main.set_hexpand(true);
        main.append(&header);
        main.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        main.append(&content);

        let side_title = gtk::Label::builder().xalign(0.0).hexpand(true).build();
        side_title.add_css_class("stirro-title");
        let side_additions = gtk::Label::new(None);
        side_additions.add_css_class("stirro-mono-sm");
        side_additions.add_css_class("tone-success");
        let side_deletions = gtk::Label::new(None);
        side_deletions.add_css_class("stirro-mono-sm");
        side_deletions.add_css_class("tone-error");
        let side_header = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        side_header.add_css_class("stirro-changes-side-header");
        side_header.append(&side_title);
        side_header.append(&side_additions);
        side_header.append(&side_deletions);
        let side_list = gtk::ListBox::new();
        side_list.set_selection_mode(gtk::SelectionMode::Single);
        side_list.update_property(&[gtk::accessible::Property::Label("Changed files")]);
        let side_scroller = gtk::ScrolledWindow::builder().child(&side_list).vexpand(true).hscrollbar_policy(gtk::PolicyType::Never).build();
        let side = gtk::Box::new(gtk::Orientation::Vertical, 0);
        side.add_css_class("stirro-changes-list");
        side.set_size_request(288, -1);
        side.set_hexpand(false);
        side.append(&side_header);
        side.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        side.append(&side_scroller);
        let divider = gtk::Separator::new(gtk::Orientation::Vertical);
        side.bind_property("visible", &divider, "visible").sync_create().build();

        let widget = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        widget.append(&side);
        widget.append(&divider);
        widget.append(&main);
        let view = Rc::new(ChangesView {
            widget,
            summary,
            split,
            side,
            side_title,
            side_additions,
            side_deletions,
            side_list,
            side_files: RefCell::new(Vec::new()),
            content,
            empty,
            list,
            model,
            data: RefCell::new(Data::default()),
            shown: RefCell::new(None),
            collapsed: RefCell::new(BTreeSet::new()),
            cells: RefCell::new(Vec::new()),
            jumps: Cell::new(0),
        });
        factory.connect_setup(|_, item| {
            let item = item.downcast_ref::<gtk::ListItem>().expect("list item");
            item.set_activatable(false);
            item.set_child(Some(&gtk::Box::new(gtk::Orientation::Horizontal, 0)));
        });
        let weak = Rc::downgrade(&view);
        factory.connect_bind(move |_, item| {
            let item = item.downcast_ref::<gtk::ListItem>().expect("list item");
            if let (Some(view), Some(cell)) = (weak.upgrade(), item.child().and_downcast::<gtk::Box>()) {
                view.draw_row(&cell, item.position() as usize);
            }
        });
        let weak = Rc::downgrade(&view);
        factory.connect_unbind(move |_, item| {
            let item = item.downcast_ref::<gtk::ListItem>().expect("list item");
            if let (Some(view), Some(cell)) = (weak.upgrade(), item.child().and_downcast::<gtk::Box>()) {
                view.cells.borrow_mut().retain(|(weak, _)| weak.upgrade().is_some_and(|other| other != cell));
            }
        });
        let weak = Rc::downgrade(&view);
        view.split.connect_toggled(move |_| {
            if let Some(view) = weak.upgrade() {
                view.rebuild_rows();
            }
        });
        let weak = Rc::downgrade(&view);
        view.side_list.connect_row_activated(move |_, row| {
            let Some(view) = weak.upgrade() else { return };
            let file = view.side_files.borrow().get(row.index() as usize).copied().flatten();
            if let Some(file) = file {
                view.reveal(file);
            }
        });
        view
    }

    /// Shows `status` and `diff` unless they are what is already shown.
    pub fn show(self: &Rc<Self>, status: &str, diff: &str) {
        let key = (status.to_string(), diff.to_string());
        if self.shown.borrow().as_ref() == Some(&key) {
            return;
        }
        *self.shown.borrow_mut() = Some(key);
        let files = diff::parse(diff);
        let untracked = changes::untracked(status, &files);
        self.summary.set_label(&changes::summary(status));
        self.fill_side(&files, &untracked);
        if files.is_empty() {
            self.empty.set_label(if diff.trim().is_empty() {
                if untracked.is_empty() {
                    "No changes."
                } else {
                    "The new files on the left are too large to show here. Open them in an editor instead."
                }
            } else {
                diff
            });
            self.content.set_visible_child_name("empty");
        } else {
            self.content.set_visible_child_name("diff");
        }
        self.data.borrow_mut().files = files;
        self.rebuild_rows();
    }

    fn rebuild_rows(&self) {
        let len = {
            let mut data = self.data.borrow_mut();
            data.rows = changes::rows(&data.files, self.split.is_active(), &self.collapsed.borrow());
            data.rows.len()
        };
        self.model.reset(len);
    }

    fn fill_side(&self, files: &[DiffFile], untracked: &[String]) {
        self.side.set_visible(!files.is_empty() || !untracked.is_empty());
        self.side_list.remove_all();
        let mut side_files = Vec::new();
        self.side_title.set_label(&format!("{} changed file{}", files.len(), if files.len() == 1 { "" } else { "s" }));
        self.side_additions.set_label(&format!("+{}", files.iter().map(|file| file.additions).sum::<usize>()));
        self.side_deletions.set_label(&format!("−{}", files.iter().map(|file| file.deletions).sum::<usize>()));
        let heading = |title: &str, count: usize, tone: &str| {
            let title = gtk::Label::new(Some(&title.to_uppercase()));
            title.add_css_class("stirro-label-sm");
            title.add_css_class(tone);
            let count = gtk::Label::new(Some(&count.to_string()));
            count.add_css_class("stirro-mono-sm");
            count.add_css_class("stirro-quiet");
            let content = gtk::Box::new(gtk::Orientation::Horizontal, 6);
            content.append(&title);
            content.append(&count);
            let row = gtk::ListBoxRow::builder().child(&content).activatable(false).selectable(false).build();
            row.add_css_class("stirro-group");
            row
        };
        for (group, members) in changes::groups(files) {
            self.side_list.append(&heading(group.title(), members.len(), group.tone()));
            side_files.push(None);
            for index in members {
                let file = &files[index];
                let path = gtk::Label::builder().label(&file.path).xalign(0.0).hexpand(true).ellipsize(gtk::pango::EllipsizeMode::Middle).build();
                path.add_css_class("stirro-mono-sm");
                let counts = gtk::Label::new(Some(&format!("+{} −{}", file.additions, file.deletions)));
                counts.add_css_class("stirro-mono-sm");
                counts.add_css_class("stirro-quiet");
                let content = gtk::Box::new(gtk::Orientation::Horizontal, 8);
                content.append(&path);
                content.append(&counts);
                let row = gtk::ListBoxRow::builder().child(&content).tooltip_text(&file.path).build();
                row.update_property(&[gtk::accessible::Property::Label(&format!(
                    "File {}, {} additions, {} deletions",
                    file.path, file.additions, file.deletions
                ))]);
                self.side_list.append(&row);
                side_files.push(Some(index));
            }
        }
        if !untracked.is_empty() {
            self.side_list.append(&heading("Untracked", untracked.len(), "tone-muted"));
            side_files.push(None);
            for path in untracked {
                let label = gtk::Label::builder().label(path).xalign(0.0).ellipsize(gtk::pango::EllipsizeMode::Middle).tooltip_text(path).build();
                label.add_css_class("stirro-mono-sm");
                label.add_css_class("stirro-quiet");
                let row = gtk::ListBoxRow::builder().child(&label).activatable(false).selectable(false).build();
                row.update_property(&[gtk::accessible::Property::Label(&format!("Untracked file {path}"))]);
                self.side_list.append(&row);
                side_files.push(None);
            }
        }
        *self.side_files.borrow_mut() = side_files;
    }

    /// Expands a file and scrolls its header to the top (a click in the file list).
    fn reveal(self: &Rc<Self>, file: usize) {
        let path = self.data.borrow().files.get(file).map(|f| f.path.clone());
        if let Some(path) = path {
            // Like macOS: a jump expands a file but leaves large files as they are.
            let large = self.data.borrow().files.get(file).is_some_and(changes::is_large);
            if !large && self.collapsed.borrow_mut().remove(&path) {
                self.rebuild_rows();
            }
        }
        let position = self.data.borrow().rows.iter().position(|row| *row == Row::File(file));
        if let Some(position) = position {
            self.list.scroll_to(position as u32, gtk::ListScrollFlags::NONE, None);
            self.align_to_top(position);
        }
    }

    /// `scroll_to` only brings a row into view, and rows not drawn yet count with
    /// an estimated height, so a header below the view landed cut off at its
    /// bottom edge. Over the next frames this moves the row to the top of the
    /// view, or as near as the end of the diff allows.
    fn align_to_top(self: &Rc<Self>, position: usize) {
        let jump = self.jumps.get() + 1;
        self.jumps.set(jump);
        let weak = Rc::downgrade(self);
        let (frames, at_end) = (Cell::new(0u32), Cell::new(0u32));
        self.list.add_tick_callback(move |list, _| {
            frames.set(frames.get() + 1);
            let Some(view) = weak.upgrade() else { return glib::ControlFlow::Break };
            let Some(adjustment) = list.vadjustment() else { return glib::ControlFlow::Break };
            if view.jumps.get() != jump || frames.get() > 60 {
                return glib::ControlFlow::Break;
            }
            let Some(offset) =
                view.drawn_row(position).and_then(|row| row.compute_point(list, &gtk::graphene::Point::zero())).map(|point| f64::from(point.y()))
            else {
                return glib::ControlFlow::Continue;
            };
            let end = adjustment.upper() - adjustment.page_size();
            if offset.abs() < 0.5 {
                return glib::ControlFlow::Break;
            }
            if offset > 0.0 && adjustment.value() >= end - 0.5 {
                // The diff ends before the row can reach the top; give the last rows' real heights a few frames.
                at_end.set(at_end.get() + 1);
                return if at_end.get() >= 3 { glib::ControlFlow::Break } else { glib::ControlFlow::Continue };
            }
            at_end.set(0);
            adjustment.set_value((adjustment.value() + offset).clamp(adjustment.lower(), end));
            glib::ControlFlow::Continue
        });
    }

    /// The list's widget for row `position`, if it is drawn and on screen.
    fn drawn_row(&self, position: usize) -> Option<gtk::Widget> {
        let cells = self.cells.borrow();
        let cell = cells.iter().filter(|(_, shown)| *shown == position).find_map(|(weak, _)| weak.upgrade().filter(|cell| cell.is_mapped()))?;
        Some(cell.parent().unwrap_or_else(|| cell.upcast()))
    }

    /// Verification only: activates `path`'s row in the file list, as a click does.
    pub fn activate_file(&self, path: &str) -> bool {
        let index = {
            let files = &self.data.borrow().files;
            self.side_files.borrow().iter().position(|file| file.is_some_and(|file| files.get(file).is_some_and(|file| file.path == path)))
        };
        index.and_then(|index| self.side_list.row_at_index(index as i32)).is_some_and(|row| row.activate())
    }

    /// Verification only: the row at the top of the diff: its file's path, whether
    /// it is the file's header, and how far its top sits above the view's (px).
    pub fn top_row(&self) -> Option<(String, bool, f64)> {
        let (offset, position) = self.cells.borrow().iter().find_map(|(weak, position)| {
            let cell = weak.upgrade().filter(|cell| cell.is_mapped())?;
            let row = cell.parent().unwrap_or_else(|| cell.upcast());
            let top = f64::from(row.compute_point(&self.list, &gtk::graphene::Point::zero())?.y());
            (top <= 0.5 && top + f64::from(row.height()) > 0.5).then_some((-top, *position))
        })?;
        let data = self.data.borrow();
        let row = data.rows.get(position)?;
        Some((data.files.get(row.file())?.path.clone(), matches!(row, Row::File(_)), offset))
    }

    /// Notes that `cell` now shows row `position`.
    fn remember_cell(&self, cell: &gtk::Box, position: usize) {
        let mut cells = self.cells.borrow_mut();
        cells.retain(|(weak, _)| weak.upgrade().is_some());
        match cells.iter_mut().find(|(weak, _)| weak.upgrade().as_ref() == Some(cell)) {
            Some(entry) => entry.1 = position,
            None => cells.push((cell.downgrade(), position)),
        }
    }

    fn toggle(&self, file: usize) {
        let path = self.data.borrow().files.get(file).map(|f| f.path.clone());
        let Some(path) = path else { return };
        {
            let mut collapsed = self.collapsed.borrow_mut();
            if !collapsed.remove(&path) {
                collapsed.insert(path);
            }
        }
        self.rebuild_rows();
        let position = self.data.borrow().rows.iter().position(|row| *row == Row::File(file));
        if let Some(position) = position {
            self.list.scroll_to(position as u32, gtk::ListScrollFlags::FOCUS, None);
        }
    }

    /// Fills a recycled row box with the widgets of row `position`.
    fn draw_row(self: &Rc<Self>, cell: &gtk::Box, position: usize) {
        self.remember_cell(cell, position);
        while let Some(child) = cell.first_child() {
            cell.remove(&child);
        }
        let data = self.data.borrow();
        let Some(row) = data.rows.get(position).copied() else { return };
        let last = data.rows.get(position + 1).is_none_or(|next| matches!(next, Row::File(_)));
        let mut classes = vec!["stirro-diff-row"];
        if last {
            classes.push("last");
        }
        let file = &data.files[row.file()];
        match row {
            Row::File(index) => {
                classes.push("file");
                if changes::is_collapsed(file, &self.collapsed.borrow()) {
                    classes.push("collapsed");
                }
                cell.append(&self.file_header(file, index));
            }
            Row::Note(_) => cell.append(&quiet_text(&changes::note(file), "stirro-diff-note")),
            Row::Hunk(_, hunk) => cell.append(&quiet_text(&file.hunks[hunk].header, "stirro-diff-bar")),
            Row::Line(_, hunk, line) => cell.append(&unified_line(&file.hunks[hunk].lines[line])),
            Row::Split(_, hunk, left, right) => {
                let lines = &file.hunks[hunk].lines;
                let left = left.map(|index| &lines[index]);
                match left {
                    Some(line) if matches!(line.kind, LineKind::HunkHeader | LineKind::Meta) => cell.append(&quiet_text(&line.text, "stirro-diff-meta")),
                    _ => {
                        let columns = gtk::Box::builder().homogeneous(true).hexpand(true).build();
                        columns.append(&split_cell(left, true));
                        columns.append(&split_cell(right.map(|index| &lines[index]), false));
                        cell.append(&columns);
                    }
                }
            }
        }
        cell.set_css_classes(&classes);
    }

    fn file_header(self: &Rc<Self>, file: &DiffFile, index: usize) -> gtk::Button {
        let collapsed = changes::is_collapsed(file, &self.collapsed.borrow());
        let content = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let chevron = gtk::Image::from_icon_name(if collapsed { "pan-end-symbolic" } else { "pan-down-symbolic" });
        chevron.add_css_class("stirro-quiet");
        content.append(&chevron);
        for (flag, show, tone) in [
            ("NEW", file.new_file, "tone-success"),
            ("DELETED", file.deleted_file, "tone-error"),
            ("RENAMED", file.renamed, "tone-muted"),
            ("BINARY", file.binary, "tone-muted"),
            ("LARGE", changes::is_large(file), "tone-attention"),
        ] {
            if show {
                let label = gtk::Label::new(Some(flag));
                label.add_css_class("stirro-flag");
                label.add_css_class(tone);
                content.append(&label);
            }
        }
        let title = gtk::Label::builder().label(file.title()).xalign(0.0).hexpand(true).ellipsize(gtk::pango::EllipsizeMode::Middle).build();
        title.add_css_class("stirro-mono");
        content.append(&title);
        for (text, tone) in [(format!("+{}", file.additions), "tone-success"), (format!("−{}", file.deletions), "tone-error")] {
            let label = gtk::Label::new(Some(&text));
            label.add_css_class("stirro-mono-sm");
            label.add_css_class(tone);
            content.append(&label);
        }
        let button = gtk::Button::builder().child(&content).has_frame(false).hexpand(true).build();
        button.add_css_class("stirro-diff-file");
        button.set_tooltip_text(Some(if collapsed { "Show changes" } else { "Hide changes" }));
        button.update_property(&[gtk::accessible::Property::Label(&changes::file_label(file, collapsed))]);
        let weak = Rc::downgrade(self);
        button.connect_clicked(move |_| {
            if let Some(view) = weak.upgrade() {
                // Rebuilding the rows inside the click would drop this button mid-signal.
                glib::idle_add_local_once(move || view.toggle(index));
            }
        });
        button
    }
}

fn quiet_text(text: &str, class: &str) -> gtk::Label {
    let label = gtk::Label::builder().label(text).xalign(0.0).hexpand(true).wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).build();
    label.add_css_class("stirro-mono-sm");
    label.add_css_class(class);
    label
}

fn kind_class(kind: LineKind) -> &'static str {
    match kind {
        LineKind::Addition => "addition",
        LineKind::Deletion => "deletion",
        LineKind::HunkHeader => "hunk",
        LineKind::Meta => "meta",
        LineKind::Context => "context",
    }
}

fn number(value: Option<usize>) -> gtk::Label {
    let label = gtk::Label::builder().label(value.map(|n| n.to_string()).unwrap_or_default()).xalign(1.0).width_chars(5).yalign(0.0).build();
    label.add_css_class("stirro-diff-number");
    label
}

fn line_text(text: String) -> gtk::Label {
    let label = gtk::Label::builder().label(text).xalign(0.0).yalign(0.0).hexpand(true).wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).build();
    label.add_css_class("stirro-diff-line");
    label
}

fn unified_line(line: &DiffLine) -> gtk::Box {
    let cell = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    cell.set_hexpand(true);
    cell.add_css_class("stirro-diff-cell");
    cell.add_css_class(kind_class(line.kind));
    cell.append(&number(line.old_number));
    cell.append(&number(line.new_number));
    let text = line_text(format!("{}{}", changes::prefix(line.kind), line.text));
    text.update_property(&[gtk::accessible::Property::Label(&changes::line_label(line))]);
    cell.append(&text);
    cell
}

fn split_cell(line: Option<&DiffLine>, old_side: bool) -> gtk::Box {
    let cell = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    cell.add_css_class("stirro-diff-cell");
    cell.add_css_class(if old_side { "old" } else { "new" });
    match line {
        None => {
            cell.add_css_class("empty");
            cell.append(&number(None));
            cell.update_property(&[gtk::accessible::Property::Label("Empty")]);
        }
        Some(line) => {
            cell.add_css_class(kind_class(line.kind));
            cell.append(&number(if old_side { line.old_number } else { line.new_number }));
            let prefix = match line.kind {
                LineKind::Addition | LineKind::Deletion => changes::prefix(line.kind),
                _ if line.text.is_empty() => "",
                _ => "  ",
            };
            let text = line_text(format!("{prefix}{}", line.text));
            text.update_property(&[gtk::accessible::Property::Label(&match line.kind {
                LineKind::Addition | LineKind::Deletion => changes::line_label(line),
                _ => line.text.clone(),
            })]);
            cell.append(&text);
        }
    }
    cell
}
