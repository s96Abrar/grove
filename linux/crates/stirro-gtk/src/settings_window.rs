//! Settings (Ctrl+,): a section list (General, Appearance, Terminal, Scripts,
//! Performance, Shortcuts) beside the section's cards. Every change is saved
//! at once through `App::update_settings`, the workspace, or the main window's
//! actions (Show archived worktrees and the performance profile, so the header
//! and the menus stay in step).
use crate::app::App;
use gtk::glib;
use gtk::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;
use stirro_core::open_target;
use stirro_core::performance::{self, PROFILES};
use stirro_core::scripts::{self, ICONS, KINDS, PRESETS, TINTS};
use stirro_core::settings::{self, APPEARANCES, MAX_FONT_SIZE, MIN_FONT_SIZE};
use stirro_core::state::{Id, ScriptRecord};

/// The sections, in order: name, icon and the line under the page title.
const SECTIONS: [(&str, &str, &str); 6] = [
    ("General", "preferences-system-symbolic", "Worktrees, the sidebar, waiting-for-input alerts and GitHub."),
    ("Appearance", "applications-graphics-symbolic", "The colour theme of the window and terminals."),
    ("Terminal", "utilities-terminal-symbolic", "The terminal font, and sessions that outlive Stirro."),
    ("Scripts", "media-playback-start-symbolic", "Saved commands for the Scripts menu, and Setup scripts for new worktrees."),
    ("Performance", "power-profile-balanced-symbolic", "How often Stirro looks at your worktrees, and how much it animates."),
    ("Shortcuts", "input-keyboard-symbolic", "Every keyboard shortcut."),
];
pub const GENERAL: u32 = 0;
pub const SCRIPTS: u32 = 3;

thread_local! {
    static OPEN: RefCell<Option<(glib::WeakRef<gtk::Window>, glib::WeakRef<gtk::ListBox>)>> = const { RefCell::new(None) };
}

/// Opens Settings on section `page` (see `SECTIONS`), or brings the open window forward.
pub fn open(app: &Rc<App>, page: u32) {
    let existing = OPEN.with(|open| open.borrow().as_ref().and_then(|(window, nav)| Some((window.upgrade()?, nav.upgrade()?))));
    if let Some((window, nav)) = existing {
        nav.select_row(nav.row_at_index(page as i32).as_ref());
        window.present();
        return;
    }
    let parent = app.gtk_window();
    let window = gtk::Window::builder().transient_for(&parent).title("Settings").default_width(820).default_height(640).build();
    window.add_css_class("stirro-settings");
    // The main window's actions, so Show archived worktrees and the profile stay in step with it.
    if let Some(main) = parent.downcast_ref::<gtk::ApplicationWindow>() {
        window.insert_action_group("win", Some(main));
    }
    let stack = gtk::Stack::builder().hexpand(true).transition_type(gtk::StackTransitionType::None).build();
    let pages: [gtk::Box; 6] = [general(app), appearance(app), terminal(app), scripts_page(app), performance_page(), help()];
    let nav = gtk::ListBox::new();
    nav.update_property(&[gtk::accessible::Property::Label("Settings sections")]);
    for (index, ((name, icon, description), content)) in SECTIONS.iter().zip(pages).enumerate() {
        let page = page_box();
        let title = gtk::Label::builder().label(*name).xalign(0.0).build();
        title.add_css_class("stirro-headline");
        page.append(&title);
        page.append(&note(description));
        page.append(&content);
        let scroller = scrolled(&page);
        stack.add_named(&scroller, Some(&index.to_string()));
        let row_content = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        row_content.append(&gtk::Image::from_icon_name(icon));
        row_content.append(&gtk::Label::new(Some(name)));
        nav.append(&gtk::ListBoxRow::builder().child(&row_content).build());
    }
    {
        let stack = stack.clone();
        nav.connect_row_selected(move |_, row| {
            if let Some(row) = row {
                stack.set_visible_child_name(&row.index().to_string());
            }
        });
    }
    nav.select_row(nav.row_at_index(page as i32).as_ref());
    let heading = gtk::Label::builder().label("Preferences").xalign(0.0).build();
    heading.add_css_class("stirro-title");
    heading.add_css_class("stirro-settings-heading");
    let side = gtk::Box::new(gtk::Orientation::Vertical, 0);
    side.add_css_class("stirro-settings-nav");
    side.set_size_request(208, -1);
    side.append(&heading);
    side.append(&nav);
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    content.append(&side);
    content.append(&stack);
    window.set_child(Some(&content));
    let shortcuts = gtk::ShortcutController::new();
    if let Some(trigger) = gtk::ShortcutTrigger::parse_string("Escape") {
        shortcuts.add_shortcut(gtk::Shortcut::new(Some(trigger), Some(gtk::NamedAction::new("window.close"))));
    }
    window.add_controller(shortcuts);
    OPEN.with(|open| *open.borrow_mut() = Some((window.downgrade(), nav.downgrade())));
    window.present();
    if let Some(row) = nav.row_at_index(page as i32) {
        row.grab_focus();
    }
}

fn scrolled(child: &impl IsA<gtk::Widget>) -> gtk::ScrolledWindow {
    gtk::ScrolledWindow::builder().child(child).hscrollbar_policy(gtk::PolicyType::Never).vexpand(true).build()
}

fn page_box() -> gtk::Box {
    gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(12).margin_start(32).margin_end(32).margin_top(24).margin_bottom(24).build()
}

fn note(text: &str) -> gtk::Label {
    let label = gtk::Label::builder().label(text).xalign(0.0).wrap(true).build();
    label.add_css_class("stirro-body-sm");
    label.add_css_class("stirro-quiet");
    label
}

/// A group of rows on a raised card, with an optional small heading above it.
fn card(heading: Option<&str>, rows: &[gtk::Widget]) -> gtk::Box {
    let group = gtk::Box::new(gtk::Orientation::Vertical, 6);
    if let Some(heading) = heading {
        let label = gtk::Label::builder().label(heading.to_uppercase()).xalign(0.0).build();
        label.add_css_class("stirro-label-sm");
        label.add_css_class("stirro-quiet");
        group.append(&label);
    }
    let card = gtk::Box::new(gtk::Orientation::Vertical, 0);
    card.add_css_class("stirro-card");
    for row in rows {
        card.append(row);
    }
    group.append(&card);
    group
}

/// A card row: a title with an optional explanation under it, and the control at the end.
fn row(label: &str, subtitle: Option<&str>, widget: &impl IsA<gtk::Widget>) -> gtk::Widget {
    let text = gtk::Box::new(gtk::Orientation::Vertical, 2);
    text.set_hexpand(true);
    text.set_valign(gtk::Align::Center);
    let title = gtk::Label::builder().label(label).xalign(0.0).wrap(true).build();
    title.add_css_class("stirro-body");
    text.append(&title);
    if let Some(subtitle) = subtitle {
        text.append(&note(subtitle));
    }
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 16);
    row.add_css_class("stirro-card-row");
    row.append(&text);
    widget.set_valign(gtk::Align::Center);
    row.append(widget);
    row.upcast()
}

fn switch(
    app: &Rc<App>,
    value: bool,
    label: &str,
    subtitle: Option<&str>,
    set: impl Fn(&mut settings::Settings, bool) + 'static,
) -> (gtk::Widget, gtk::Switch) {
    let toggle = gtk::Switch::builder().active(value).build();
    toggle.update_property(&[gtk::accessible::Property::Label(label)]);
    let weak = Rc::downgrade(app);
    toggle.connect_active_notify(move |toggle| {
        if let Some(app) = weak.upgrade() {
            let active = toggle.is_active();
            app.update_settings(|settings| set(settings, active));
        }
    });
    (row(label, subtitle, &toggle), toggle)
}

fn general(app: &Rc<App>) -> gtk::Box {
    let current = app.settings.borrow().clone();
    let page = gtk::Box::new(gtk::Orientation::Vertical, 20);

    // Remembered in settings.json; the action keeps the sidebar and this switch in step.
    let archived = gtk::Switch::builder().action_name("win.show-archived").build();
    archived.update_property(&[gtk::accessible::Property::Label("Show archived worktrees")]);
    let (triage, _) = switch(
        app,
        current.triage_sort,
        "Sort worktrees by attention",
        Some("Failed and waiting worktrees first, then completed and running ones."),
        |s, v| s.triage_sort = v,
    );
    let (compact, _) = switch(app, current.compact_sidebar, "Compact sidebar", Some("Smaller rows without the change counts."), |s, v| s.compact_sidebar = v);
    page.append(&card(
        Some("Sidebar"),
        &[
            row("Show archived worktrees", Some("List archived worktrees in the sidebar, marked as archived. Stirro remembers this."), &archived),
            triage,
            compact,
        ],
    ));

    let base = gtk::Entry::builder().text(&current.base_ref).width_chars(18).build();
    base.add_css_class("stirro-mono");
    base.update_property(&[gtk::accessible::Property::Label("New worktree base reference")]);
    let base_problem = crate::dialogs::problem_label();
    base_problem.add_css_class("stirro-body-sm");
    let weak = Rc::downgrade(app);
    let problem = base_problem.clone();
    base.connect_changed(move |entry| {
        let text = entry.text().to_string();
        let issue = settings::base_ref_problem(&text);
        problem.set_label(issue.unwrap_or(""));
        problem.set_visible(issue.is_some());
        if let (Some(app), None) = (weak.upgrade(), issue) {
            app.update_settings(|settings| settings.base_ref = text);
        }
    });
    let base_field = gtk::Box::new(gtk::Orientation::Vertical, 4);
    base_field.append(&base);
    base_field.append(&base_problem);
    let (fetch, _) = switch(
        app,
        current.fetch_before_create,
        "Fetch before creating worktrees",
        Some("Runs git fetch --prune first; a stalled transfer (below 1 KB/s for a minute) stops, and Cancel stops it at once."),
        |s, v| s.fetch_before_create = v,
    );
    let path = std::env::var("PATH").unwrap_or_default();
    let labels: Vec<String> = open_target::ALL
        .iter()
        .map(|target| if open_target::available(*target, &path) { target.title().to_string() } else { format!("{} (not installed)", target.title()) })
        .collect();
    let label_refs: Vec<&str> = labels.iter().map(String::as_str).collect();
    let open_in = gtk::DropDown::from_strings(&label_refs);
    open_in.update_property(&[gtk::accessible::Property::Label("Open worktrees in")]);
    open_in.set_selected(open_target::ALL.iter().position(|target| target.id() == current.open_application).unwrap_or(0) as u32);
    let weak = Rc::downgrade(app);
    open_in.connect_selected_notify(move |dropdown| {
        if let (Some(app), Some(target)) = (weak.upgrade(), open_target::ALL.get(dropdown.selected() as usize)) {
            app.update_settings(|settings| settings.open_application = target.id().to_string());
        }
    });
    page.append(&card(
        Some("Worktrees"),
        &[
            row("New worktree base reference", Some("The branch, tag or commit new worktrees start from."), &base_field),
            fetch,
            row("Open worktrees in", None, &open_in),
        ],
    ));

    let (detect, detect_switch) = switch(
        app,
        current.detect_awaiting_input,
        "Show when a terminal needs you: a question, or an agent that finished",
        Some("Every second Stirro reads the last lines of each terminal on this computer to spot prompts such as “Do you want to proceed?” or “(y/n)”. Nothing is stored or sent."),
        |s, v| s.detect_awaiting_input = v,
    );
    let (notify, notify_switch) = switch(
        app,
        current.notify_awaiting_input,
        "Notify me when a worktree needs an answer, is finished or failed",
        Some("A desktop notification names the branch and repository, never terminal text. It is not shown for the worktree in front of you. Mute a worktree from its sidebar menu."),
        |s, v| s.notify_awaiting_input = v,
    );
    notify_switch.set_sensitive(current.detect_awaiting_input);
    detect_switch.connect_active_notify(move |toggle| notify_switch.set_sensitive(toggle.is_active()));
    page.append(&card(Some("Waiting for input"), &[detect, notify]));

    let (github, github_switch) = switch(app, current.github_enabled, "Enable GitHub CLI integration", None, |s, v| s.github_enabled = v);
    let (pull_requests, pull_switch) = switch(
        app,
        current.show_pull_request_status,
        "Show pull request status in the sidebar",
        Some("Runs gh pr view for each worktree's branch about every five minutes while Stirro is active. Results stay in memory. Uses your local gh sign-in; Stirro has no account, analytics, telemetry or activation."),
        |s, v| s.show_pull_request_status = v,
    );
    pull_switch.set_sensitive(current.github_enabled);
    github_switch.connect_active_notify(move |toggle| pull_switch.set_sensitive(toggle.is_active()));
    page.append(&card(Some("GitHub"), &[github, pull_requests]));

    let reset = gtk::Button::with_label("Reset Workspace Metadata…");
    reset.add_css_class("destructive-action");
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
    let reset_note = if app.workspace.borrow().storage_blocked() {
        "The saved workspace needs recovery."
    } else {
        "Forgets saved repositories, scripts and terminal layouts. Files and Git worktrees are kept."
    };
    let reset_row = row("Reset workspace metadata", Some(reset_note), &reset);
    if app.workspace.borrow().storage_blocked() {
        reset_row.add_css_class("blocked");
    }
    page.append(&card(Some("Workspace"), &[reset_row]));
    page
}

fn appearance(app: &Rc<App>) -> gtk::Box {
    let current = app.settings.borrow().clone();
    let theme = gtk::DropDown::from_strings(&APPEARANCES.map(|(_, label)| label));
    theme.update_property(&[gtk::accessible::Property::Label("Appearance")]);
    theme.set_selected(APPEARANCES.iter().position(|(id, _)| *id == current.appearance).unwrap_or(0) as u32);
    let weak = Rc::downgrade(app);
    theme.connect_selected_notify(move |dropdown| {
        if let (Some(app), Some((id, _))) = (weak.upgrade(), APPEARANCES.get(dropdown.selected() as usize)) {
            app.update_settings(|settings| settings.appearance = id.to_string());
        }
    });
    let page = gtk::Box::new(gtk::Orientation::Vertical, 20);
    page.append(&card(None, &[row("Appearance", Some("Dark, Light, or follow the system's style."), &theme)]));
    page
}

fn terminal(app: &Rc<App>) -> gtk::Box {
    let current = app.settings.borrow().clone();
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
    let (persistent, _) = switch(
        app,
        current.persistent_terminals,
        "Keep terminal sessions alive with tmux",
        Some("New terminals use Stirro's own tmux server. Quitting detaches; reopening restores the sessions. Terminals already open keep their kind. STIRRO_TMUX=none turns tmux off for a run."),
        |s, v| s.persistent_terminals = v,
    );
    let page = gtk::Box::new(gtk::Orientation::Vertical, 20);
    page.append(&card(
        Some("Font"),
        &[
            row("Terminal font", None, &font),
            row("Terminal font size (points)", Some("Ctrl+= and Ctrl+- zoom on top of this size; Ctrl+0 resets the zoom."), &size),
        ],
    ));
    page.append(&card(Some("Sessions"), &[persistent]));
    page
}

/// The profile as a segmented control bound to the main window's `win.performance-profile`.
fn performance_page() -> gtk::Box {
    let segments = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    segments.add_css_class("stirro-switcher");
    segments.update_property(&[gtk::accessible::Property::Label("Performance profile")]);
    let mut group: Option<gtk::ToggleButton> = None;
    for profile in PROFILES {
        let button = gtk::ToggleButton::builder().label(profile.label()).action_name("win.performance-profile").build();
        button.set_action_target_value(Some(&profile.id().to_variant()));
        if let Some(first) = &group {
            button.set_group(Some(first));
        } else {
            group = Some(button.clone());
        }
        segments.append(&button);
    }
    let page = gtk::Box::new(gtk::Orientation::Vertical, 20);
    page.append(&card(None, &[row("Performance profile", Some(performance::EXPLANATION), &segments)]));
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
    let page = gtk::Box::new(gtk::Orientation::Vertical, 10);
    let header = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let title = gtk::Label::builder().label("Saved scripts").xalign(0.0).hexpand(true).build();
    title.add_css_class("stirro-label-sm");
    title.add_css_class("stirro-quiet");
    header.append(&title);
    let presets = gtk::MenuButton::builder().label("Add Preset").build();
    let preset_box = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let preset_popover = gtk::Popover::builder().child(&preset_box).build();
    presets.set_popover(Some(&preset_popover));
    header.append(&presets);
    let import = gtk::Button::with_label("Import stirro.json…");
    import.set_sensitive(app.workspace.borrow().selected_root().is_some());
    import.set_tooltip_text(Some("Review and import the selected repository's stirro.json"));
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
        note("Runs automatically in its own tab each time Stirro creates a worktree, for example to install dependencies. You can also run it by hand.");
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
    let editor_label = gtk::Label::builder().label("EDIT SCRIPT").xalign(0.0).build();
    editor_label.add_css_class("stirro-label-sm");
    editor_label.add_css_class("stirro-quiet");
    page.append(&editor_label);
    let editor_card = gtk::Box::new(gtk::Orientation::Vertical, 10);
    editor_card.add_css_class("stirro-card");
    editor_card.add_css_class("stirro-card-padded");
    editor_card.append(&editor.name);
    editor_card.append(&note("Shell command"));
    editor_card.append(&gtk::Frame::builder().child(&editor.command).build());
    editor_card.append(&row("Type", None, &editor.kind));
    editor_card.append(&editor.kind_note);
    editor_card.append(&row("Icon", None, &editor.icon));
    editor_card.append(&row("Colour", None, &editor.tint));
    editor_card.append(&editor.repository_only);
    editor_card.append(&editor.scope);
    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    buttons.append(&editor.save);
    buttons.append(&editor.cancel);
    editor_card.append(&buttons);
    page.append(&editor_card);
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
    let rows: Vec<gtk::Widget> = crate::SHORTCUTS.iter().map(|(keys, what)| row(what, None, &crate::window::key_chip(keys))).collect();
    let page = gtk::Box::new(gtk::Orientation::Vertical, 12);
    page.append(&card(None, &rows));
    page.append(&note("Run and Stop target the first Run-type script that applies. Find searches the focused terminal's text. Worktree numbers follow the sidebar order and skip hidden archived worktrees."));
    page.append(&note("Regular Quit keeps persistent terminal sessions alive. Use the menu's Quit and End Stirro Sessions to stop them."));
    page
}
