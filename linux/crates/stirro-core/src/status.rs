//! Port of Sources/Stirro/WorktreeStatus.swift (parse and sortRank), plus the
//! Linux terminal states and the roll-up of a worktree's panes.

/// Semantic status of a worktree or pane.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorktreeStatus {
    AwaitingInput,
    Failed,
    /// An agent stopped working and the user has not looked at it yet.
    Finished,
    Completed,
    Running,
    Idle,
    Ended,
    Starting,
}

impl WorktreeStatus {
    /// Whether the user should look: a failure, a question or a finished agent.
    pub fn needs_attention(self) -> bool {
        matches!(self, WorktreeStatus::Failed | WorktreeStatus::AwaitingInput | WorktreeStatus::Finished)
    }

    /// Triage precedence: failed first (needs action), then awaiting input, then finished and completed, then running.
    pub fn sort_rank(self) -> u8 {
        match self {
            WorktreeStatus::Failed => 0,
            WorktreeStatus::AwaitingInput => 1,
            WorktreeStatus::Finished | WorktreeStatus::Completed => 2,
            WorktreeStatus::Running => 3,
            WorktreeStatus::Idle | WorktreeStatus::Ended | WorktreeStatus::Starting => 4,
        }
    }

    /// The sidebar mark (the Mac uses SF Symbols in the same colours).
    pub fn symbol(self) -> &'static str {
        match self {
            WorktreeStatus::AwaitingInput => "?",
            WorktreeStatus::Failed => "!",
            WorktreeStatus::Finished | WorktreeStatus::Completed => "✓",
            WorktreeStatus::Running => "▶",
            WorktreeStatus::Idle => "•",
            WorktreeStatus::Ended => "◦",
            WorktreeStatus::Starting => "◌",
        }
    }

    /// The CSS class that colours this status: orange only for waiting for input, red for failures.
    pub fn css_class(self) -> &'static str {
        match self {
            WorktreeStatus::AwaitingInput => "status-awaiting",
            WorktreeStatus::Failed => "status-failed",
            WorktreeStatus::Finished => "status-finished",
            WorktreeStatus::Completed => "status-completed",
            WorktreeStatus::Running => "status-running",
            WorktreeStatus::Idle => "status-idle",
            WorktreeStatus::Ended => "status-ended",
            WorktreeStatus::Starting => "status-starting",
        }
    }

    /// The accessibility label used by the Mac app (also in the sidebar tooltip).
    pub fn label(self) -> &'static str {
        match self {
            WorktreeStatus::AwaitingInput => "Awaiting input",
            WorktreeStatus::Failed => "Failed",
            WorktreeStatus::Finished => "Finished, your turn",
            WorktreeStatus::Completed => "Completed, ready for review",
            WorktreeStatus::Running => "Running",
            WorktreeStatus::Idle => "Idle",
            WorktreeStatus::Ended => "Ended",
            WorktreeStatus::Starting => "Starting",
        }
    }
}

/// The headline of a pane's inline error banner (WorktreeStatus.failureTitle); None unless `state` failed.
pub fn failure_title(state: &str) -> Option<String> {
    if parse(state) != WorktreeStatus::Failed {
        return None;
    }
    if state.starts_with("Launch failed") {
        return Some("Terminal failed to start".into());
    }
    if state == "Exited signal" {
        return Some("Session ended by a signal".into());
    }
    Some(format!("Session ended with exit code {}", state.strip_prefix("Exited ").unwrap_or(state)))
}

/// Maps every Mac `Session.state` string to a status (WorktreeStatus.parse).
pub fn parse(state: &str) -> WorktreeStatus {
    match state {
        "Starting" => return WorktreeStatus::Starting,
        "Shell" => return WorktreeStatus::Idle,
        "Ended" => return WorktreeStatus::Ended,
        "Program active" => return WorktreeStatus::Running,
        "Awaiting input" => return WorktreeStatus::AwaitingInput,
        "Exited" => return WorktreeStatus::Idle,
        _ => {}
    }
    if state.starts_with("Launch failed") {
        return WorktreeStatus::Failed;
    }
    if let Some(code) = state.strip_prefix("Exited ") {
        if code == "signal" {
            return WorktreeStatus::Failed;
        }
        return match code.parse::<i64>() {
            Ok(0) => WorktreeStatus::Completed,
            _ => WorktreeStatus::Failed,
        };
    }
    WorktreeStatus::Idle
}

/// The state of one terminal pane on Linux. `ProgramActive` and
/// `ProgramAwaitingInput` are never produced here (there is no OSC 7501 yet);
/// they exist so the shared fixtures can name every Mac state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TerminalState {
    Starting,
    Shell,
    /// `None` when the program was stopped by a signal.
    Exited(Option<i32>),
    Ended,
    LaunchFailed(String),
    ProgramActive,
    ProgramAwaitingInput,
}

impl TerminalState {
    /// From a wait status, as VTE's `child-exited` reports it.
    pub fn from_wait_status(status: i32) -> TerminalState {
        if status & 0x7f == 0 {
            TerminalState::Exited(Some((status >> 8) & 0xff))
        } else {
            TerminalState::Exited(None)
        }
    }

    /// The Mac `Session.state` string for this state.
    pub fn as_mac_state(&self) -> String {
        match self {
            TerminalState::Starting => "Starting".into(),
            TerminalState::Shell => "Shell".into(),
            TerminalState::Exited(Some(code)) => format!("Exited {code}"),
            TerminalState::Exited(None) => "Exited signal".into(),
            TerminalState::Ended => "Ended".into(),
            TerminalState::LaunchFailed(message) => format!("Launch failed: {message}"),
            TerminalState::ProgramActive => "Program active".into(),
            TerminalState::ProgramAwaitingInput => "Awaiting input".into(),
        }
    }

    /// The inverse of `as_mac_state` for the strings the fixtures use.
    pub fn from_mac_state(state: &str) -> TerminalState {
        match state {
            "Starting" => TerminalState::Starting,
            "Shell" => TerminalState::Shell,
            "Ended" => TerminalState::Ended,
            "Program active" => TerminalState::ProgramActive,
            "Awaiting input" => TerminalState::ProgramAwaitingInput,
            "Exited signal" => TerminalState::Exited(None),
            other => {
                if let Some(message) = other.strip_prefix("Launch failed: ") {
                    TerminalState::LaunchFailed(message.to_string())
                } else if let Some(code) = other.strip_prefix("Exited ") {
                    TerminalState::Exited(code.parse().ok())
                } else {
                    TerminalState::Exited(None)
                }
            }
        }
    }

    /// Whether the visible screen is sampled for a prompt (only live shells, as on the Mac).
    pub fn samples_screen(&self) -> bool {
        matches!(self, TerminalState::Shell | TerminalState::ProgramActive)
    }
}

/// One pane at sampling time: its state (None: no session yet), whether a prompt is on screen, and
/// whether an agent in it is working or has finished.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PaneSample {
    pub state: Option<TerminalState>,
    pub prompt_on_screen: bool,
    pub working: bool,
    pub finished: bool,
}

/// The status of one pane, including the prompt rule (Workspace.status(for:)).
pub fn pane_status(sample: &PaneSample) -> WorktreeStatus {
    let Some(state) = &sample.state else { return WorktreeStatus::Starting };
    let parsed = parse(&state.as_mac_state());
    if !(state.samples_screen() && matches!(parsed, WorktreeStatus::Idle | WorktreeStatus::Running)) {
        return parsed;
    }
    match sample {
        PaneSample { prompt_on_screen: true, .. } => WorktreeStatus::AwaitingInput,
        PaneSample { working: true, .. } => WorktreeStatus::Running,
        PaneSample { finished: true, .. } => WorktreeStatus::Finished,
        _ => parsed,
    }
}

/// The most attention-worthy pane wins. Ties keep the first pane (Swift's `min`).
pub fn rollup(samples: &[PaneSample]) -> WorktreeStatus {
    samples.iter().map(pane_status).min_by_key(|status| status.sort_rank()).unwrap_or(WorktreeStatus::Idle)
}
