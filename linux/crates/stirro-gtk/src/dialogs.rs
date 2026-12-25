//! Dialogs: the folder picker, confirmations, error messages, text entry
//! (branch names, tab names, clone URLs), worktree removal with optional
//! branch deletion, and the stirro.json import review. Built on GTK 4.14
//! FileDialog and AlertDialog, and small modal windows.
use gtk::prelude::*;
use std::rc::Rc;
use stirro_core::git::branch_name_problem;
use stirro_core::state::ScriptRecord;

/// Asks for a folder. None when the user cancels.
pub async fn choose_folder(parent: &gtk::Window, title: &str) -> Option<String> {
    let dialog = gtk::FileDialog::builder().title(title).modal(true).build();
    dialog.select_folder_future(Some(parent)).await.ok().and_then(|file| file.path()).map(|path| path.to_string_lossy().into_owned())
}

/// A confirmation with Cancel (the default) and `confirm_label`. True only for the confirm button.
pub async fn confirm(parent: &gtk::Window, message: &str, detail: &str, confirm_label: &str) -> bool {
    matches!(choose(parent, message, detail, &["Cancel", confirm_label]).await, Some(1))
}

/// A message with several buttons; the first is Cancel and the default. Returns the chosen index.
pub async fn choose(parent: &gtk::Window, message: &str, detail: &str, buttons: &[&str]) -> Option<usize> {
    let dialog = gtk::AlertDialog::builder().modal(true).message(message).detail(detail).buttons(buttons).cancel_button(0).default_button(0).build();
    dialog.choose_future(Some(parent)).await.ok().map(|index| index as usize)
}

/// Shows a message with a next step. `title` names the problem (stirro-core's `dialog_title`); Escape closes it.
pub async fn error(parent: &gtk::Window, title: &str, detail: &str) {
    let dialog = gtk::AlertDialog::builder().modal(true).message(title).detail(detail).buttons(["Close"]).cancel_button(0).default_button(0).build();
    let _ = dialog.choose_future(Some(parent)).await;
}

/// A hidden label for a validation problem, in the error colour of the current theme.
pub fn problem_label() -> gtk::Label {
    let label = gtk::Label::builder().xalign(0.0).wrap(true).visible(false).build();
    label.add_css_class("tone-error");
    label
}

/// The shape every Stirro dialog shares (StirroDialog on the Mac): a header with an optional icon, the
/// title and an optional subtitle; the body; and a raised footer with the buttons at the end.
/// The window keeps `title` as its title, and Escape closes it.
pub struct Frame {
    pub window: gtk::Window,
    pub body: gtk::Box,
    pub footer: gtk::Box,
}

/// An icon for the dialog header: its name, and whether it is an error (red) rather than primary.
pub type Icon<'a> = Option<(&'a str, bool)>;

pub fn frame(parent: &gtk::Window, title: &str, subtitle: Option<&str>, icon: Icon<'_>, width: i32) -> Frame {
    let window = gtk::Window::builder().transient_for(parent).modal(true).title(title).default_width(width).build();
    window.add_css_class("stirro-dialog");
    // The header below is the title bar: drag it to move the window.
    window.set_titlebar(Some(&gtk::Box::builder().visible(false).build()));
    let header = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    header.add_css_class("stirro-dialog-header");
    if let Some((name, error)) = icon {
        let image = gtk::Image::builder().icon_name(name).pixel_size(20).valign(gtk::Align::Center).build();
        image.add_css_class("stirro-dialog-icon");
        crate::window::set_class(&image, "error", error);
        header.append(&image);
    }
    let titles = gtk::Box::new(gtk::Orientation::Vertical, 2);
    let heading = gtk::Label::builder().label(title).xalign(0.0).wrap(true).build();
    heading.add_css_class("stirro-headline");
    titles.append(&heading);
    if let Some(subtitle) = subtitle {
        let label = gtk::Label::builder().label(subtitle).xalign(0.0).wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).build();
        label.add_css_class("stirro-body-sm");
        label.add_css_class("stirro-quiet");
        titles.append(&label);
    }
    header.append(&titles);
    let body = gtk::Box::new(gtk::Orientation::Vertical, 12);
    body.add_css_class("stirro-dialog-body");
    let footer = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    footer.add_css_class("stirro-dialog-footer");
    footer.append(&gtk::Box::builder().hexpand(true).build());
    let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
    content.append(&gtk::WindowHandle::builder().child(&header).build());
    content.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
    content.append(&body);
    content.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
    content.append(&footer);
    window.set_child(Some(&content));
    let shortcuts = gtk::ShortcutController::new();
    if let Some(trigger) = gtk::ShortcutTrigger::parse_string("Escape") {
        shortcuts.add_shortcut(gtk::Shortcut::new(Some(trigger), Some(gtk::NamedAction::new("window.close"))));
    }
    window.add_controller(shortcuts);
    Frame { window, body, footer }
}

/// Body text: `class` is stirro-body-sm, stirro-mono-sm, stirro-label-sm and so on; it is quiet unless `strong`.
fn text(label: &str, class: &str, strong: bool) -> gtk::Label {
    let text = gtk::Label::builder().label(label).xalign(0.0).wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).build();
    text.add_css_class(class);
    if !strong {
        text.add_css_class("stirro-quiet");
    }
    text
}

/// Cancel and the confirm button in the footer. The confirm button is primary, or red when `destructive`.
fn buttons(footer: &gtk::Box, cancel_label: &str, confirm_label: &str, destructive: bool) -> (gtk::Button, gtk::Button) {
    let cancel = gtk::Button::with_label(cancel_label);
    let confirm = gtk::Button::with_label(confirm_label);
    confirm.add_css_class(if destructive { "destructive-action" } else { "suggested-action" });
    footer.append(&cancel);
    footer.append(&confirm);
    (cancel, confirm)
}

/// A modal list of every shortcut in two aligned columns, closed by Escape or Close.
pub fn shortcuts(parent: &gtk::Window, rows: &[(&str, &str)]) {
    let Frame { window, body, footer } = frame(parent, "Keyboard shortcuts", None, Some(("input-keyboard-symbolic", false)), 560);
    let grid = gtk::Grid::builder().row_spacing(6).column_spacing(24).build();
    for (index, (keys, what)) in rows.iter().enumerate() {
        let key = crate::window::key_chip(keys);
        key.set_halign(gtk::Align::Start);
        let action = gtk::Label::builder().label(*what).xalign(0.0).wrap(true).build();
        action.add_css_class("stirro-body-sm");
        grid.attach(&key, 0, index as i32, 1, 1);
        grid.attach(&action, 1, index as i32, 1, 1);
    }
    let scroller =
        gtk::ScrolledWindow::builder().child(&grid).propagate_natural_height(true).max_content_height(520).hscrollbar_policy(gtk::PolicyType::Never).build();
    body.append(&scroller);
    let close = gtk::Button::with_label("Close");
    {
        let window = window.clone();
        close.connect_clicked(move |_| window.close());
    }
    footer.append(&close);
    window.set_default_widget(Some(&close));
    window.present();
    close.grab_focus();
}

/// Checks entered text: a problem, or None when it is accepted.
pub type Validator = Rc<dyn Fn(&str) -> Option<String>>;

/// What a text-entry window asks for.
#[derive(Default)]
pub struct Entry<'a> {
    pub title: &'a str,
    pub subtitle: Option<String>,
    /// Text above the field.
    pub intro: &'a str,
    /// A label just above the field (the field's accessible name stays `accessible`).
    pub field: Option<&'a str>,
    /// Quiet lines below the field: text and its class (stirro-body-sm or stirro-mono-sm).
    pub notes: Vec<(String, &'static str)>,
    pub placeholder: &'a str,
    pub initial: &'a str,
    pub button: &'a str,
    pub accessible: &'a str,
}

/// A modal window with one text field, validated while typing. Enter or the button submits it;
/// Escape closes the window. `validate` returns a problem, or None when the text is accepted;
/// empty text is never submitted.
pub fn text_entry(parent: &gtk::Window, spec: Entry<'_>, validate: Validator, on_submit: impl Fn(String) + 'static) {
    let Frame { window, body, footer } = frame(parent, spec.title, spec.subtitle.as_deref(), None, 448);
    if !spec.intro.is_empty() {
        body.append(&text(spec.intro, "stirro-body-sm", true));
    }
    let entry = gtk::Entry::builder().placeholder_text(spec.placeholder).text(spec.initial).activates_default(true).build();
    entry.update_property(&[gtk::accessible::Property::Label(spec.accessible)]);
    let problem = problem_label();
    problem.add_css_class("stirro-body-sm");
    let field = gtk::Box::new(gtk::Orientation::Vertical, 4);
    if let Some(label) = spec.field {
        let label = gtk::Label::builder().label(label).xalign(0.0).mnemonic_widget(&entry).build();
        label.add_css_class("stirro-label");
        field.append(&label);
    }
    field.append(&entry);
    field.append(&problem);
    body.append(&field);
    for (note, class) in &spec.notes {
        body.append(&text(note, class, false));
    }
    let (cancel, submit_button) = buttons(&footer, "Cancel", spec.button, false);
    window.set_default_widget(Some(&submit_button));

    let check = {
        let (submit_button, problem, entry, validate) = (submit_button.clone(), problem.clone(), entry.clone(), validate.clone());
        move || {
            let text = entry.text().to_string();
            let message = validate(&text);
            problem.set_label(message.as_deref().unwrap_or(""));
            problem.set_visible(message.is_some());
            submit_button.set_sensitive(!text.trim().is_empty() && message.is_none());
        }
    };
    check();
    entry.connect_changed(move |_| check());
    let on_submit: Rc<dyn Fn(String)> = Rc::new(on_submit);
    let submit = {
        let (window, entry) = (window.clone(), entry.clone());
        move || {
            let text = entry.text().to_string();
            if !text.trim().is_empty() && validate(&text).is_none() {
                window.close();
                on_submit(text);
            }
        }
    };
    let submit_click = submit.clone();
    submit_button.connect_clicked(move |_| submit_click());
    entry.connect_activate(move |_| submit());
    {
        let window = window.clone();
        cancel.connect_clicked(move |_| window.close());
    }
    window.present();
    entry.grab_focus();
}

/// The "New worktree" window: a branch name validated while typing, in `repository`, from `base`.
pub fn branch_entry(parent: &gtk::Window, repository: &str, base: &str, on_submit: impl Fn(String) + 'static) {
    let spec = Entry {
        title: "New worktree",
        subtitle: Some(format!("Repository: {repository}")),
        field: Some("Branch name"),
        notes: vec![
            (
                "Creates a new branch from the configured base reference in a sibling .stirro-worktrees folder. A branch that already exists, here or on a remote, is opened instead. Your current files stay in place.".into(),
                "stirro-body-sm",
            ),
            (format!("Base: {base}"), "stirro-mono-sm"),
        ],
        placeholder: "feature/my-next-idea",
        button: "Create worktree",
        accessible: "Branch name",
        ..Default::default()
    };
    text_entry(parent, spec, Rc::new(branch_name_problem), on_submit);
}

/// What the removal window shows about a worktree.
pub struct Removal {
    pub path: String,
    pub branch: String,
    /// Commits its upstream lacks (None without an upstream).
    pub unpushed: Option<usize>,
    /// Panes with a live program that will be stopped.
    pub running: usize,
    /// Ignored files and folders that are deleted with the checkout.
    pub ignored: Vec<String>,
}

/// "node_modules/, .env and 3 more", at most four names.
fn listed(names: &[String]) -> String {
    let shown = names.iter().take(4).cloned().collect::<Vec<_>>().join(", ");
    if names.len() > 4 {
        format!("{shown} and {} more", names.len() - 4)
    } else {
        shown
    }
}

/// The "Remove worktree?" window. Cancel has focus; Ctrl+Return or the button confirms. The
/// callback receives whether to delete the branch too (only offered for a named branch).
pub fn remove_worktree(parent: &gtk::Window, removal: Removal, on_confirm: impl Fn(bool) + 'static) {
    let Frame { window, body: content, footer } = frame(parent, "Remove worktree?", None, Some(("dialog-warning-symbolic", true)), 448);
    let name = std::path::Path::new(&removal.path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    content.append(&text(&format!("Remove worktree “{name}” ({})?", removal.branch), "stirro-body", true));
    let has_branch = removal.branch != "detached HEAD";
    let explanation = text("", "stirro-body-sm", false);
    content.append(&explanation);
    // Risks sit in a red box: removal ends sessions and can lose work. Orange means only "waiting for input".
    let risks = gtk::Box::new(gtk::Orientation::Vertical, 6);
    risks.add_css_class("stirro-error-box");
    let risk = |icon: &str, label: &gtk::Label| {
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let image = gtk::Image::builder().icon_name(icon).valign(gtk::Align::Start).build();
        row.append(&image);
        label.set_hexpand(true);
        row.append(label);
        risks.append(&row);
    };
    let unpushed = removal.unpushed.filter(|count| *count > 0);
    let unpushed_label = unpushed.map(|_| text("", "stirro-body-sm", true));
    if let Some(label) = &unpushed_label {
        risk("go-up-symbolic", label);
    }
    if removal.running > 0 {
        let plural = if removal.running == 1 { " has" } else { "s have" };
        risk(
            "media-playback-start-symbolic",
            &text(&format!("{} pane{plural} a running program — its session will be ended.", removal.running), "stirro-body-sm", true),
        );
    }
    if !removal.ignored.is_empty() {
        let label = text(&format!("Files that Git ignores are deleted too: {}.", listed(&removal.ignored)), "stirro-body-sm", true);
        label.set_tooltip_text(Some(&removal.ignored.iter().take(40).cloned().collect::<Vec<_>>().join("\n")));
        risk("user-trash-symbolic", &label);
    }
    if risks.first_child().is_some() {
        content.append(&risks);
    }
    let delete = gtk::CheckButton::with_label("Also delete the branch if it is merged");
    delete.set_tooltip_text(Some("Runs git branch -d after removing the worktree. A branch with unmerged commits is always kept."));
    delete.set_visible(has_branch);
    content.append(&delete);
    content.append(&text("Changed and new files block removal and are never deleted.", "stirro-label-sm", false));
    let (cancel, confirm) = buttons(&footer, "Cancel", "Remove Worktree", true);
    confirm.set_tooltip_text(Some("Remove the worktree (Ctrl+Return)"));

    let describe = {
        let (explanation, delete, unpushed_label, branch) = (explanation.clone(), delete.clone(), unpushed_label.clone(), removal.branch.clone());
        move || {
            let deleting = delete.is_active() && delete.is_visible();
            explanation.set_label(&if deleting {
                format!("The checkout and the branch “{branch}” are deleted. If the branch has commits that are not merged, Git keeps it and Stirro tells you.")
            } else {
                format!("The checkout is deleted. The branch “{branch}” and its commits are kept.")
            });
            if let (Some(label), Some(count)) = (&unpushed_label, unpushed) {
                let plural = if count == 1 { "" } else { "s" };
                label.set_label(&if deleting {
                    format!("{count} unpushed commit{plural} — the branch will be kept because it is not merged.")
                } else {
                    format!("{count} unpushed commit{plural} — the branch is kept, but not backed up remotely.")
                });
            }
        }
    };
    describe();
    delete.connect_toggled(move |_| describe());
    let on_confirm = Rc::new(on_confirm);
    let finish = {
        let (window, delete, on_confirm) = (window.clone(), delete.clone(), on_confirm.clone());
        move || {
            let deleting = delete.is_active() && delete.is_visible();
            window.close();
            on_confirm(deleting);
        }
    };
    let click = finish.clone();
    confirm.connect_clicked(move |_| click());
    let keys = gtk::EventControllerKey::new();
    keys.connect_key_pressed(move |_, key, _, modifiers| {
        if (key == gtk::gdk::Key::Return || key == gtk::gdk::Key::KP_Enter) && modifiers.contains(gtk::gdk::ModifierType::CONTROL_MASK) {
            finish();
            return gtk::glib::Propagation::Stop;
        }
        gtk::glib::Propagation::Proceed
    });
    window.add_controller(keys);
    {
        let window = window.clone();
        cancel.connect_clicked(move |_| window.close());
    }
    window.present();
    cancel.grab_focus();
}

/// The review shown before importing a repository's stirro.json: every command, with Setup scripts marked.
pub fn import_review(parent: &gtk::Window, root: &str, scripts: Vec<ScriptRecord>, on_import: impl Fn(Vec<ScriptRecord>) + 'static) {
    let Frame { window, body: content, footer } = frame(parent, "Import repository scripts?", Some(root), Some(("document-open-symbolic", false)), 560);
    content.append(&text(
        "Review every command. Import replaces this repository's saved scripts. Setup scripts run automatically each time Stirro creates a worktree in this repository; others run only when chosen.",
        "stirro-body-sm",
        true,
    ));
    let list = gtk::Box::new(gtk::Orientation::Vertical, 10);
    for script in &scripts {
        let card = gtk::Box::new(gtk::Orientation::Vertical, 4);
        card.add_css_class("stirro-script-card");
        let name = gtk::Label::builder().label(&script.name).xalign(0.0).build();
        name.add_css_class("stirro-title");
        card.append(&name);
        if script.kind == "setup" {
            card.append(&text("Runs automatically on new worktrees", "stirro-label-sm", false));
        }
        let command = gtk::Label::builder()
            .label(if script.command.is_empty() { "(command not configured)" } else { script.command.as_str() })
            .xalign(0.0)
            .wrap(true)
            .wrap_mode(gtk::pango::WrapMode::WordChar)
            .selectable(true)
            .build();
        command.add_css_class("stirro-mono-sm");
        card.append(&command);
        list.append(&card);
    }
    if scripts.is_empty() {
        list.append(&text("stirro.json lists no scripts. Importing removes this repository's saved scripts.", "stirro-body-sm", true));
    }
    let scroller = gtk::ScrolledWindow::builder().child(&list).min_content_height(240).vexpand(true).hscrollbar_policy(gtk::PolicyType::Never).build();
    content.append(&scroller);
    let (cancel, import) = buttons(&footer, "Cancel", "Import Scripts", false);
    {
        let window = window.clone();
        cancel.connect_clicked(move |_| window.close());
    }
    {
        let window = window.clone();
        import.connect_clicked(move |_| {
            window.close();
            on_import(scripts.clone());
        });
    }
    window.set_default_height(460);
    window.present();
    cancel.grab_focus();
}
