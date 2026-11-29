//! One VTE terminal per saved pane. Created once per pane id for every saved
//! pane (also in worktrees that are not selected), so attention detection
//! works everywhere after a relaunch.
use grove_core::rows;
use grove_core::state::{Id, PaneRecord};
use grove_core::status::TerminalState;
use grove_core::tmux::{self, Backend};
use gtk::glib;
use gtk::prelude::*;
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use vte::prelude::*;

/// What every pane is launched with.
#[derive(Clone)]
pub struct Launch {
    pub backend: Backend,
    pub config: PathBuf,
    pub shell: String,
}

pub struct Pane {
    pub id: Id,
    pub terminal: vte::Terminal,
    /// The notebook page: hint bar above the scrolling terminal.
    pub page: gtk::Box,
    hint: gtk::Label,
    state: RefCell<TerminalState>,
    pid: Cell<i32>,
    /// tmux session name when this pane is persistent.
    pub session: Option<String>,
}

impl Pane {
    /// Builds the terminal and starts its process. `on_change` runs (on the main
    /// thread) when the state changes; the pane holds no strong reference to itself.
    pub fn spawn(record: &PaneRecord, path: &str, launch: &Launch, font_scale: f64, on_change: Rc<dyn Fn()>) -> Rc<Pane> {
        let terminal = vte::Terminal::new();
        terminal.set_hexpand(true);
        terminal.set_vexpand(true);
        terminal.set_scrollback_lines(10_000);
        terminal.set_font_scale(font_scale);
        let background = gtk::gdk::RGBA::new(0.055, 0.065, 0.06, 1.0);
        let foreground = gtk::gdk::RGBA::new(0.85, 0.87, 0.85, 1.0);
        terminal.set_colors(Some(&foreground), Some(&background), &[]);
        let scroller = gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).child(&terminal).build();
        let hint = gtk::Label::builder().visible(false).xalign(0.0).wrap(true).margin_start(8).margin_end(8).margin_top(4).margin_bottom(4).build();
        hint.add_css_class("dim-label");
        let page = gtk::Box::new(gtk::Orientation::Vertical, 0);
        page.append(&hint);
        page.append(&scroller);

        let session = match &launch.backend {
            Backend::Tmux(_) => Some(tmux::session_name(&record.id.upper())),
            _ => None,
        };
        let pane = Rc::new(Pane { id: record.id, terminal, page, hint, state: RefCell::new(TerminalState::Starting), pid: Cell::new(0), session });

        let weak = Rc::downgrade(&pane);
        let changed = on_change.clone();
        pane.terminal.connect_child_exited(move |_, status| {
            let Some(pane) = weak.upgrade() else { return };
            let state = TerminalState::from_wait_status(status);
            let detail = match &state {
                TerminalState::Exited(Some(code)) => format!("exit status {code}"),
                _ => "stopped by a signal".to_string(),
            };
            pane.hint.set_label(&format!("Session ended ({detail}). Close this tab with Ctrl+Shift+W or open a new one with Ctrl+Shift+T."));
            pane.hint.set_visible(true);
            *pane.state.borrow_mut() = state;
            changed();
        });

        // Environment: Grove's own, with multiplexer context stripped. NO_PARENT_ENVV
        // stops VTE from merging the parent environment back in (it would restore TMUX).
        let mut environment = tmux::environment(&grove_core::paths::current_environment());
        environment.extend(record.environment.clone());
        environment.insert("GROVE_PANE_ID".into(), record.id.upper());
        environment.insert("GROVE_WORKTREE_PATH".into(), path.into());
        let envv: Vec<String> = environment.iter().map(|(k, v)| format!("{k}={v}")).collect();

        let mut argv = vec![launch.shell.clone(), "-l".to_string()];
        if let Some(command) = &record.command {
            // Same shape as ScriptLaunch.command, with this shell: run once, report the exit, stay interactive.
            let wrapped = format!(
                "{} -l -c {}; grove_status=$?; printf '\\n[Grove script exited: %s]\\n' \"$grove_status\"; exec {} -l",
                launch.shell,
                tmux::quote(command),
                launch.shell
            );
            argv = vec!["/bin/sh".into(), "-c".into(), wrapped];
        }
        if let (Backend::Tmux(tmux_path), Some(name)) = (&launch.backend, &pane.session) {
            let wrapper = tmux::wrapper(name, path, &argv, Some(tmux_path), &launch.config.to_string_lossy());
            argv = vec!["/bin/sh".into(), "-c".into(), wrapper];
        }
        let argv_refs: Vec<&str> = argv.iter().map(String::as_str).collect();
        let envv_refs: Vec<&str> = envv.iter().map(String::as_str).collect();
        let flags = glib::SpawnFlags::from_bits_retain(vte::ffi::VTE_SPAWN_NO_PARENT_ENVV as u32);
        let weak = Rc::downgrade(&pane);
        pane.terminal.spawn_async(
            vte::PtyFlags::DEFAULT,
            Some(path),
            &argv_refs,
            &envv_refs,
            flags,
            || {},
            -1,
            gtk::gio::Cancellable::NONE,
            move |result| {
                let Some(pane) = weak.upgrade() else { return };
                match result {
                    Ok(pid) => {
                        pane.pid.set(pid.0);
                        if *pane.state.borrow() == TerminalState::Starting {
                            *pane.state.borrow_mut() = TerminalState::Shell;
                        }
                    }
                    Err(error) => *pane.state.borrow_mut() = TerminalState::LaunchFailed(error.message().to_string()),
                }
                on_change();
            },
        );
        pane
    }

    pub fn state(&self) -> TerminalState {
        self.state.borrow().clone()
    }

    /// Bottom screen rows without tmux: VTE's visible text re-wrapped to the column count.
    pub fn vte_rows(&self) -> Vec<String> {
        let text = self.terminal.text_format(vte::Format::Text).map(|t| t.to_string()).unwrap_or_default();
        rows::rewrap(&text, self.terminal.column_count().max(1) as usize, self.terminal.row_count().max(1) as usize)
    }

    /// Stops the pane's foreground program group, then hangs up its client/shell.
    pub fn end(&self) {
        if let Some(pty) = self.terminal.pty() {
            let fd = std::os::fd::AsRawFd::as_raw_fd(&pty.fd());
            unsafe {
                let group = libc::tcgetpgrp(fd);
                if group > 0 && group != libc::getpgrp() {
                    libc::kill(-group, libc::SIGTERM);
                }
            }
        }
        if self.pid.get() > 0 {
            unsafe { libc::kill(self.pid.get(), libc::SIGHUP) };
        }
        *self.state.borrow_mut() = TerminalState::Ended;
    }
}
