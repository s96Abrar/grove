//! Dialogs: the folder picker, confirmations, error messages and the modal
//! "New worktree" window. Built on GTK 4.14 FileDialog and AlertDialog.
use grove_core::git::branch_name_problem;
use gtk::prelude::*;
use std::rc::Rc;

/// Asks for a folder. None when the user cancels.
pub async fn choose_folder(parent: &gtk::Window) -> Option<String> {
    let dialog = gtk::FileDialog::builder().title("Add a repository or folder").modal(true).build();
    dialog.select_folder_future(Some(parent)).await.ok().and_then(|file| file.path()).map(|path| path.to_string_lossy().into_owned())
}

/// A confirmation with Cancel (the default) and `confirm_label`. True only for the confirm button.
pub async fn confirm(parent: &gtk::Window, message: &str, detail: &str, confirm_label: &str) -> bool {
    let dialog =
        gtk::AlertDialog::builder().modal(true).message(message).detail(detail).buttons(["Cancel", confirm_label]).cancel_button(0).default_button(0).build();
    matches!(dialog.choose_future(Some(parent)).await, Ok(1))
}

/// Shows a message with a next step. `title` names the problem (grove-core's `dialog_title`); Escape closes it.
pub async fn error(parent: &gtk::Window, title: &str, detail: &str) {
    let dialog = gtk::AlertDialog::builder().modal(true).message(title).detail(detail).buttons(["Close"]).cancel_button(0).default_button(0).build();
    let _ = dialog.choose_future(Some(parent)).await;
}

/// Markup for the branch-name problem: a light colour that reads on the dark theme.
pub fn problem_markup(message: &str) -> String {
    format!("<span foreground=\"#ffb4a2\">{}</span>", gtk::glib::markup_escape_text(message))
}

/// Every shortcut in two aligned columns (a grid, not padded text), in a modal window closed by Escape or Close.
pub fn shortcuts(parent: &gtk::Window, rows: &[(&str, &str)]) {
    let window = gtk::Window::builder().transient_for(parent).modal(true).title("Keyboard shortcuts").default_width(520).build();
    let grid = gtk::Grid::builder().row_spacing(6).column_spacing(24).margin_start(16).margin_end(16).margin_top(16).margin_bottom(8).build();
    for (index, (keys, what)) in rows.iter().enumerate() {
        let key = gtk::Label::builder().label(*keys).xalign(0.0).build();
        key.add_css_class("monospace");
        let action = gtk::Label::builder().label(*what).xalign(0.0).wrap(true).build();
        grid.attach(&key, 0, index as i32, 1, 1);
        grid.attach(&action, 1, index as i32, 1, 1);
    }
    let close = gtk::Button::with_label("Close");
    close.set_halign(gtk::Align::End);
    close.set_margin_end(16);
    close.set_margin_bottom(16);
    {
        let window = window.clone();
        close.connect_clicked(move |_| window.close());
    }
    let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
    content.append(&grid);
    content.append(&close);
    window.set_child(Some(&content));
    let shortcuts = gtk::ShortcutController::new();
    if let Some(trigger) = gtk::ShortcutTrigger::parse_string("Escape") {
        shortcuts.add_shortcut(gtk::Shortcut::new(Some(trigger), Some(gtk::NamedAction::new("window.close"))));
    }
    window.add_controller(shortcuts);
    window.present();
}

/// A modal window that asks for a branch name. The name is validated while
/// typing; Enter or Create submits it, and Escape closes the window.
pub fn branch_entry(parent: &gtk::Window, on_submit: impl Fn(String) + 'static) {
    let window = gtk::Window::builder().transient_for(parent).modal(true).title("New worktree").default_width(420).build();
    let content = gtk::Box::new(gtk::Orientation::Vertical, 8);
    content.set_margin_start(16);
    content.set_margin_end(16);
    content.set_margin_top(16);
    content.set_margin_bottom(16);
    let intro = gtk::Label::builder().label("Create a branch with its own checkout, from HEAD.").xalign(0.0).wrap(true).build();
    let entry = gtk::Entry::builder().placeholder_text("branch-name").activates_default(true).build();
    entry.update_property(&[gtk::accessible::Property::Label("Branch name")]);
    let problem = gtk::Label::builder().xalign(0.0).wrap(true).visible(false).build();
    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    buttons.set_halign(gtk::Align::End);
    let cancel = gtk::Button::with_label("Cancel");
    let create = gtk::Button::with_label("Create worktree");
    create.add_css_class("suggested-action");
    create.set_sensitive(false);
    buttons.append(&cancel);
    buttons.append(&create);
    content.append(&intro);
    content.append(&entry);
    content.append(&problem);
    content.append(&buttons);
    window.set_child(Some(&content));
    window.set_default_widget(Some(&create));

    let validate = {
        let create = create.clone();
        let problem = problem.clone();
        let entry = entry.clone();
        move || {
            let text = entry.text().to_string();
            let message = branch_name_problem(&text);
            problem.set_markup(&problem_markup(message.as_deref().unwrap_or("")));
            problem.set_visible(message.is_some());
            create.set_sensitive(!text.is_empty() && message.is_none());
        }
    };
    entry.connect_changed(move |_| validate());

    let on_submit: Rc<dyn Fn(String)> = Rc::new(on_submit);
    let submit = {
        let window = window.clone();
        let entry = entry.clone();
        let on_submit = on_submit.clone();
        move || {
            let branch = entry.text().to_string();
            if !branch.is_empty() && branch_name_problem(&branch).is_none() {
                window.close();
                on_submit(branch);
            }
        }
    };
    let submit_button = submit.clone();
    create.connect_clicked(move |_| submit_button());
    entry.connect_activate(move |_| submit());
    {
        let window = window.clone();
        cancel.connect_clicked(move |_| window.close());
    }

    let shortcuts = gtk::ShortcutController::new();
    if let Some(trigger) = gtk::ShortcutTrigger::parse_string("Escape") {
        shortcuts.add_shortcut(gtk::Shortcut::new(Some(trigger), Some(gtk::NamedAction::new("window.close"))));
    }
    window.add_controller(shortcuts);
    window.present();
    entry.grab_focus();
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
