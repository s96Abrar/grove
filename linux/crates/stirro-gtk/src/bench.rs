//! Input latency and drawing benchmark for the terminal, the Linux side of
//! scripts/bench/TerminalLatencyBench.swift. Built only with the `latency-bench` feature, so
//! packages never contain it; run it with `make linux-latency` (scripts/latency-linux.sh).
//!
//! The real app runs with a real pane. An outside tool presses each key, so the key takes the
//! display server's path. The program in the pane answers with a counter:
//!   echo  the window gets the key -> the answer is in VTE's grid (PTY, tmux, parse)
//!   draw  answer in the grid -> GTK finished the next frame (GdkFrameClock's paint)
//! The compositor and the display come on top and are not measured.
use crate::app::App;
use gtk::glib;
use gtk::prelude::*;
use std::cell::Cell;
use std::path::PathBuf;
use std::process::{Child, Command};
use std::rc::Rc;
use std::time::{Duration, Instant};
use stirro_core::state::{PaneRecord, SavedWorkspace, TabRecord};
use vte::prelude::*;

/// Keys sent before recording starts.
const WARM_UP: usize = 10;
/// What `flood` prints, in megabytes (`bulk` in the pane's program).
const BULK_MB: f64 = 20.0;

/// The mode of the measured pane, and of the split beside it.
fn scenario(name: &str) -> Option<(&'static str, Option<&'static str>)> {
    match name {
        "typing" => Some(("echo", None)),
        "redraw" => Some(("tui", None)),
        "neighbor" => Some(("echo", Some("flood"))),
        "flood" => Some(("bulk", None)),
        _ => None,
    }
}

fn setting(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|value| !value.is_empty())
}

fn fail(message: &str) -> ! {
    eprintln!("BENCH error: {message}");
    std::process::exit(1);
}

fn base() -> PathBuf {
    setting("STIRRO_VERIFY_PATH").map(PathBuf::from).unwrap_or_else(|| fail("STIRRO_VERIFY_PATH is not set; use make linux-latency"))
}

/// Opens the script's repository with one tab running the pane's program. Runs before the window exists.
pub fn prepare(app: &Rc<App>) {
    let Some(name) = setting("STIRRO_BENCH") else { return };
    let Some((mode, neighbor)) = scenario(&name) else { fail(&format!("unknown check {name}")) };
    let program = stirro_core::tmux::quote(&base().join("pane").to_string_lossy());
    let panes: Vec<PaneRecord> =
        [Some(mode), neighbor].into_iter().flatten().map(|mode| PaneRecord { command: Some(format!("{program} {mode}")), ..PaneRecord::new() }).collect();
    // The script ends these sessions, also when this process is stopped early.
    let sessions: String = panes.iter().map(|pane| stirro_core::tmux::session_name(&pane.id.upper()) + "\n").collect();
    if let Err(error) = std::fs::write(base().join("sessions"), sessions) {
        fail(&error.to_string());
    }
    let repo = base().join("repo").to_string_lossy().into_owned();
    let mut saved = SavedWorkspace::new();
    saved.roots = vec![repo.clone()];
    saved.selected = Some(repo.clone());
    saved.tabs.insert(repo, vec![TabRecord::new(panes)]);
    app.workspace.borrow_mut().saved = saved;
}

/// Measures once the window is up, then ends the process.
pub fn start(app: &Rc<App>) {
    let Some(name) = setting("STIRRO_BENCH") else { return };
    let app = app.clone();
    glib::idle_add_local_once(move || match run(&app, &name) {
        Ok(line) => {
            println!("BENCH {line}");
            std::process::exit(0);
        }
        Err(message) => fail(&format!("{name}: {message}")),
    });
}

fn ms(from: Instant, to: Instant) -> f64 {
    to.duration_since(from).as_secs_f64() * 1000.0
}

/// Runs the main loop until `done`. Returns whether it finished in time, and the longest one turn took.
fn spin(timeout: Duration, mut done: impl FnMut() -> bool) -> (bool, f64) {
    let context = glib::MainContext::default();
    let start = Instant::now();
    let mut stall = 0.0_f64;
    while start.elapsed() < timeout {
        if done() {
            return (true, stall);
        }
        let turn = Instant::now();
        if context.iteration(false) {
            stall = stall.max(ms(turn, Instant::now()));
        } else {
            std::thread::sleep(Duration::from_micros(100));
        }
    }
    (done(), stall)
}

/// 30 to 50 ms, uneven so keys do not lock to the display's refresh.
fn gap() -> Duration {
    Duration::from_micros(30_000 + u64::from(glib::random_int_range(0, 20_000).unsigned_abs()))
}

/// The number the pane's program shows at the top left, `K00000012`. It leaves the cursor behind it, and
/// the cursor's row counts from the start of VTE's buffer, as text ranges do.
fn counter(terminal: &vte::Terminal) -> Option<usize> {
    let row = terminal.cursor_position().1;
    let text = terminal.text_range_format(vte::Format::Text, row, 0, row, 9).0?;
    text.strip_prefix('K')?.get(..8)?.parse().ok()
}

/// When the current key reached each stage. The signal handlers fill it in.
#[derive(Default)]
struct Probe {
    wanted: Cell<usize>,
    pressed: Cell<Option<Instant>>,
    echoed: Cell<Option<Instant>>,
    drawn: Cell<Option<Instant>>,
    /// Frames from the key up to and including the one with its answer.
    frames: Cell<usize>,
}

impl Probe {
    fn attach(window: &gtk::Window, terminal: &vte::Terminal) -> Result<Rc<Probe>, String> {
        let probe = Rc::new(Probe::default());
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let state = probe.clone();
        keys.connect_key_pressed(move |_, _, _, _| {
            if state.pressed.get().is_none() {
                state.pressed.set(Some(Instant::now()));
            }
            glib::Propagation::Proceed
        });
        window.add_controller(keys);
        let state = probe.clone();
        terminal.connect_contents_changed(move |terminal| {
            if state.pressed.get().is_some() && state.echoed.get().is_none() && counter(terminal) == Some(state.wanted.get()) {
                state.echoed.set(Some(Instant::now()));
            }
        });
        // GTK draws in its own paint handler, connected when the window was realized, so this one runs after it.
        let state = probe.clone();
        window.frame_clock().ok_or("the window has no frame clock")?.connect_paint(move |_| {
            if state.pressed.get().is_none() || state.drawn.get().is_some() {
                return;
            }
            state.frames.set(state.frames.get() + 1);
            if state.echoed.get().is_some() {
                state.drawn.set(Some(Instant::now()));
            }
        });
        Ok(probe)
    }
}

struct Sample {
    echo: f64,
    draw: f64,
    stall: f64,
    frames: usize,
}

struct Bench {
    window: gtk::Window,
    probe: Rc<Probe>,
    /// The command that presses and releases one letter key.
    press: Vec<String>,
}

impl Bench {
    /// Sends one key and waits for the first frame after its answer.
    fn sample(&self, key: usize, timeout: Duration) -> Result<Option<Sample>, String> {
        // The key goes to whichever window has the focus, so never send one to another app.
        if !self.window.is_active() {
            return Err("the Stirro window lost the keyboard focus; leave it in front while this runs".into());
        }
        let probe = &self.probe;
        probe.wanted.set(key);
        probe.pressed.set(None);
        probe.echoed.set(None);
        probe.drawn.set(None);
        probe.frames.set(0);
        let mut tool: Child =
            Command::new(&self.press[0]).args(&self.press[1..]).spawn().map_err(|error| format!("could not run {}: {error}", self.press[0]))?;
        let (_, stall) = spin(timeout, || probe.drawn.get().is_some());
        // wtype stays connected for a moment; let the window handle its leaving before the next key.
        let mut status = None;
        spin(Duration::from_secs(5), || {
            status = tool.try_wait().transpose();
            status.is_some()
        });
        let status = status.ok_or_else(|| format!("{} did not end", self.press[0]))?.map_err(|error| error.to_string())?;
        if !status.success() {
            return Err(format!("{} could not press a key ({status})", self.press.join(" ")));
        }
        let (Some(pressed), Some(echoed), Some(drawn)) = (probe.pressed.get(), probe.echoed.get(), probe.drawn.get()) else { return Ok(None) };
        Ok(Some(Sample { echo: ms(pressed, echoed), draw: ms(echoed, drawn), stall, frames: probe.frames.get() }))
    }
}

fn at(values: &[f64], percentile: f64) -> f64 {
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    sorted.get(((sorted.len().max(1) - 1) as f64 * percentile).round() as usize).copied().unwrap_or(f64::NAN)
}

fn run(app: &Rc<App>, name: &str) -> Result<String, String> {
    let window = app.gtk_window();
    window.set_default_size(1200, 760);
    let ids: Vec<_> = {
        let workspace = app.workspace.borrow();
        workspace.saved.tabs.values().flatten().flat_map(|tab| tab.panes.iter().map(|pane| pane.id)).collect()
    };
    let pane = || app.panes.borrow().get(&ids[0]).cloned();
    if !spin(Duration::from_secs(20), || pane().is_some_and(|pane| counter(&pane.terminal) == Some(0))).0 {
        return Err("the pane's program did not start".into());
    }
    let terminal = pane().ok_or("the pane closed")?.terminal.clone();
    for pane in app.panes.borrow().values() {
        pane.terminal.set_cursor_blink_mode(vte::CursorBlinkMode::Off);
    }

    let display = WidgetExt::display(&window);
    let wayland = display.type_().name().contains("Wayland");
    let press = match setting("STIRRO_BENCH_PRESS") {
        Some(command) => command.split_whitespace().map(String::from).collect(),
        // Each wtype connects a new keyboard, and the window redraws when that comes and goes: keep both away from the key.
        None if wayland => ["wtype", "-s", "40", "-k", "a", "-s", "40"].map(String::from).to_vec(),
        None => ["xdotool", "key", "a"].map(String::from).to_vec(),
    };
    spin(Duration::from_secs(2), || false);
    if !window.is_active() && !wayland {
        // Without a window manager (Xvfb) nobody else gives the window the focus.
        let _ = Command::new("xdotool").args(["search", "--onlyvisible", "--pid", &std::process::id().to_string(), "windowfocus"]).status();
    }
    if !spin(Duration::from_secs(5), || window.is_active()).0 {
        return Err("the window did not get the keyboard focus, so keys would go elsewhere. Unlock the screen and click the Stirro window.".into());
    }
    terminal.grab_focus();
    spin(Duration::from_millis(500), || false);

    let refresh = window.surface().and_then(|surface| display.monitor_at_surface(&surface)).map_or(0, |monitor| monitor.refresh_rate());
    let renderer = window.renderer().map_or("unknown", |renderer| renderer.type_().name());
    let place = format!(
        "\"scenario\":\"{name}\",\"display\":\"{}\",\"renderer\":\"{renderer}\",\"refresh_hz\":{:.0}",
        if wayland { "wayland" } else { "x11" },
        f64::from(refresh) / 1000.0
    );
    let bench = Bench { probe: Probe::attach(&window, &terminal)?, window, press };

    if name == "flood" {
        let result = bench.sample(1, Duration::from_secs(60))?.ok_or("the output did not finish")?;
        let seconds = (result.echo + result.draw) / 1000.0;
        return Ok(format!(
            "{{{place},\"mb_per_s\":{:.1},\"seconds\":{seconds:.2},\"fps\":{:.0},\"stall_ms\":{:.1}}}",
            BULK_MB / seconds,
            result.frames as f64 / seconds,
            result.stall
        ));
    }

    let keys = setting("STIRRO_BENCH_KEYS").and_then(|keys| keys.parse().ok()).filter(|keys| *keys > 0).unwrap_or(100_usize);
    let mut samples = Vec::with_capacity(keys);
    for key in 1..=keys + WARM_UP {
        spin(gap(), || false);
        let sample = bench.sample(key, Duration::from_secs(1))?.ok_or_else(|| format!("key {key} had no answer on screen"))?;
        if key > WARM_UP {
            samples.push(sample);
        }
    }
    let frames = samples.iter().map(|sample| sample.frames).sum::<usize>() as f64 / keys as f64;
    let of = |value: fn(&Sample) -> f64| samples.iter().map(value).collect::<Vec<f64>>();
    let (total, echo, draw, stall) = (of(|s| s.echo + s.draw), of(|s| s.echo), of(|s| s.draw), of(|s| s.stall));
    Ok(format!(
        "{{{place},\"keys\":{keys},\"p50\":{:.2},\"p95\":{:.2},\"p99\":{:.2},\"max\":{:.2},\"echo_p50\":{:.2},\"echo_p95\":{:.2},\"draw_p50\":{:.2},\"draw_p95\":{:.2},\"stall_max\":{:.2},\"frames_per_key\":{frames:.2}}}",
        at(&total, 0.5),
        at(&total, 0.95),
        at(&total, 0.99),
        at(&total, 1.0),
        at(&echo, 0.5),
        at(&echo, 0.95),
        at(&draw, 0.5),
        at(&draw, 0.95),
        at(&stall, 1.0),
    ))
}
