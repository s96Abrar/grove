//! Settings (Ctrl+,): General preferences, saved Scripts with presets and the
//! reviewed grove.json import, and the shortcut list. Every change is saved at
//! once through `App::update_settings` or the workspace.
use crate::app::App;
use grove_core::open_target;
use grove_core::scripts::{self, ICONS, KINDS, PRESETS, TINTS};
use grove_core::settings::{self, APPEARANCES, MAX_FONT_SIZE, MIN_FONT_SIZE};
use grove_core::state::{Id, ScriptRecord};
use gtk::glib;
use gtk::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

thread_local! {
    static OPEN: RefCell<Option<(glib::WeakRef<gtk::Window>, glib::WeakRef<gtk::Notebook>)>> = const { RefCell::new(None) };
}

/// Opens Settings on `page` (0 General, 1 Scripts, 2 Help), or brings the open window forward.
pub fn open(app: &Rc<App>, page: u32) {
    let existing = OPEN.with(|open| open.borrow().as_ref().and_then(|(window, notebook)| Some((window.upgrade()?, notebook.upgrade()?))));
    if let Some((window, notebook)) = existing {
        notebook.set_current_page(Some(page));
        window.present();
        return;
    }
    let window = gtk::Window::builder().transient_for(&app.gtk_window()).title("Settings").default_width(700).default_height(680).build();
    let notebook = gtk::Notebook::new();
    notebook.append_page(&scrolled(&general(app)), Some(&gtk::Label::new(Some("General"))));
    notebook.append_page(&scripts_page(app), Some(&gtk::Label::new(Some("Scripts"))));
    notebook.append_page(&scrolled(&help()), Some(&gtk::Label::new(Some("Help"))));
    notebook.set_current_page(Some(page));
    window.set_child(Some(&notebook));
    let shortcuts = gtk::ShortcutController::new();
    if let Some(trigger) = gtk::ShortcutTrigger::parse_string("Escape") {
        shortcuts.add_shortcut(gtk::Shortcut::new(Some(trigger), Some(gtk::NamedAction::new("window.close"))));
    }
    window.add_controller(shortcuts);
    OPEN.with(|open| *open.borrow_mut() = Some((window.downgrade(), notebook.downgrade())));
    window.present();
}

fn scrolled(child: &impl IsA<gtk::Widget>) -> gtk::ScrolledWindow {
    gtk::ScrolledWindow::builder().child(child).hscrollbar_policy(gtk::PolicyType::Never).vexpand(true).build()
}

fn page_box() -> gtk::Box {
    gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(10).margin_start(24).margin_end(24).margin_top(20).margin_bottom(20).build()
}

fn note(text: &str) -> gtk::Label {
    let label = gtk::Label::builder().label(text).xalign(0.0).wrap(true).build();
    label.add_css_class("dim-label");
    label.add_css_class("caption");
    label
}

fn row(label: &str, widget: &impl IsA<gtk::Widget>) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    row.append(&gtk::Label::builder().label(label).xalign(0.0).hexpand(true).build());
    row.append(widget);
    row
}

fn switch(app: &Rc<App>, value: bool, label: &str, set: impl Fn(&mut settings::Settings, bool) + 'static) -> (gtk::Box, gtk::Switch) {
    let toggle = gtk::Switch::builder().active(value).valign(gtk::Align::Center).build();
    toggle.update_property(&[gtk::accessible::Property::Label(label)]);
    let weak = Rc::downgrade(app);
    toggle.connect_active_notify(move |toggle| {
        if let Some(app) = weak.upgrade() {
            let active = toggle.is_active();
            app.update_settings(|settings| set(settings, active));
        }
    });
    (row(label, &toggle), toggle)
}

fn general(app: &Rc<App>) -> gtk::Box {
    let current = app.settings.borrow().clone();
    let page = page_box();

    let appearance = gtk::DropDown::from_strings(&APPEARANCES.map(|(_, label)| label));
    appearance.set_selected(APPEARANCES.iter().position(|(id, _)| *id == current.appearance).unwrap_or(0) as u32);
    let weak = Rc::downgrade(app);
    appearance.connect_selected_notify(move |dropdown| {
        if let (Some(app), Some((id, _))) = (weak.upgrade(), APPEARANCES.get(dropdown.selected() as usize)) {
            app.update_settings(|settings| settings.appearance = id.to_string());
        }
    });
    page.append(&row("Appearance", &appearance));

    let font_dialog = gtk::FontDialog::builder().title("Terminal font").modal(true).build();
    let font = gtk::FontDialogButton::new(Some(font_dialog));
    font.set_level(gtk::FontLevel::Family);
    font.set_use_font(true);
    let family = if current.font_family.is_empty() { "Monospace".to_string() } else { current.font_family.clone() };
    font.set_font_desc(&gtk::pango::FontDescription::from_string(&family));
    let weak = Rc::downgrade(app);
    font.connect_font_desc_notify(move |button| {
        if let (Some(app), Some(description)) = (weak.upgrade(), button.font_desc()) {
            let family = description.family().map(|family| family.to_string()).unwrap_or_default();
            app.update_settings(|settings| settings.font_family = if family == "Monospace" { String::new() } else { family });
        }
    });
    page.append(&row("Terminal font", &font));
    let size = gtk::SpinButton::with_range(MIN_FONT_SIZE, MAX_FONT_SIZE, 1.0);
    size.set_value(current.font_size);
    size.update_property(&[gtk::accessible::Property::Label("Terminal font size")]);
    let weak = Rc::downgrade(app);
    size.connect_value_changed(move |spin| {
        if let Some(app) = weak.upgrade() {
            let value = spin.value();
            app.update_settings(|settings| settings.font_size = value);
        }
    });
    page.append(&row("Terminal font size (points)", &size));
    page.append(&note("Ctrl+= and Ctrl+- zoom on top of this size; Ctrl+0 resets the zoom."));

    let (persistent, _) = switch(app, current.persistent_terminals, "Keep terminal sessions alive with tmux", |s, v| s.persistent_terminals = v);
    page.append(&persistent);
    page.append(&note("New terminals use Grove's own tmux server. Quitting detaches; reopening restores the sessions. Terminals already open keep their kind. GROVE_TMUX=none turns tmux off for a run."));

    let base = gtk::Entry::builder().text(&current.base_ref).width_chars(20).build();
    base.update_property(&[gtk::accessible::Property::Label("New worktree base reference")]);
    let base_problem = gtk::Label::builder().xalign(0.0).visible(false).build();
    let weak = Rc::downgrade(app);
    let problem = base_problem.clone();
    base.connect_changed(move |entry| {
        let text = entry.text().to_string();
        let issue = settings::base_ref_problem(&text);
        problem.set_markup(&crate::dialogs::problem_markup(issue.unwrap_or("")));
        problem.set_visible(issue.is_some());
        if let (Some(app), None) = (weak.upgrade(), issue) {
            app.update_settings(|settings| settings.base_ref = text);
        }
    });
    page.append(&row("New worktree base reference", &base));
    page.append(&base_problem);
    let (fetch, _) = switch(app, current.fetch_before_create, "Fetch before creating worktrees", |s, v| s.fetch_before_create = v);
    page.append(&fetch);
    page.append(&note("Runs git fetch --prune first; a stalled transfer (below 1 KB/s for a minute) stops, and Cancel stops it at once."));

    let (triage, _) = switch(app, current.triage_sort, "Sort worktrees by attention", |s, v| s.triage_sort = v);
    page.append(&triage);
    let (detect, detect_switch) =
        switch(app, current.detect_awaiting_input, "Show when a terminal program is waiting for input", |s, v| s.detect_awaiting_input = v);
    page.append(&detect);
    page.append(&note("Every second Grove reads the last lines of each terminal on this computer to spot prompts such as “Do you want to proceed?” or “(y/n)”. Nothing is stored or sent."));
    let (notify, notify_switch) =
        switch(app, current.notify_awaiting_input, "Notify me when a worktree is waiting for input", |s, v| s.notify_awaiting_input = v);
    notify_switch.set_sensitive(current.detect_awaiting_input);
    detect_switch.connect_active_notify(move |toggle| notify_switch.set_sensitive(toggle.is_active()));
    page.append(&notify);
    page.append(&note("A desktop notification names the branch and repository, never terminal text. It is not shown for the worktree in front of you. Mute a worktree from its sidebar menu."));
    let (compact, _) = switch(app, current.compact_sidebar, "Compact sidebar", |s, v| s.compact_sidebar = v);
    page.append(&compact);

    let (github, github_switch) = switch(app, current.github_enabled, "Enable GitHub CLI integration", |s, v| s.github_enabled = v);
    page.append(&github);
    let (pull_requests, pull_switch) =
        switch(app, current.show_pull_request_status, "Show pull request status in the sidebar", |s, v| s.show_pull_request_status = v);
    pull_switch.set_sensitive(current.github_enabled);
    github_switch.connect_active_notify(move |toggle| pull_switch.set_sensitive(toggle.is_active()));
    page.append(&pull_requests);
    page.append(&note("Runs gh pr view for each worktree's branch about every five minutes while Grove is active. Results stay in memory. Uses your local gh sign-in; Grove has no account, analytics, telemetry or activation."));

    let path = std::env::var("PATH").unwrap_or_default();
    let labels: Vec<String> = open_target::ALL
        .iter()
        .map(|target| if open_target::available(*target, &path) { target.title().to_string() } else { format!("{} (not installed)", target.title()) })
        .collect();
    let label_refs: Vec<&str> = labels.iter().map(String::as_str).collect();
    let open_in = gtk::DropDown::from_strings(&label_refs);
    open_in.set_selected(open_target::ALL.iter().position(|target| target.id() == current.open_application).unwrap_or(0) as u32);
    let weak = Rc::downgrade(app);
    open_in.connect_selected_notify(move |dropdown| {
        if let (Some(app), Some(target)) = (weak.upgrade(), open_target::ALL.get(dropdown.selected() as usize)) {
            app.update_settings(|settings| settings.open_application = target.id().to_string());
        }
    });
    page.append(&row("Open worktrees in", &open_in));

    page.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
    if app.workspace.borrow().storage_blocked() {
        let blocked = gtk::Label::builder().label("The saved workspace needs recovery.").xalign(0.0).build();
        blocked.add_css_class("warning");
        page.append(&blocked);
    }
    let reset = gtk::Button::with_label("Reset Workspace Metadata…");
    reset.add_css_class("destructive-action");
    reset.set_halign(gtk::Align::Start);
    let weak = Rc::downgrade(app);
    reset.connect_clicked(move |button| {
        let Some(app) = weak.upgrade() else { return };
        let parent = button.root().and_downcast::<gtk::Window>().unwrap_or_else(|| app.gtk_window());
        glib::spawn_future_local(async move {
            let recovery = app.workspace.borrow().has_recovery_copy();
            let mut detail = "Saved repositories, scripts and terminal layouts are deleted, with their backup. Your source files and Git worktrees are kept, and tmux sessions keep running.".to_string();
            let mut buttons = vec!["Cancel", "Reset Workspace Metadata"];
            if recovery {
                detail.push_str(" A recovery copy of earlier unreadable metadata also exists; delete it too if you no longer need it.");
                buttons.push("Reset and Delete Recovery Copy");
            }
            match crate::dialogs::choose(&parent, "Reset saved repositories, scripts and terminal layouts?", &detail, &buttons).await {
                Some(1) => app.reset_metadata(false),
                Some(2) => app.reset_metadata(true),
                _ => {}
            }
        });
    });
    page.append(&reset);
    page
}

/// The script editor's state: which script is being edited (None: a new one).
struct Editor {
    editing: RefCell<Option<Id>>,
    name: gtk::Entry,
    command: gtk::TextView,
    kind: gtk::DropDown,
    icon: gtk::DropDown,
    tint: gtk::DropDown,
    repository_only: gtk::CheckButton,
    scope: gtk::Label,
    save: gtk::Button,
    cancel: gtk::Button,
    kind_note: gtk::Label,
    root: RefCell<Option<String>>,
}

impl Editor {
    fn command_text(&self) -> String {
        let buffer = self.command.buffer();
        buffer.text(&buffer.start_iter(), &buffer.end_iter(), false).to_string()
    }

    fn fill(&self, script: &ScriptRecord, editing: Option<Id>) {
        *self.editing.borrow_mut() = editing;
        *self.root.borrow_mut() = script.root.clone();
        self.name.set_text(&script.name);
        self.command.buffer().set_text(&script.command);
        self.kind.set_selected(KINDS.iter().position(|kind| *kind == script.kind).unwrap_or(KINDS.len() - 1) as u32);
        self.icon.set_selected(ICONS.iter().position(|(symbol, _, _)| *symbol == script.icon).unwrap_or(0) as u32);
        self.tint.set_selected(TINTS.iter().position(|tint| *tint == script.tint).unwrap_or(0) as u32);
        self.repository_only.set_active(script.root.is_some());
        self.save.set_label(if editing.is_some() { "Save Changes" } else { "Add Script" });
        self.cancel.set_visible(editing.is_some());
    }

    fn clear(&self) {
        self.fill(&ScriptRecord::new("", ""), None);
    }

    fn record(&self) -> ScriptRecord {
        let mut script = ScriptRecord::new(&self.name.text(), &self.command_text());
        if let Some(id) = *self.editing.borrow() {
            script.id = id;
        }
        script.root = self.root.borrow().clone();
        script.kind = KINDS.get(self.kind.selected() as usize).unwrap_or(&"custom").to_string();
        script.icon = ICONS.get(self.icon.selected() as usize).map(|(symbol, _, _)| symbol.to_string()).unwrap_or_else(|| "play.fill".into());
        script.tint = TINTS.get(self.tint.selected() as usize).unwrap_or(&"green").to_string();
        script
    }
}

fn scripts_page(app: &Rc<App>) -> gtk::Box {
    let page = page_box();
    let header = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let title = gtk::Label::builder().label("Scripts").xalign(0.0).hexpand(true).build();
    title.add_css_class("title-3");
    header.append(&title);
    let presets = gtk::MenuButton::builder().label("Add Preset").build();
    let preset_box = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let preset_popover = gtk::Popover::builder().child(&preset_box).build();
    presets.set_popover(Some(&preset_popover));
    header.append(&presets);
    let import = gtk::Button::with_label("Import grove.json…");
    import.set_sensitive(app.workspace.borrow().selected_root().is_some());
    import.set_tooltip_text(Some("Review and import the selected repository's grove.json"));
    header.append(&import);
    let new = gtk::Button::with_label("New");
    header.append(&new);
    page.append(&header);

    let list = gtk::ListBox::new();
    list.add_css_class("boxed-list");
    list.update_property(&[gtk::accessible::Property::Label("Saved scripts")]);
    page.append(&gtk::ScrolledWindow::builder().child(&list).min_content_height(160).max_content_height(260).propagate_natural_height(true).build());

    let name = gtk::Entry::builder().placeholder_text("Script name").build();
    name.update_property(&[gtk::accessible::Property::Label("Script name")]);
    let command = gtk::TextView::builder().monospace(true).wrap_mode(gtk::WrapMode::WordChar).height_request(70).build();
    command.update_property(&[gtk::accessible::Property::Label("Shell command")]);
    let kind_labels: Vec<String> = KINDS.iter().map(|kind| capitalized(kind)).collect();
    let kind = gtk::DropDown::from_strings(&kind_labels.iter().map(String::as_str).collect::<Vec<_>>());
    let icon = gtk::DropDown::from_strings(&ICONS.map(|(_, label, _)| label));
    let tint_labels: Vec<String> = TINTS.iter().map(|tint| capitalized(tint)).collect();
    let tint = gtk::DropDown::from_strings(&tint_labels.iter().map(String::as_str).collect::<Vec<_>>());
    let repository_only = gtk::CheckButton::with_label("Only for this repository or folder");
    let scope = note("");
    let save = gtk::Button::with_label("Add Script");
    save.add_css_class("suggested-action");
    let cancel = gtk::Button::with_label("Cancel Editing");
    cancel.set_visible(false);
    let kind_note =
        note("Runs automatically in its own tab each time Grove creates a worktree, for example to install dependencies. You can also run it by hand.");
    let editor = Rc::new(Editor {
        editing: RefCell::new(None),
        name,
        command,
        kind,
        icon,
        tint,
        repository_only,
        scope,
        save,
        cancel,
        kind_note,
        root: RefCell::new(None),
    });
    page.append(&editor.name);
    page.append(&note("Shell command"));
    page.append(&gtk::Frame::builder().child(&editor.command).build());
    page.append(&row("Type", &editor.kind));
    page.append(&editor.kind_note);
    page.append(&row("Icon", &editor.icon));
    page.append(&row("Colour", &editor.tint));
    page.append(&editor.repository_only);
    page.append(&editor.scope);
    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    buttons.append(&editor.save);
    buttons.append(&editor.cancel);
    page.append(&buttons);
    page.append(&note("Presets fill the editor; review and save to add them. Commands run only when chosen, in the selected worktree; Setup scripts also run when a worktree is created. Tools must already be installed."));

    let render: Renderer = Rc::new(RefCell::new(None));
    let update_editor = {
        let (editor, app) = (editor.clone(), Rc::downgrade(app));
        move || {
            let Some(app) = app.upgrade() else { return };
            editor.kind_note.set_visible(KINDS.get(editor.kind.selected() as usize) == Some(&"setup"));
            let selected_root = app.workspace.borrow().selected_root();
            let root = editor.root.borrow().clone().or(selected_root.clone());
            editor.scope.set_visible(editor.repository_only.is_active());
            editor.scope.set_label(root.as_deref().unwrap_or("Select a repository or folder first"));
            let problem = scripts::editor_problem(&editor.name.text(), &editor.command_text(), editor.repository_only.is_active(), root.as_deref());
            editor.save.set_sensitive(problem.is_none());
            editor.save.set_tooltip_text(problem);
        }
    };
    let update_editor = Rc::new(update_editor);
    {
        let update = update_editor.clone();
        editor.name.connect_changed(move |_| update());
        let update = update_editor.clone();
        editor.command.buffer().connect_changed(move |_| update());
        let update = update_editor.clone();
        editor.kind.connect_selected_notify(move |_| update());
        let update = update_editor.clone();
        editor.repository_only.connect_toggled(move |_| update());
    }
    update_editor();

    {
        // The list closure holds the renderer weakly, so the settings window can be freed.
        let (editor, list, render_weak, app) = (editor.clone(), list.clone(), Rc::downgrade(&render), Rc::downgrade(app));
        let update_editor = update_editor.clone();
        *render.borrow_mut() = Some(Box::new(move || {
            let Some(render) = render_weak.upgrade() else { return };
            let Some(app) = app.upgrade() else { return };
            list.remove_all();
            let saved = app.workspace.borrow().saved.scripts.clone();
            let available: Vec<Id> = app.workspace.borrow().available_scripts().iter().map(|script| script.id).collect();
            let has_selection = app.workspace.borrow().selected.is_some();
            for (index, script) in saved.iter().enumerate() {
                let line = gtk::Box::new(gtk::Orientation::Horizontal, 8);
                line.set_margin_start(8);
                line.set_margin_end(8);
                line.set_margin_top(6);
                line.set_margin_bottom(6);
                let icon = gtk::Label::new(None);
                icon.set_markup(&format!("<span foreground=\"{}\">●</span>", scripts::tint_colour(&script.tint)));
                line.append(&icon);
                line.append(&gtk::Image::from_icon_name(scripts::gtk_icon(&script.icon)));
                let text = gtk::Box::new(gtk::Orientation::Vertical, 2);
                text.set_hexpand(true);
                text.append(&gtk::Label::builder().label(&script.name).xalign(0.0).build());
                text.append(&note(script.root.as_deref().unwrap_or("All repositories and folders")));
                line.append(&text);
                let edit = gtk::Button::with_label("Edit");
                let run = gtk::Button::from_icon_name("media-playback-start-symbolic");
                run.set_tooltip_text(Some("Run in the selected worktree"));
                run.update_property(&[gtk::accessible::Property::Label("Run in the selected worktree")]);
                run.set_sensitive(has_selection && available.contains(&script.id));
                run.set_action_name(Some("win.run-script"));
                run.set_action_target_value(Some(&script.id.upper().to_variant()));
                let up = gtk::Button::from_icon_name("go-up-symbolic");
                up.set_tooltip_text(Some("Move earlier"));
                up.update_property(&[gtk::accessible::Property::Label("Move earlier")]);
                up.set_sensitive(index > 0);
                let remove = gtk::Button::from_icon_name("user-trash-symbolic");
                remove.set_tooltip_text(Some("Remove script"));
                remove.update_property(&[gtk::accessible::Property::Label("Remove script")]);
                for button in [&edit, &run, &up, &remove] {
                    button.set_has_frame(false);
                    line.append(button);
                }
                {
                    let (editor, script, update) = (editor.clone(), script.clone(), update_editor.clone());
                    edit.connect_clicked(move |_| {
                        editor.fill(&script, Some(script.id));
                        update();
                    });
                }
                {
                    let (app, id, render) = (Rc::downgrade(&app), script.id, render.clone());
                    up.connect_clicked(move |_| {
                        if let Some(app) = app.upgrade() {
                            app.workspace.borrow_mut().move_script_up(id);
                            app.changed();
                        }
                        rerender(&render);
                    });
                }
                {
                    let (app, script, render, editor) = (Rc::downgrade(&app), script.clone(), render.clone(), editor.clone());
                    remove.connect_clicked(move |button| {
                        let Some(app) = app.upgrade() else { return };
                        let parent = button.root().and_downcast::<gtk::Window>().unwrap_or_else(|| app.gtk_window());
                        let (script, render, editor) = (script.clone(), render.clone(), editor.clone());
                        glib::spawn_future_local(async move {
                            let message = format!("Remove {}? Running terminals are kept.", script.name);
                            if crate::dialogs::confirm(
                                &parent,
                                &message,
                                "The script is removed from Settings. Tabs it started keep running until you close them.",
                                "Remove Script",
                            )
                            .await
                            {
                                app.workspace.borrow_mut().remove_script(script.id);
                                if *editor.editing.borrow() == Some(script.id) {
                                    editor.clear();
                                }
                                app.changed();
                                rerender(&render);
                            }
                        });
                    });
                }
                list.append(&line);
            }
            if saved.is_empty() {
                list.append(&note("No scripts yet. Add a preset or write one below."));
            }
        }));
    }
    rerender(&render);

    for preset in PRESETS {
        let button = gtk::Button::with_label(preset.name);
        button.set_has_frame(false);
        let (editor, update, popover) = (editor.clone(), update_editor.clone(), preset_popover.clone());
        button.connect_clicked(move |_| {
            editor.fill(&preset.script(), None);
            update();
            popover.popdown();
        });
        preset_box.append(&button);
    }
    for button in [new.clone(), editor.cancel.clone()] {
        let (editor, update) = (editor.clone(), update_editor.clone());
        button.connect_clicked(move |_| {
            editor.clear();
            update();
        });
    }
    {
        let (editor, app, render) = (editor.clone(), Rc::downgrade(app), render.clone());
        let update = update_editor.clone();
        editor.save.clone().connect_clicked(move |_| {
            let Some(app) = app.upgrade() else { return };
            let stored = app.workspace.borrow_mut().store_script(editor.record(), editor.repository_only.is_active());
            match stored {
                Ok(()) => {
                    editor.clear();
                    update();
                    app.changed();
                    rerender(&render);
                }
                Err(message) => editor.save.set_tooltip_text(Some(&message)),
            }
        });
    }
    {
        let (app, render) = (Rc::downgrade(app), render.clone());
        import.connect_clicked(move |_| {
            if let Some(app) = app.upgrade() {
                app.import_scripts();
                // The import review is modal; refresh the list once it closes.
                let render = render.clone();
                glib::timeout_add_local(std::time::Duration::from_millis(500), move || {
                    rerender(&render);
                    glib::ControlFlow::Break
                });
            }
        });
    }
    page
}

/// Redraws the script list; set once the list exists.
type Renderer = Rc<RefCell<Option<Box<dyn Fn()>>>>;

fn rerender(render: &Renderer) {
    if let Some(render) = render.borrow().as_ref() {
        render();
    }
}

fn capitalized(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map(|first| first.to_uppercase().collect::<String>() + chars.as_str()).unwrap_or_default()
}

fn help() -> gtk::Box {
    let page = page_box();
    let title = gtk::Label::builder().label("Keyboard shortcuts").xalign(0.0).build();
    title.add_css_class("title-3");
    page.append(&title);
    let grid = gtk::Grid::builder().row_spacing(8).column_spacing(32).build();
    for (index, (keys, what)) in crate::SHORTCUTS.iter().enumerate() {
        grid.attach(&gtk::Label::builder().label(*what).xalign(0.0).wrap(true).build(), 0, index as i32, 1, 1);
        let key = gtk::Label::builder().label(*keys).xalign(0.0).build();
        key.add_css_class("monospace");
        grid.attach(&key, 1, index as i32, 1, 1);
    }
    page.append(&grid);
    page.append(&note("Run and Stop target the first Run-type script that applies. Find searches the focused terminal's text. Worktree numbers follow the sidebar order and skip hidden archived worktrees."));
    page.append(&note("Regular Quit keeps persistent terminal sessions alive. Use the menu's Quit and End Grove Sessions to stop them."));
    page
}
