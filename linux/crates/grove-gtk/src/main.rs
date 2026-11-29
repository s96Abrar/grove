//! Grove for Linux (preview): a GTK 4 + VTE front end. The logic lives in
//! grove-core (no GTK); this crate wires it to the screen. See docs/LINUX.md.
mod app;
mod dialogs;
mod instance;
mod terminal;
mod window;

use app::App;
use gtk::gio;
use gtk::glib;
use gtk::prelude::*;
use std::cell::RefCell;
use std::fmt::Write as _;
use std::rc::Rc;

pub const APP_ID: &str = "io.github.s96abrar.Grove";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Every shortcut, for the Keyboard Shortcuts window and `--help`.
pub const SHORTCUTS: &[(&str, &str)] = &[
    ("Ctrl+Shift+O", "Add a repository or folder"),
    ("Ctrl+Shift+N", "New worktree from HEAD"),
    ("Ctrl+Shift+Delete", "Remove the selected worktree (its branch is kept)"),
    ("Ctrl+Shift+T", "New terminal tab"),
    ("Ctrl+Shift+W", "Close the active tab"),
    ("Ctrl+PageDown / Up", "Next / previous tab"),
    ("Ctrl+Shift+A", "Next worktree that needs attention"),
    ("Ctrl+Shift+C / V", "Copy / paste"),
    ("Ctrl+= / Ctrl+- / Ctrl+0", "Zoom in / out / reset"),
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
    ("win.copy", &["<Control><Shift>c"]),
    ("win.paste", &["<Control><Shift>v"]),
    ("win.next-tab", &["<Control>Page_Down"]),
    ("win.previous-tab", &["<Control>Page_Up"]),
    ("win.zoom-in", &["<Control>equal", "<Control>plus", "<Control>KP_Add"]),
    ("win.zoom-out", &["<Control>minus", "<Control>KP_Subtract"]),
    ("win.zoom-reset", &["<Control>0", "<Control>KP_0"]),
    ("win.shortcuts", &["<Control>question"]),
    ("app.quit", &["<Control><Shift>q"]),
];

#[derive(Debug, PartialEq, Eq)]
enum Cli {
    Help,
    Version,
    Run { add: Vec<String> },
}

fn parse(args: &[String]) -> Result<Cli, String> {
    let mut add = Vec::new();
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "-h" | "--help" => return Ok(Cli::Help),
            "-V" | "--version" => return Ok(Cli::Version),
            "--add" => add.push(iter.next().ok_or("--add needs a folder path")?.clone()),
            other => match other.strip_prefix("--add=") {
                Some(path) => add.push(path.to_string()),
                None => return Err(format!("unknown argument: {other}")),
            },
        }
    }
    Ok(Cli::Run { add })
}

fn usage() -> String {
    let mut text = String::new();
    let _ = writeln!(text, "Grove {VERSION} (Linux preview): worktrees, terminals and waiting-for-input detection.");
    let _ = writeln!(text);
    let _ = writeln!(text, "Usage: grove [--add PATH]...");
    let _ = writeln!(text);
    let _ = writeln!(text, "  --add PATH       add a repository or folder (repeatable)");
    let _ = writeln!(text, "  -h, --help       show this help and exit");
    let _ = writeln!(text, "  -V, --version    show the version and exit");
    let _ = writeln!(text);
    let _ = writeln!(text, "Environment:");
    let _ = writeln!(text, "  GROVE_TMUX=none  plain shells instead of tmux (they end when Grove quits)");
    let _ = writeln!(text, "  GROVE_TMUX=PATH  use this tmux binary");
    let _ = writeln!(text);
    let _ = writeln!(text, "Shortcuts:");
    for (keys, what) in SHORTCUTS {
        let _ = writeln!(text, "  {keys:<26} {what}");
    }
    text
}

type Action = (&'static str, Box<dyn Fn(&Rc<App>)>);

fn install_actions(app: &Rc<App>, window: &gtk::ApplicationWindow) {
    let actions: Vec<Action> = vec![
        ("add-repository", Box::new(|a| a.add_repository())),
        ("new-worktree", Box::new(|a| a.new_worktree())),
        ("remove-worktree", Box::new(|a| a.remove_worktree())),
        ("remove-repository", Box::new(|a| a.remove_repository())),
        ("new-tab", Box::new(|a| a.new_tab())),
        ("close-tab", Box::new(|a| a.close_active_tab())),
        ("next-tab", Box::new(|a| a.cycle_tab(1))),
        ("previous-tab", Box::new(|a| a.cycle_tab(-1))),
        ("next-attention", Box::new(|a| a.next_attention())),
        ("copy", Box::new(|a| a.copy())),
        ("paste", Box::new(|a| a.paste())),
        ("zoom-in", Box::new(|a| a.zoom(1))),
        ("zoom-out", Box::new(|a| a.zoom(-1))),
        ("zoom-reset", Box::new(|a| a.zoom(0))),
        ("shortcuts", Box::new(|a| window::show_shortcuts(&a.window.borrow().as_ref().unwrap().window.clone().upcast()))),
    ];
    for (name, run) in actions {
        let action = gio::SimpleAction::new(name, None);
        let weak = Rc::downgrade(app);
        action.connect_activate(move |_, _| {
            if let Some(app) = weak.upgrade() {
                run(&app);
            }
        });
        window.add_action(&action);
    }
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
            println!("Grove {VERSION} (Linux preview)");
            return glib::ExitCode::SUCCESS;
        }
        Ok(Cli::Run { .. }) => {}
        Err(message) => {
            eprintln!("grove: {message}\n\n{}", usage());
            return glib::ExitCode::from(2);
        }
    }
    let verification = std::env::var_os("GROVE_VERIFY_PATH").map(std::path::PathBuf::from);
    // Unique by default (a second launch focuses the first window and forwards --add);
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
            if let Some(settings) = gtk::Settings::default() {
                settings.set_gtk_application_prefer_dark_theme(true);
            }
            // A second copy in this session stops here: no tmux, no state file.
            let lock = match instance::acquire() {
                Ok(lock) => lock,
                Err(message) => {
                    eprintln!("grove: {message}");
                    std::process::exit(1);
                }
            };
            let app = App::new(application, verification.clone(), lock);
            let quit = gio::SimpleAction::new("quit", None);
            quit.connect_activate(glib::clone!(
                #[weak]
                application,
                move |_, _| application.quit()
            ));
            application.add_action(&quit);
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
            let weak = Rc::downgrade(&app);
            *window.on_select.borrow_mut() = Some(Box::new(move |path| {
                if let Some(app) = weak.upgrade() {
                    app.select(&path);
                }
            }));
            let weak = Rc::downgrade(&app);
            *window.on_switch_tab.borrow_mut() = Some(Box::new(move |path, id| {
                if let Some(app) = weak.upgrade() {
                    app.switch_tab(&path, id);
                }
            }));
            let weak = Rc::downgrade(&app);
            *window.on_close_tab.borrow_mut() = Some(Box::new(move |path, id| {
                if let Some(app) = weak.upgrade() {
                    app.close_tab(path, id);
                }
            }));
            window.window.present();
            *app.window.borrow_mut() = Some(window);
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
        }
    ));

    application.connect_command_line(glib::clone!(
        #[strong]
        state,
        move |application, command_line| {
            let args: Vec<String> = command_line.arguments().iter().skip(1).map(|a| a.to_string_lossy().into_owned()).collect();
            application.activate();
            let cwd = command_line.cwd().unwrap_or_else(|| std::path::PathBuf::from("/"));
            if let (Ok(Cli::Run { add }), Some(app)) = (parse(&args), state.borrow().clone()) {
                for path in add {
                    let absolute = if path.starts_with('/') { std::path::PathBuf::from(&path) } else { cwd.join(&path) };
                    app.add_path(absolute.to_string_lossy().into_owned());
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
        assert_eq!(parse(&["--add".into(), "/a b".into(), "--add=/c".into()]), Ok(Cli::Run { add: vec!["/a b".into(), "/c".into()] }));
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
}
