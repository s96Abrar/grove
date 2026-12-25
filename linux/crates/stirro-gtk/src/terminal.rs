//! One VTE terminal per saved pane, created once per pane id. Panes whose tmux
//! session still runs start at launch in every worktree, so attention detection
//! works everywhere; the others start when their worktree is selected.
use gtk::glib;
use gtk::prelude::*;
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use stirro_core::rows;
use stirro_core::state::{Id, PaneRecord};
use stirro_core::status::TerminalState;
use stirro_core::tmux::{self, Backend};
use vte::prelude::*;

/// What every pane is launched with.
#[derive(Clone)]
pub struct Launch {
    pub backend: Backend,
    pub config: PathBuf,
    pub shell: String,
}

/// Where a pane lives, and the context variables it exports.
#[derive(Clone, Debug)]
pub struct Context {
    pub path: String,
    pub tab: Id,
    pub environment: Vec<(String, String)>,
}

/// How a pane looks: font, zoom and light or dark colours.
#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    pub font: String,
    pub scale: f64,
    pub light: bool,
    /// The Efficient profile keeps the cursor steady; programs still choose its shape.
    pub steady_cursor: bool,
}

pub struct Pane {
    pub id: Id,
    pub context: Context,
    pub terminal: vte::Terminal,
    /// The page: split header and hint bar above the scrolling terminal.
    pub page: gtk::Box,
    header: gtk::Box,
    title: gtk::Label,
    state_label: gtk::Label,
    hint: gtk::Label,
    banner: gtk::Box,
    banner_title: gtk::Label,
    banner_detail: gtk::Label,
    state: RefCell<TerminalState>,
    pid: Cell<i32>,
    /// tmux session name when this pane is persistent.
    pub session: Option<String>,
    /// The tmux program of a persistent pane.
    tmux: Option<String>,
    /// Lines the wheel asked for that tmux has not scrolled yet, and whether a scroll is running.
    scroll_lines: Cell<f64>,
    scrolling: Cell<bool>,
    /// The pane may be scrolled back (tmux drops pasted text there).
    scrolled: Cell<bool>,
}

/// Lines one notch of a mouse wheel scrolls.
const LINES_PER_NOTCH: f64 = 3.0;

/// The inline error banner (TerminalPane.failureBanner): an icon, the failure, what it means, and the
/// next steps. Restart script only for a script pane.
fn failure_banner(script: bool) -> (gtk::Box, gtk::Label, gtk::Label) {
    let icon = gtk::Image::builder().icon_name("dialog-error-symbolic").pixel_size(20).valign(gtk::Align::Start).build();
    icon.add_css_class("stirro-banner-icon");
    let title = gtk::Label::builder().xalign(0.0).wrap(true).build();
    title.add_css_class("stirro-title");
    let detail = gtk::Label::builder().xalign(0.0).wrap(true).build();
    detail.add_css_class("stirro-body-sm");
    let actions = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    if script {
        let restart = gtk::Button::with_label("Restart script");
        restart.add_css_class("suggested-action");
        restart.set_action_name(Some("win.restart-script"));
        restart.set_tooltip_text(Some("Run the saved command again"));
        actions.append(&restart);
    }
    let new_tab = gtk::Button::with_label("New terminal tab");
    new_tab.set_action_name(Some("win.new-tab"));
    new_tab.set_tooltip_text(Some("Open a new terminal tab in this worktree (Ctrl+Shift+T)"));
    actions.append(&new_tab);
    let text = gtk::Box::new(gtk::Orientation::Vertical, 8);
    text.set_hexpand(true);
    text.append(&title);
    text.append(&detail);
    text.append(&actions);
    let banner = gtk::Box::builder().spacing(12).visible(false).accessible_role(gtk::AccessibleRole::Alert).build();
    banner.add_css_class("stirro-banner-error");
    banner.append(&icon);
    banner.append(&text);
    (banner, title, detail)
}

/// PCRE2 flags for terminal search: UTF, caseless, multiline.
const SEARCH_FLAGS: u32 = 0x0008_0000 | 0x0000_0008 | 0x0000_0400;

impl Pane {
    /// Builds the terminal and starts its process. `on_change` runs (on the main thread) when the
    /// state changes and `on_focus` when the terminal gets keyboard focus; the pane holds no strong
    /// reference to itself.
    pub fn spawn(record: &PaneRecord, context: Context, launch: &Launch, look: &Look, on_change: Rc<dyn Fn()>, on_focus: Rc<dyn Fn(Id)>) -> Rc<Pane> {
        let terminal = vte::Terminal::new();
        terminal.set_hexpand(true);
        terminal.set_vexpand(true);
        terminal.set_scrollback_lines(10_000);
        terminal.update_property(&[gtk::accessible::Property::Label(&format!("Terminal: {}", record.title))]);
        let scroller = gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).child(&terminal).vexpand(true).build();

        let header = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        header.add_css_class("stirro-pane-header");
        header.set_visible(false);
        let title = gtk::Label::builder().label(&record.title).xalign(0.0).ellipsize(gtk::pango::EllipsizeMode::End).build();
        title.add_css_class("stirro-pane-title");
        let state_label = gtk::Label::builder().xalign(1.0).hexpand(true).build();
        state_label.add_css_class("stirro-pane-state");
        let interrupt = gtk::Button::with_label("Ctrl+C");
        interrupt.set_has_frame(false);
        interrupt.set_tooltip_text(Some("Send an interrupt (Ctrl+C) to this terminal"));
        let close = gtk::Button::from_icon_name("window-close-symbolic");
        close.set_has_frame(false);
        close.set_tooltip_text(Some("Close this split"));
        close.update_property(&[gtk::accessible::Property::Label("Close split")]);
        close.set_action_name(Some("win.close-pane"));
        close.set_action_target_value(Some(&(context.path.clone(), context.tab.upper(), record.id.upper()).to_variant()));
        header.append(&title);
        header.append(&state_label);
        header.append(&interrupt);
        header.append(&close);

        let hint = gtk::Label::builder().visible(false).xalign(0.0).wrap(true).build();
        hint.add_css_class("stirro-hint");
        let (banner, banner_title, banner_detail) = failure_banner(record.command.is_some());
        let page = gtk::Box::new(gtk::Orientation::Vertical, 0);
        page.add_css_class("stirro-pane");
        page.append(&header);
        page.append(&banner);
        page.append(&hint);
        page.append(&scroller);

        let session = match &launch.backend {
            Backend::Tmux(_) => Some(tmux::session_name(&record.id.upper())),
            _ => None,
        };
        let pane = Rc::new(Pane {
            id: record.id,
            context: context.clone(),
            terminal,
            page,
            header,
            title,
            state_label,
            hint,
            banner,
            banner_title,
            banner_detail,
            state: RefCell::new(TerminalState::Starting),
            pid: Cell::new(0),
            session,
            tmux: match &launch.backend {
                Backend::Tmux(path) => Some(path.clone()),
                _ => None,
            },
            scroll_lines: Cell::new(0.0),
            scrolling: Cell::new(false),
            scrolled: Cell::new(false),
        });
        if pane.session.is_some() {
            // tmux keeps the history, so VTE has none to scroll and would turn the wheel into arrow keys.
            // With both of its rules off, it leaves every wheel event no program asked for to the pane.
            pane.terminal.feed(b"\x1b[?1007l");
            pane.terminal.set_enable_fallback_scrolling(false);
            let wheel = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
            let weak = Rc::downgrade(&pane);
            wheel.connect_scroll(move |wheel, _, dy| {
                let Some(pane) = weak.upgrade() else { return glib::Propagation::Proceed };
                let lines = match wheel.unit() {
                    gtk::gdk::ScrollUnit::Surface => dy / pane.terminal.char_height().max(1) as f64,
                    _ => dy * LINES_PER_NOTCH,
                };
                pane.scroll(-lines);
                glib::Propagation::Stop
            });
            scroller.add_controller(wheel);
        }
        pane.apply_look(look);

        {
            let terminal = pane.terminal.clone();
            interrupt.connect_clicked(move |_| terminal.feed_child(b"\x03"));
        }
        let focus = gtk::EventControllerFocus::new();
        let id = record.id;
        focus.connect_enter(move |_| on_focus(id));
        pane.terminal.add_controller(focus);

        let weak = Rc::downgrade(&pane);
        pane.terminal.connect_window_title_changed(move |terminal| {
            if let (Some(pane), Some(title)) = (weak.upgrade(), terminal.window_title()) {
                if !title.is_empty() {
                    pane.title.set_label(&title);
                }
            }
        });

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
            // A failure shows the banner instead (update_state_label).
            *pane.state.borrow_mut() = state;
            pane.update_state_label();
            changed();
        });

        // Environment: Stirro's own, with multiplexer context stripped. NO_PARENT_ENVV
        // stops VTE from merging the parent environment back in (it would restore TMUX).
        let mut environment = tmux::environment(&stirro_core::paths::current_environment());
        environment.extend(record.environment.clone());
        environment.extend(context.environment.iter().cloned());
        environment.insert("STIRRO_PANE_ID".into(), record.id.upper());
        environment.insert("STIRRO_WORKTREE_PATH".into(), context.path.clone());
        stirro_core::legacy::add_old_variables(&mut environment);
        let envv: Vec<String> = environment.iter().map(|(k, v)| format!("{k}={v}")).collect();

        let mut argv = vec![launch.shell.clone(), "-l".to_string()];
        if let Some(command) = &record.command {
            // ScriptLaunch.command with this shell: run once, report the exit, stay interactive.
            argv = vec!["/bin/sh".into(), "-c".into(), stirro_core::scripts::launch_command(&launch.shell, command)];
        }
        if let (Backend::Tmux(tmux_path), Some(name)) = (&launch.backend, &pane.session) {
            let wrapper = tmux::wrapper(name, &context.path, &argv, Some(tmux_path), &launch.config.to_string_lossy());
            argv = vec!["/bin/sh".into(), "-c".into(), wrapper];
        }
        let argv_refs: Vec<&str> = argv.iter().map(String::as_str).collect();
        let envv_refs: Vec<&str> = envv.iter().map(String::as_str).collect();
        let flags = glib::SpawnFlags::from_bits_retain(vte::ffi::VTE_SPAWN_NO_PARENT_ENVV as u32);
        let weak = Rc::downgrade(&pane);
        pane.terminal.spawn_async(
            vte::PtyFlags::DEFAULT,
            Some(&context.path),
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
                pane.update_state_label();
                on_change();
            },
        );
        pane
    }

    pub fn state(&self) -> TerminalState {
        self.state.borrow().clone()
    }

    /// The split header's state text and colour, and the inline error banner of a failed pane.
    fn update_state_label(&self) {
        let state = self.state.borrow().as_mac_state();
        self.state_label.set_label(&state);
        let status = stirro_core::status::parse(&state);
        crate::window::replace_classes(&self.state_label, &[status.css_class()], "status-");
        crate::window::set_class(&self.page, "stirro-pane-failed", status == stirro_core::status::WorktreeStatus::Failed);
        match stirro_core::status::failure_title(&state) {
            Some(title) => {
                let detail = match state.strip_prefix("Launch failed: ") {
                    Some(message) => stirro_core::workspace::explain(message),
                    None => "The terminal process exited. Its output stays below.".to_string(),
                };
                let announce = !self.banner.is_visible() || self.banner_title.label() != title;
                self.banner_title.set_label(&title);
                self.banner_detail.set_label(&detail);
                self.banner.update_property(&[gtk::accessible::Property::Label(&title)]);
                self.banner.set_visible(true);
                // The plain hint repeats what the banner says.
                self.hint.set_visible(false);
                if announce {
                    self.banner.announce(&title, gtk::AccessibleAnnouncementPriority::High);
                }
            }
            None => self.banner.set_visible(false),
        }
    }

    /// Shows the per-pane header (title, state, Ctrl+C, close) only when the tab is split.
    pub fn set_split(&self, split: bool) {
        if self.header.is_visible() != split {
            self.header.set_visible(split);
        }
    }

    /// Marks the pane that holds keyboard focus when its tab is split.
    pub fn set_focused(&self, focused: bool) {
        if focused {
            self.page.add_css_class("stirro-pane-focused");
        } else {
            self.page.remove_css_class("stirro-pane-focused");
        }
    }

    /// Font, zoom and colours.
    pub fn apply_look(&self, look: &Look) {
        self.terminal.set_font(Some(&gtk::pango::FontDescription::from_string(&look.font)));
        self.terminal.set_font_scale(look.scale);
        self.terminal.set_cursor_blink_mode(if look.steady_cursor { vte::CursorBlinkMode::Off } else { vte::CursorBlinkMode::System });
        // The main surface of the palette; text a step softer than the chrome in the dark theme.
        let parse = |hex: &str| gtk::gdk::RGBA::parse(hex).unwrap_or(gtk::gdk::RGBA::BLACK);
        let background = parse(crate::style::token("stirro_surface", look.light));
        let foreground = if look.light { parse(crate::style::token("stirro_on_surface", true)) } else { gtk::gdk::RGBA::new(0.85, 0.87, 0.85, 1.0) };
        self.terminal.set_colors(Some(&foreground), Some(&background), &[]);
    }

    /// Bottom screen rows without tmux: VTE's visible text re-wrapped to the column count.
    pub fn vte_rows(&self) -> Vec<String> {
        let text = self.terminal.text_format(vte::Format::Text).map(|t| t.to_string()).unwrap_or_default();
        rows::rewrap(&text, self.terminal.column_count().max(1) as usize, self.terminal.row_count().max(1) as usize)
    }

    /// Scrolls the tmux history (positive: back). Events that arrive while tmux works are added up,
    /// so a fast wheel never queues more than one command.
    fn scroll(self: &Rc<Self>, lines: f64) {
        self.scroll_lines.set(self.scroll_lines.get() + lines);
        let whole = self.scroll_lines.get().trunc();
        let (Some(name), Some(tmux)) = (self.session.clone(), self.tmux.clone()) else { return };
        if whole == 0.0 || self.scrolling.replace(true) {
            return;
        }
        self.scroll_lines.set(self.scroll_lines.get() - whole);
        if whole > 0.0 {
            self.scrolled.set(true);
        }
        glib::spawn_future_local(glib::clone!(
            #[weak(rename_to = pane)]
            self,
            async move {
                let _ = gtk::gio::spawn_blocking(move || tmux::scroll(&name, &tmux, whole as i32)).await;
                pane.scrolling.set(false);
                pane.scroll(0.0);
            }
        ));
    }

    /// Pastes the clipboard, first returning a scrolled pane to its prompt.
    pub fn paste(self: &Rc<Self>) {
        let (true, Some(name), Some(tmux)) = (self.scrolled.replace(false), self.session.clone(), self.tmux.clone()) else {
            self.terminal.paste_clipboard();
            return;
        };
        glib::spawn_future_local(glib::clone!(
            #[weak(rename_to = pane)]
            self,
            async move {
                let _ = gtk::gio::spawn_blocking(move || tmux::unscroll(&name, &tmux)).await;
                pane.terminal.paste_clipboard();
            }
        ));
    }

    /// Searches the terminal's text for `query` (literal, ignoring case). Returns whether it was found.
    pub fn search(&self, query: &str, backwards: bool) -> bool {
        if query.is_empty() {
            self.terminal.search_set_regex(None, 0);
            self.terminal.unselect_all();
            return false;
        }
        match vte::Regex::for_search(&regex::escape(query), SEARCH_FLAGS) {
            Ok(regex) => {
                self.terminal.search_set_regex(Some(&regex), 0);
                self.terminal.search_set_wrap_around(true);
                if backwards {
                    self.terminal.search_find_previous()
                } else {
                    self.terminal.search_find_next()
                }
            }
            Err(_) => false,
        }
    }

    /// Whether a program other than the shell is in the foreground (plain shells only; tmux panes ask tmux).
    pub fn runs_program(&self) -> bool {
        if !matches!(*self.state.borrow(), TerminalState::Shell) || self.pid.get() <= 0 {
            return false;
        }
        let Some(pty) = self.terminal.pty() else { return false };
        let fd = std::os::fd::AsRawFd::as_raw_fd(&pty.fd());
        // SAFETY: the PTY descriptor is owned by VTE and valid while the terminal exists. The shell
        // leads its own process group, so a different foreground group is a program it started.
        let group = unsafe { libc::tcgetpgrp(fd) };
        group > 0 && group != self.pid.get()
    }

    /// Stops the pane's foreground program group, then hangs up its client/shell.
    pub fn end(&self) {
        if let Some(pty) = self.terminal.pty() {
            let fd = std::os::fd::AsRawFd::as_raw_fd(&pty.fd());
            // SAFETY: the PTY descriptor is owned by VTE and valid while the terminal exists; only
            // the foreground group of our own PTY (never Stirro's own group) is signalled.
            unsafe {
                let group = libc::tcgetpgrp(fd);
                if group > 0 && group != libc::getpgrp() {
                    libc::kill(-group, libc::SIGTERM);
                }
            }
        }
        if self.pid.get() > 0 {
            // SAFETY: our own child process.
            unsafe { libc::kill(self.pid.get(), libc::SIGHUP) };
        }
        *self.state.borrow_mut() = TerminalState::Ended;
        self.update_state_label();
    }
}
