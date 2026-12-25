//! Stirro for Linux: a GTK 4 + VTE front end. The logic lives in stirro-core
//! (no GTK); this crate wires it to the screen. See docs/LINUX.md.
mod app;
#[cfg(feature = "latency-bench")]
mod bench;
mod changes;
mod dialogs;
mod files;
mod instance;
mod palette;
mod settings_window;
mod style;
mod terminal;
mod window;

use app::App;
use gtk::gio;
use gtk::glib;
use gtk::prelude::*;
use std::cell::RefCell;
use std::fmt::Write as _;
use std::rc::Rc;
use stirro_core::state::Id;

pub const APP_ID: &str = "io.github.s96abrar.Stirro";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Every shortcut, for the Keyboard Shortcuts window, Settings → Help and `--help`.
pub const SHORTCUTS: &[(&str, &str)] = &[
    ("Ctrl+Shift+O", "Add a repository or folder"),
    ("Ctrl+Shift+N", "New worktree"),
    ("Ctrl+Shift+Delete", "Remove the selected worktree (asks; the branch is kept unless you choose)"),
    ("Ctrl+Shift+T", "New terminal tab"),
    ("Ctrl+Shift+W", "Close the focused split, or the tab (asks first)"),
    ("Ctrl+PageDown / Up", "Next / previous tab"),
    ("Ctrl+Shift+D / E", "Split the terminal left / right, top / bottom"),
    ("Ctrl+1 … Ctrl+9", "Go to worktree 1–9 in sidebar order"),
    ("Ctrl+Shift+A", "Next worktree that needs attention"),
    ("Ctrl+Shift+P", "Command palette"),
    ("Ctrl+Shift+F", "Find in the terminal"),
    ("Ctrl+Shift+G", "Show or hide the Changes view"),
    ("Ctrl+Shift+B", "Show or hide the file browser"),
    ("Ctrl+Shift+R / X", "Run / stop the primary script"),
    ("Ctrl+Alt+C / B", "Copy the worktree path / branch name"),
    ("Ctrl+Shift+C / V", "Copy / paste"),
    ("Ctrl+= / Ctrl+- / Ctrl+0", "Zoom in / out / reset"),
    ("Ctrl+,", "Settings"),
    ("Ctrl+?", "This list"),
    ("Ctrl+Shift+Q", "Quit (tmux terminals keep running)"),
];

/// Window and application accelerators, set through GtkApplication.
pub const ACCELS: &[(&str, &[&str])] = &[
    ("win.add-repository", &["<Control><Shift>o"]),
    ("win.new-worktree", &["<Control><Shift>n"]),
    ("win.new-tab", &["<Control><Shift>t"]),
    ("win.close-tab", &["<Control><Shift>w"]),
    ("win.remove-worktree", &["<Control><Shift>Delete"]),
    ("win.next-attention", &["<Control><Shift>a"]),
    ("win.split-right", &["<Control><Shift>d"]),
    ("win.split-down", &["<Control><Shift>e"]),
    ("win.palette", &["<Control><Shift>p"]),
    ("win.find", &["<Control><Shift>f"]),
    ("win.toggle-changes", &["<Control><Shift>g"]),
    ("win.toggle-files", &["<Control><Shift>b"]),
    ("win.run-primary-script", &["<Control><Shift>r"]),
    ("win.stop-primary-script", &["<Control><Shift>x"]),
    ("win.copy-path", &["<Control><Alt>c"]),
    ("win.copy-branch", &["<Control><Alt>b"]),
    ("win.copy", &["<Control><Shift>c"]),
    ("win.paste", &["<Control><Shift>v"]),
    ("win.next-tab", &["<Control>Page_Down"]),
    ("win.previous-tab", &["<Control>Page_Up"]),
    ("win.zoom-in", &["<Control>equal", "<Control>plus", "<Control>KP_Add"]),
    ("win.zoom-out", &["<Control>minus", "<Control>KP_Subtract"]),
    ("win.zoom-reset", &["<Control>0", "<Control>KP_0"]),
    ("win.settings", &["<Control>comma"]),
    ("win.shortcuts", &["<Control>question"]),
    ("app.quit", &["<Control><Shift>q"]),
];

#[derive(Debug, PartialEq, Eq)]
enum Cli {
    Help,
    Version,
    Run { add: Vec<String>, links: Vec<String> },
}

fn parse(args: &[String]) -> Result<Cli, String> {
    let mut add = Vec::new();
    let mut links = Vec::new();
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "-h" | "--help" => return Ok(Cli::Help),
            "-V" | "--version" => return Ok(Cli::Version),
            "--add" => add.push(iter.next().ok_or("--add needs a folder path")?.clone()),
            other if other.starts_with("stirro://") => links.push(other.to_string()),
            other => match other.strip_prefix("--add=") {
                Some(path) => add.push(path.to_string()),
                None => return Err(format!("unknown argument: {other}")),
            },
        }
    }
    Ok(Cli::Run { add, links })
}

/// Stirro is Grove's new name: with both open, each would take the other's terminals. Exits.
fn quit_grove_first() -> ! {
    let message = "Quit Grove first";
    let detail =
        "Stirro is the new name of Grove and takes over its terminals. Quit Grove (Ctrl+Shift+Q), then open Stirro again. Your terminals keep running.";
    eprintln!("stirro: {message}. {detail}");
    let dialog = gtk::AlertDialog::builder().message(message).detail(detail).buttons(["OK"]).build();
    let done = glib::MainLoop::new(None, false);
    let answered = done.clone();
    dialog.choose(None::<&gtk::Window>, gio::Cancellable::NONE, move |_| answered.quit());
    done.run();
    std::process::exit(1);
}

fn usage() -> String {
    let mut text = String::new();
    let _ = writeln!(text, "Stirro {VERSION} for Linux: worktrees, terminals and waiting-for-input detection.");
    let _ = writeln!(text);
    let _ = writeln!(text, "Usage: stirro [--add PATH]... [stirro://ACTION?...]...");
    let _ = writeln!(text);
    let _ = writeln!(text, "  --add PATH       add a repository or folder (repeatable)");
    let _ = writeln!(text, "  stirro://...      a Stirro link: open, select, new-tab, split or new-worktree");
    let _ = writeln!(text, "                   (scripts/stirro builds these; adding a new folder or");
    let _ = writeln!(text, "                   creating a worktree asks first)");
    let _ = writeln!(text, "  -h, --help       show this help and exit");
    let _ = writeln!(text, "  -V, --version    show the version and exit");
    let _ = writeln!(text);
    let _ = writeln!(text, "Environment:");
    let _ = writeln!(text, "  STIRRO_TMUX=none  plain shells instead of tmux (they end when Stirro quits)");
    let _ = writeln!(text, "  STIRRO_TMUX=PATH  use this tmux binary");
    let _ = writeln!(text);
    let _ = writeln!(text, "Shortcuts:");
    for (keys, what) in SHORTCUTS {
        let _ = writeln!(text, "  {keys:<26} {what}");
    }
    text
}

type Plain = (&'static str, Box<dyn Fn(&Rc<App>)>);
type WithText = (&'static str, Box<dyn Fn(&Rc<App>, String)>);
type WithTab = (&'static str, Box<dyn Fn(&Rc<App>, String, Id)>);
type Toggle = (&'static str, bool, Box<dyn Fn(&Rc<App>, bool)>);

fn tab_target(variant: &glib::Variant) -> Option<(String, Id)> {
    let (path, id) = variant.get::<(String, String)>()?;
    Some((path, Id::parse(&id)?))
}

fn install_actions(app: &Rc<App>, window: &gtk::ApplicationWindow) {
    let plain: Vec<Plain> = vec![
        ("add-repository", Box::new(|a| a.add_repository())),
        ("clone-repository", Box::new(|a| a.clone_repository())),
        ("new-worktree", Box::new(|a| a.new_worktree())),
        ("remove-worktree", Box::new(|a| a.remove_worktree())),
        ("remove-repository", Box::new(|a| a.remove_repository())),
        (
            "rename-branch",
            Box::new(|a| {
                let path = a.workspace.borrow().selected.as_ref().map(|tree| tree.path.clone());
                if let Some(path) = path {
                    a.rename_branch(path);
                }
            }),
        ),
        (
            "pin-worktree",
            Box::new(|a| {
                let path = a.workspace.borrow().selected.as_ref().map(|tree| tree.path.clone());
                if let Some(path) = path {
                    a.toggle_pin(&path);
                }
            }),
        ),
        (
            "archive-worktree",
            Box::new(|a| {
                let path = a.workspace.borrow().selected.as_ref().map(|tree| tree.path.clone());
                if let Some(path) = path {
                    a.toggle_archive(&path);
                }
            }),
        ),
        ("move-worktree-up", Box::new(|a| a.move_selected(-1))),
        ("move-worktree-down", Box::new(|a| a.move_selected(1))),
        ("copy-path", Box::new(|a| a.copy_path(None))),
        ("copy-branch", Box::new(|a| a.copy_branch())),
        ("refresh", Box::new(|a| a.refresh_all())),
        ("new-tab", Box::new(|a| a.new_tab())),
        ("close-tab", Box::new(|a| a.close_focused())),
        ("next-tab", Box::new(|a| a.cycle_tab(1))),
        ("previous-tab", Box::new(|a| a.cycle_tab(-1))),
        ("split-right", Box::new(|a| a.split(true))),
        ("split-down", Box::new(|a| a.split(false))),
        ("next-attention", Box::new(|a| a.next_attention())),
        ("copy", Box::new(|a| a.copy())),
        ("paste", Box::new(|a| a.paste())),
        ("interrupt", Box::new(|a| a.interrupt())),
        ("zoom-in", Box::new(|a| a.zoom(1))),
        ("zoom-out", Box::new(|a| a.zoom(-1))),
        ("zoom-reset", Box::new(|a| a.zoom(0))),
        ("find", Box::new(|a| a.find())),
        ("find-next", Box::new(|a| a.find_again(false))),
        ("find-previous", Box::new(|a| a.find_again(true))),
        ("find-closed", Box::new(|a| a.find_closed())),
        ("palette", Box::new(|a| a.palette())),
        ("settings", Box::new(|a| settings_window::open(a, settings_window::GENERAL))),
        ("manage-scripts", Box::new(|a| settings_window::open(a, settings_window::SCRIPTS))),
        ("import-scripts", Box::new(|a| a.import_scripts())),
        ("run-primary-script", Box::new(|a| a.run_primary_script())),
        ("stop-primary-script", Box::new(|a| a.stop_primary_script())),
        ("stop-script", Box::new(|a| a.stop_active_script())),
        ("restart-script", Box::new(|a| a.restart_active_script())),
        ("open-in", Box::new(|a| a.open_in(None))),
        ("dismiss-notice", Box::new(|a| a.dismiss_notice())),
        ("cancel-progress", Box::new(|a| a.cancel_progress())),
        ("quit-end-sessions", Box::new(|a| a.quit_and_end_sessions())),
        ("shortcuts", Box::new(|a| window::show_shortcuts(&a.gtk_window()))),
    ];
    for (name, run) in plain {
        let action = gio::SimpleAction::new(name, None);
        let weak = Rc::downgrade(app);
        action.connect_activate(move |_, _| {
            if let Some(app) = weak.upgrade() {
                run(&app);
            }
        });
        window.add_action(&action);
    }

    let with_text: Vec<WithText> = vec![
        ("select-path", Box::new(|a, path| a.select(&path))),
        ("sidebar-search", Box::new(|a, text| a.sidebar_search(&text))),
        ("toggle-collapse", Box::new(|a, root| a.toggle_collapse(&root))),
        ("pin-path", Box::new(|a, path| a.toggle_pin(&path))),
        ("archive-path", Box::new(|a, path| a.toggle_archive(&path))),
        ("mute-path", Box::new(|a, path| a.toggle_mute(&path))),
        ("move-path-up", Box::new(|a, path| a.reorder(|workspace| workspace.move_tree_by(&path, -1)))),
        ("move-path-down", Box::new(|a, path| a.reorder(|workspace| workspace.move_tree_by(&path, 1)))),
        ("move-root-up", Box::new(|a, root| a.reorder(|workspace| workspace.move_root_by(&root, -1)))),
        ("move-root-down", Box::new(|a, root| a.reorder(|workspace| workspace.move_root_by(&root, 1)))),
        ("reset-order", Box::new(|a, path| a.reset_order(&path))),
        ("rename-path", Box::new(|a, path| a.rename_branch(path))),
        ("remove-path", Box::new(|a, path| a.remove_path(&path))),
        ("remove-root", Box::new(|a, root| a.remove_root(root))),
        ("copy-path-of", Box::new(|a, path| a.copy_path(Some(path)))),
        ("reveal-path", Box::new(|a, path| a.reveal_path(path))),
        ("reveal-file", Box::new(|a, path| a.reveal_file(path))),
        ("open-file", Box::new(|a, path| a.open_file(path))),
        ("open-pull-request", Box::new(|a, path| a.open_pull_request(&path))),
        ("open-with", Box::new(|a, id| a.open_in(Some(&id)))),
        ("find-text", Box::new(|a, text| a.find_text(&text, false))),
        ("link", Box::new(|a, url| a.handle_link(url))),
        (
            "run-script",
            Box::new(|a, id| {
                if let Some(id) = Id::parse(&id) {
                    a.run_script(id);
                }
            }),
        ),
    ];
    for (name, run) in with_text {
        let action = gio::SimpleAction::new(name, Some(glib::VariantTy::STRING));
        let weak = Rc::downgrade(app);
        action.connect_activate(move |_, value| {
            if let (Some(app), Some(text)) = (weak.upgrade(), value.and_then(|value| value.get::<String>())) {
                run(&app, text);
            }
        });
        window.add_action(&action);
    }

    let with_tab: Vec<WithTab> = vec![
        ("switch-tab", Box::new(|a, path, id| a.switch_tab(&path, id))),
        ("close-tab-id", Box::new(|a, path, id| a.close_tab(path, id))),
        ("rename-tab", Box::new(|a, path, id| a.rename_tab(path, id))),
        ("move-tab-left", Box::new(|a, path, id| a.move_tab(&path, id, -1))),
        ("move-tab-right", Box::new(|a, path, id| a.move_tab(&path, id, 1))),
    ];
    let pair = glib::VariantTy::new("(ss)").expect("valid type");
    for (name, run) in with_tab {
        let action = gio::SimpleAction::new(name, Some(pair));
        let weak = Rc::downgrade(app);
        action.connect_activate(move |_, value| {
            if let (Some(app), Some((path, id))) = (weak.upgrade(), value.and_then(tab_target)) {
                run(&app, path, id);
            }
        });
        window.add_action(&action);
    }

    let close_pane = gio::SimpleAction::new("close-pane", Some(glib::VariantTy::new("(sss)").expect("valid type")));
    let weak = Rc::downgrade(app);
    close_pane.connect_activate(move |_, value| {
        let target = value.and_then(|value| value.get::<(String, String, String)>());
        if let (Some(app), Some((path, tab, pane))) = (weak.upgrade(), target) {
            if let (Some(tab), Some(pane)) = (Id::parse(&tab), Id::parse(&pane)) {
                app.close_pane(path, tab, pane);
            }
        }
    });
    window.add_action(&close_pane);

    // Drops in the sidebar: a repository onto another, and a worktree onto another in its repository.
    let move_root = gio::SimpleAction::new("move-root", Some(pair));
    let weak = Rc::downgrade(app);
    move_root.connect_activate(move |_, value| {
        if let (Some(app), Some((root, target))) = (weak.upgrade(), value.and_then(|value| value.get::<(String, String)>())) {
            app.reorder(|workspace| workspace.move_root(&root, &target));
        }
    });
    window.add_action(&move_root);
    let move_tree = gio::SimpleAction::new("move-tree", Some(glib::VariantTy::new("(sss)").expect("valid type")));
    let weak = Rc::downgrade(app);
    move_tree.connect_activate(move |_, value| {
        if let (Some(app), Some((root, path, target))) = (weak.upgrade(), value.and_then(|value| value.get::<(String, String, String)>())) {
            app.reorder(|workspace| workspace.move_tree(&path, &target, &root));
        }
    });
    window.add_action(&move_tree);
    // Never enabled: greys out a menu item that does not apply.
    let unavailable = gio::SimpleAction::new("unavailable", None);
    unavailable.set_enabled(false);
    window.add_action(&unavailable);

    let go_to = gio::SimpleAction::new("go-to-worktree", Some(glib::VariantTy::INT32));
    let weak = Rc::downgrade(app);
    go_to.connect_activate(move |_, value| {
        if let (Some(app), Some(number)) = (weak.upgrade(), value.and_then(|value| value.get::<i32>())) {
            if number >= 1 {
                app.select_index(number as usize - 1);
            }
        }
    });
    window.add_action(&go_to);
    for number in 1..=9 {
        app.application.set_accels_for_action(&format!("win.go-to-worktree({number})"), &[&format!("<Control>{number}")]);
    }

    // Stateful toggles: GTK keeps the check marks and toggle buttons in step.
    let toggles: [Toggle; 3] = [
        ("show-archived", app.workspace.borrow().show_archived, Box::new(|a, on| a.set_show_archived(on))),
        ("toggle-changes", false, Box::new(|a, on| a.set_changes_visible(on))),
        ("toggle-files", false, Box::new(|a, on| a.set_files_visible(on))),
    ];
    for (name, initial, run) in toggles {
        let action = gio::SimpleAction::new_stateful(name, None, &initial.to_variant());
        let weak = Rc::downgrade(app);
        action.connect_activate(move |action, _| {
            let on = !action.state().and_then(|state| state.get::<bool>()).unwrap_or(false);
            action.set_state(&on.to_variant());
            if let Some(app) = weak.upgrade() {
                run(&app, on);
            }
        });
        window.add_action(&action);
    }

    // The Terminal | Changes switch: shows or hides the Changes view through toggle-changes, so its state stays right.
    let show_changes = gio::SimpleAction::new("show-changes", Some(glib::VariantTy::BOOLEAN));
    let target = window.clone();
    show_changes.connect_activate(move |_, value| {
        let wanted = value.and_then(|value| value.get::<bool>()).unwrap_or(false);
        if let Some(toggle) = target.lookup_action("toggle-changes") {
            if toggle.state().and_then(|state| state.get::<bool>()) != Some(wanted) {
                toggle.activate(None);
            }
        }
    });
    window.add_action(&show_changes);

    // What the Changes view compares with: "uncommitted" (HEAD) or "base".
    let scope = gio::SimpleAction::new_stateful("changes-scope", Some(glib::VariantTy::STRING), &"uncommitted".to_variant());
    let weak = Rc::downgrade(app);
    scope.connect_change_state(move |action, value| {
        let (Some(app), Some(id)) = (weak.upgrade(), value.and_then(|value| value.get::<String>())) else { return };
        let since_base = id == "base";
        action.set_state(&(if since_base { "base" } else { "uncommitted" }).to_variant());
        app.set_since_base(since_base);
    });
    window.add_action(&scope);

    // The performance profile (the header's gauge button): Auto, High Performance or Efficient, saved in settings.json.
    let profile = app.settings.borrow().performance_profile.clone();
    let performance = gio::SimpleAction::new_stateful("performance-profile", Some(glib::VariantTy::STRING), &profile.to_variant());
    let weak = Rc::downgrade(app);
    performance.connect_change_state(move |action, value| {
        let (Some(app), Some(id)) = (weak.upgrade(), value.and_then(|value| value.get::<String>())) else { return };
        let id = stirro_core::performance::Profile::from_id(&id).id().to_string();
        action.set_state(&id.to_variant());
        app.update_settings(|settings| settings.performance_profile = id);
    });
    window.add_action(&performance);

    for (action, accels) in ACCELS {
        app.application.set_accels_for_action(action, accels);
    }
}

fn main() -> glib::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // --help, --version and argument errors never start GTK (no display needed).
    match parse(&args) {
        Ok(Cli::Help) => {
            print!("{}", usage());
            return glib::ExitCode::SUCCESS;
        }
        Ok(Cli::Version) => {
            println!("Stirro {VERSION} for Linux");
            return glib::ExitCode::SUCCESS;
        }
        Ok(Cli::Run { .. }) => {}
        Err(message) => {
            eprintln!("stirro: {message}\n\n{}", usage());
            return glib::ExitCode::from(2);
        }
    }
    // The desktop file's StartupWMClass and the Wayland app id are both the application id.
    glib::set_prgname(Some(APP_ID));
    glib::set_application_name("Stirro");
    let verification = std::env::var_os("STIRRO_VERIFY_PATH").map(std::path::PathBuf::from);
    // Unique by default (a second launch focuses the first window and forwards --add and links);
    // verification runs are isolated. Without a session bus GLib runs non-unique.
    let mut flags = gio::ApplicationFlags::HANDLES_COMMAND_LINE;
    if verification.is_some() {
        flags |= gio::ApplicationFlags::NON_UNIQUE;
    }
    let application = gtk::Application::builder().application_id(APP_ID).flags(flags).build();
    let state: Rc<RefCell<Option<Rc<App>>>> = Rc::new(RefCell::new(None));

    application.connect_startup(glib::clone!(
        #[strong]
        state,
        #[strong]
        verification,
        move |application| {
            // A second copy in this session stops here: no tmux, no state file.
            let lock = match instance::acquire() {
                Ok(lock) => lock,
                Err(message) => {
                    eprintln!("stirro: {message}");
                    std::process::exit(1);
                }
            };
            if stirro_core::legacy::is_running() {
                quit_grove_first();
            }
            let app = App::new(application, verification.clone(), lock);
            app.apply_theme();
            #[cfg(feature = "latency-bench")]
            bench::prepare(&app);
            let quit = gio::SimpleAction::new("quit", None);
            quit.connect_activate(glib::clone!(
                #[weak]
                application,
                move |_, _| application.quit()
            ));
            application.add_action(&quit);
            // A clicked "waiting for input" notification brings its worktree forward.
            let reveal = gio::SimpleAction::new("reveal", Some(glib::VariantTy::STRING));
            let weak = Rc::downgrade(&app);
            reveal.connect_activate(move |_, value| {
                if let (Some(app), Some(path)) = (weak.upgrade(), value.and_then(|value| value.get::<String>())) {
                    app.application.activate();
                    app.reveal(&path);
                }
            });
            application.add_action(&reveal);
            *state.borrow_mut() = Some(app);
        }
    ));

    // On quit, plain (non-tmux) shells are hung up; tmux sessions are left running.
    application.connect_shutdown(glib::clone!(
        #[strong]
        state,
        move |_| {
            if let Some(app) = state.borrow().as_ref() {
                app.panes.borrow().values().filter(|pane| pane.session.is_none()).for_each(|pane| pane.end());
            }
        }
    ));

    application.connect_activate(glib::clone!(
        #[strong]
        state,
        move |application| {
            let Some(app) = state.borrow().clone() else { return };
            if let Some(window) = app.window.borrow().as_ref() {
                window.window.present();
                return;
            }
            let window = window::Window::new(application);
            install_actions(&app, &window.window);
            window.window.present();
            *app.window.borrow_mut() = Some(window);
            app.watch_power_saver();
            app.refresh();
            app.tick();
            let weak = Rc::downgrade(&app);
            glib::timeout_add_local(app.poll_interval(), move || match weak.upgrade() {
                Some(app) => {
                    app.tick();
                    glib::ControlFlow::Continue
                }
                None => glib::ControlFlow::Break,
            });
            app.focus_terminal_soon();
            #[cfg(feature = "latency-bench")]
            bench::start(&app);
        }
    ));

    application.connect_command_line(glib::clone!(
        #[strong]
        state,
        move |application, command_line| {
            let args: Vec<String> = command_line.arguments().iter().skip(1).map(|a| a.to_string_lossy().into_owned()).collect();
            application.activate();
            let cwd = command_line.cwd().unwrap_or_else(|| std::path::PathBuf::from("/"));
            if let (Ok(Cli::Run { add, links }), Some(app)) = (parse(&args), state.borrow().clone()) {
                for path in add {
                    let absolute = if path.starts_with('/') { std::path::PathBuf::from(&path) } else { cwd.join(&path) };
                    app.add_path(absolute.to_string_lossy().into_owned());
                }
                for link in links {
                    app.handle_link(link);
                }
            }
            glib::ExitCode::SUCCESS
        }
    ));

    // SIGTERM/SIGINT/SIGHUP quit like Ctrl+Shift+Q: tmux sessions keep running.
    for signal in [libc::SIGTERM, libc::SIGINT, libc::SIGHUP] {
        glib_unix::unix_signal_add_local(
            signal,
            glib::clone!(
                #[weak]
                application,
                #[upgrade_or]
                glib::ControlFlow::Break,
                move || {
                    application.quit();
                    glib::ControlFlow::Break
                }
            ),
        );
    }
    application.run_with_args(&std::env::args().collect::<Vec<_>>())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_the_command_line() {
        assert_eq!(parse(&["--help".into()]), Ok(Cli::Help));
        assert_eq!(parse(&["-V".into()]), Ok(Cli::Version));
        assert_eq!(parse(&["--add".into(), "/a b".into(), "--add=/c".into()]), Ok(Cli::Run { add: vec!["/a b".into(), "/c".into()], links: vec![] }));
        assert_eq!(parse(&["stirro://new-tab".into()]), Ok(Cli::Run { add: vec![], links: vec!["stirro://new-tab".into()] }));
        assert!(parse(&["--bogus".into()]).is_err());
        assert!(parse(&["--add".into()]).is_err());
    }

    #[test]
    fn version_matches_the_release_file() {
        let release: serde_json::Value = serde_json::from_str(include_str!("../../../../release.json")).expect("release.json");
        assert_eq!(release["version"].as_str(), Some(VERSION));
    }

    #[test]
    fn help_lists_every_shortcut() {
        let text = usage();
        for (keys, what) in SHORTCUTS {
            assert!(text.contains(keys) && text.contains(what), "{keys}");
        }
    }

    #[test]
    fn every_accelerator_is_unique() {
        let mut seen = std::collections::BTreeSet::new();
        for (_, accels) in ACCELS {
            for accel in *accels {
                assert!(seen.insert(accel.to_lowercase()), "{accel} is bound twice");
            }
        }
    }
}
