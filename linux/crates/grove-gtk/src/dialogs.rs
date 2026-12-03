//! Dialogs: the folder picker, confirmations, error messages, text entry
//! (branch names, tab names, clone URLs), worktree removal with optional
//! branch deletion, and the grove.json import review. Built on GTK 4.14
//! FileDialog and AlertDialog, and small modal windows.
use grove_core::git::branch_name_problem;
use grove_core::state::ScriptRecord;
use gtk::prelude::*;
use std::rc::Rc;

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

/// Shows a message with a next step. `title` names the problem (grove-core's `dialog_title`); Escape closes it.
pub async fn error(parent: &gtk::Window, title: &str, detail: &str) {
    let dialog = gtk::AlertDialog::builder().modal(true).message(title).detail(detail).buttons(["Close"]).cancel_button(0).default_button(0).build();
    let _ = dialog.choose_future(Some(parent)).await;
}

/// Markup for a validation problem: a light colour that reads on the dark theme.
pub fn problem_markup(message: &str) -> String {
    format!("<span foreground=\"#ffb4a2\">{}</span>", gtk::glib::markup_escape_text(message))
}

fn modal(parent: &gtk::Window, title: &str, width: i32) -> (gtk::Window, gtk::Box) {
    let window = gtk::Window::builder().transient_for(parent).modal(true).title(title).default_width(width).build();
    let content = gtk::Box::new(gtk::Orientation::Vertical, 8);
    content.set_margin_start(16);
    content.set_margin_end(16);
    content.set_margin_top(16);
    content.set_margin_bottom(16);
    window.set_child(Some(&content));
    let shortcuts = gtk::ShortcutController::new();
    if let Some(trigger) = gtk::ShortcutTrigger::parse_string("Escape") {
        shortcuts.add_shortcut(gtk::Shortcut::new(Some(trigger), Some(gtk::NamedAction::new("window.close"))));
    }
    window.add_controller(shortcuts);
    (window, content)
}

fn buttons(cancel_label: &str, confirm_label: &str, destructive: bool) -> (gtk::Box, gtk::Button, gtk::Button) {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    row.set_halign(gtk::Align::End);
    let cancel = gtk::Button::with_label(cancel_label);
    let confirm = gtk::Button::with_label(confirm_label);
    confirm.add_css_class(if destructive { "destructive-action" } else { "suggested-action" });
    row.append(&cancel);
    row.append(&confirm);
    (row, cancel, confirm)
}

/// A modal list of every shortcut in two aligned columns, closed by Escape or Close.
pub fn shortcuts(parent: &gtk::Window, rows: &[(&str, &str)]) {
    let (window, content) = modal(parent, "Keyboard shortcuts", 560);
    let grid = gtk::Grid::builder().row_spacing(6).column_spacing(24).build();
    for (index, (keys, what)) in rows.iter().enumerate() {
        let key = gtk::Label::builder().label(*keys).xalign(0.0).build();
        key.add_css_class("monospace");
        let action = gtk::Label::builder().label(*what).xalign(0.0).wrap(true).build();
        grid.attach(&key, 0, index as i32, 1, 1);
        grid.attach(&action, 1, index as i32, 1, 1);
    }
    let scroller = gtk::ScrolledWindow::builder().child(&grid).propagate_natural_height(true).max_content_height(560).build();
    let close = gtk::Button::with_label("Close");
    close.set_halign(gtk::Align::End);
    {
        let window = window.clone();
        close.connect_clicked(move |_| window.close());
    }
    content.append(&scroller);
    content.append(&close);
    window.present();
}

/// Checks entered text: a problem, or None when it is accepted.
pub type Validator = Rc<dyn Fn(&str) -> Option<String>>;

/// What a text-entry window asks for.
pub struct Entry<'a> {
    pub title: &'a str,
    pub intro: &'a str,
    pub placeholder: &'a str,
    pub initial: &'a str,
    pub button: &'a str,
    pub accessible: &'a str,
}

/// A modal window with one text field, validated while typing. Enter or the button submits it;
/// Escape closes the window. `validate` returns a problem, or None when the text is accepted;
/// empty text is never submitted.
pub fn text_entry(parent: &gtk::Window, spec: Entry<'_>, validate: Validator, on_submit: impl Fn(String) + 'static) {
    let (window, content) = modal(parent, spec.title, 440);
    let intro = gtk::Label::builder().label(spec.intro).xalign(0.0).wrap(true).build();
    let entry = gtk::Entry::builder().placeholder_text(spec.placeholder).text(spec.initial).activates_default(true).build();
    entry.update_property(&[gtk::accessible::Property::Label(spec.accessible)]);
    let problem = gtk::Label::builder().xalign(0.0).wrap(true).visible(false).build();
    let (row, cancel, submit_button) = buttons("Cancel", spec.button, false);
    content.append(&intro);
    content.append(&entry);
    content.append(&problem);
    content.append(&row);
    window.set_default_widget(Some(&submit_button));

    let check = {
        let (submit_button, problem, entry, validate) = (submit_button.clone(), problem.clone(), entry.clone(), validate.clone());
        move || {
            let text = entry.text().to_string();
            let message = validate(&text);
            problem.set_markup(&problem_markup(message.as_deref().unwrap_or("")));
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

/// The "New worktree" window: a branch name validated while typing.
pub fn branch_entry(parent: &gtk::Window, base_ref: &str, on_submit: impl Fn(String) + 'static) {
    let intro = format!("Create a branch with its own checkout, from {base_ref}, in a sibling .grove-worktrees folder. Your current files stay in place.");
    let spec =
        Entry { title: "New worktree", intro: &intro, placeholder: "feature/my-next-idea", initial: "", button: "Create worktree", accessible: "Branch name" };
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
}

/// The "Remove worktree?" window. Cancel has focus; Ctrl+Return or the button confirms. The
/// callback receives whether to delete the branch too (only offered for a named branch).
pub fn remove_worktree(parent: &gtk::Window, removal: Removal, on_confirm: impl Fn(bool) + 'static) {
    let (window, content) = modal(parent, "Remove worktree?", 460);
    let name = std::path::Path::new(&removal.path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let heading = gtk::Label::builder().label(format!("Remove worktree “{name}” ({})?", removal.branch)).xalign(0.0).wrap(true).build();
    heading.add_css_class("heading");
    content.append(&heading);
    let has_branch = removal.branch != "detached HEAD";
    let explanation = gtk::Label::builder().xalign(0.0).wrap(true).build();
    explanation.add_css_class("dim-label");
    content.append(&explanation);
    let warning = |text: String| {
        let label = gtk::Label::builder().label(text).xalign(0.0).wrap(true).build();
        label.add_css_class("warning");
        label
    };
    let unpushed = removal.unpushed.filter(|count| *count > 0);
    let unpushed_label = unpushed.map(|_| warning(String::new()));
    if let Some(label) = &unpushed_label {
        content.append(label);
    }
    if removal.running > 0 {
        let plural = if removal.running == 1 { " has" } else { "s have" };
        content.append(&warning(format!("{} pane{plural} a running program — its session will be ended.", removal.running)));
    }
    let delete = gtk::CheckButton::with_label("Also delete the branch if it is merged");
    delete.set_tooltip_text(Some("Runs git branch -d after removing the worktree. A branch with unmerged commits is always kept."));
    delete.set_visible(has_branch);
    content.append(&delete);
    let note = gtk::Label::builder().label("Uncommitted files block removal and are never deleted.").xalign(0.0).wrap(true).build();
    note.add_css_class("dim-label");
    note.add_css_class("caption");
    content.append(&note);
    let (row, cancel, confirm) = buttons("Cancel", "Remove Worktree", true);
    confirm.set_tooltip_text(Some("Remove the worktree (Ctrl+Return)"));
    content.append(&row);

    let describe = {
        let (explanation, delete, unpushed_label, branch) = (explanation.clone(), delete.clone(), unpushed_label.clone(), removal.branch.clone());
        move || {
            let deleting = delete.is_active() && delete.is_visible();
            explanation.set_label(&if deleting {
                format!("The checkout and the branch “{branch}” are deleted. If the branch has commits that are not merged, Git keeps it and Grove tells you.")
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

/// The review shown before importing a repository's grove.json: every command, with Setup scripts marked.
pub fn import_review(parent: &gtk::Window, root: &str, scripts: Vec<ScriptRecord>, on_import: impl Fn(Vec<ScriptRecord>) + 'static) {
    let (window, content) = modal(parent, "Import repository scripts?", 560);
    let heading = gtk::Label::builder().label(root).xalign(0.0).wrap(true).build();
    heading.add_css_class("caption");
    let intro = gtk::Label::builder()
        .label("Review every command. Import replaces this repository's saved scripts. Setup scripts run automatically each time Grove creates a worktree in this repository; others run only when chosen.")
        .xalign(0.0)
        .wrap(true)
        .build();
    content.append(&heading);
    content.append(&intro);
    let list = gtk::Box::new(gtk::Orientation::Vertical, 10);
    for script in &scripts {
        let name = gtk::Label::builder().label(&script.name).xalign(0.0).build();
        name.add_css_class("heading");
        list.append(&name);
        if script.kind == "setup" {
            let automatic = gtk::Label::builder().label("Runs automatically on new worktrees").xalign(0.0).build();
            automatic.add_css_class("warning");
            list.append(&automatic);
        }
        let command = gtk::Label::builder()
            .label(if script.command.is_empty() { "(command not configured)" } else { script.command.as_str() })
            .xalign(0.0)
            .wrap(true)
            .selectable(true)
            .build();
        command.add_css_class("monospace");
        list.append(&command);
    }
    if scripts.is_empty() {
        list.append(&gtk::Label::new(Some("grove.json lists no scripts. Importing removes this repository's saved scripts.")));
    }
    let scroller = gtk::ScrolledWindow::builder().child(&list).min_content_height(240).vexpand(true).build();
    content.append(&scroller);
    let (row, cancel, import) = buttons("Cancel", "Import Scripts", false);
    content.append(&row);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn problem_text_is_light_and_escaped() {
        let markup = problem_markup("Use <letters> only.");
        assert!(markup.contains("#ffb4a2"));
        assert!(markup.contains("&lt;letters&gt;"));
    }
}
