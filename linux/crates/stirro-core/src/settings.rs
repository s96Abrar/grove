//! Settings for Stirro on Linux, in `$XDG_CONFIG_HOME/stirro/settings.json`.
//! The fields mirror the Mac's `@AppStorage` preferences (Settings.swift);
//! a missing field takes its default, so older files keep working.
use crate::paths::write_private;
use serde::{Deserialize, Serialize};
use std::path::Path;

pub const MIN_ZOOM: f64 = 0.5;
pub const MAX_ZOOM: f64 = 3.0;
pub const MIN_FONT_SIZE: f64 = 8.0;
pub const MAX_FONT_SIZE: f64 = 32.0;
pub const DEFAULT_FONT_SIZE: f64 = 11.0;
pub const APPEARANCES: [(&str, &str); 3] = [("dark", "Dark"), ("light", "Light"), ("system", "System")];

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// Ctrl+= / Ctrl+- zoom, 0.5–3.0.
    pub font_scale: f64,
    /// Terminal font family; empty means the system monospace font.
    pub font_family: String,
    /// Terminal font size in points, 8–32.
    pub font_size: f64,
    /// "dark", "light" or "system".
    pub appearance: String,
    /// New terminals run in tmux (STIRRO_TMUX=none overrides this).
    pub persistent_terminals: bool,
    /// The reference new worktrees start from.
    pub base_ref: String,
    pub fetch_before_create: bool,
    /// Sort worktrees by attention (failed, waiting, completed, running).
    pub triage_sort: bool,
    /// Read the last rows of each live terminal to spot prompts.
    pub detect_awaiting_input: bool,
    /// Desktop notification when a worktree starts waiting.
    pub notify_awaiting_input: bool,
    pub compact_sidebar: bool,
    pub github_enabled: bool,
    pub show_pull_request_status: bool,
    /// The preferred "Open in" target (open_target ids).
    pub open_application: String,
    /// "auto", "highPerformance" or "efficient" (the Mac's `performanceProfile`).
    pub performance_profile: String,
    /// List archived worktrees in the sidebar (Settings → General; the Mac's `showArchived`).
    pub show_archived: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            font_scale: 1.0,
            font_family: String::new(),
            font_size: DEFAULT_FONT_SIZE,
            appearance: "dark".into(),
            persistent_terminals: true,
            base_ref: "HEAD".into(),
            fetch_before_create: false,
            triage_sort: true,
            detect_awaiting_input: true,
            notify_awaiting_input: false,
            compact_sidebar: false,
            github_enabled: false,
            show_pull_request_status: false,
            open_application: "vscode".into(),
            performance_profile: "auto".into(),
            show_archived: false,
        }
    }
}

impl Settings {
    /// `delta` steps of 0.1; 0 resets to 100%. The result stays within 50%–300%.
    pub fn zoom(&mut self, delta: i32) {
        self.font_scale = if delta == 0 { 1.0 } else { ((self.font_scale * 10.0).round() + f64::from(delta)).clamp(MIN_ZOOM * 10.0, MAX_ZOOM * 10.0) / 10.0 };
    }

    /// Clamps numbers and replaces unknown or empty values with defaults.
    pub fn sanitized(mut self) -> Settings {
        let defaults = Settings::default();
        self.font_scale = if self.font_scale.is_finite() { self.font_scale.clamp(MIN_ZOOM, MAX_ZOOM) } else { 1.0 };
        self.font_size = if self.font_size.is_finite() { self.font_size.clamp(MIN_FONT_SIZE, MAX_FONT_SIZE) } else { DEFAULT_FONT_SIZE };
        if !APPEARANCES.iter().any(|(id, _)| *id == self.appearance) {
            self.appearance = defaults.appearance;
        }
        if self.base_ref.trim().is_empty() {
            self.base_ref = defaults.base_ref;
        }
        self.base_ref = self.base_ref.trim().to_string();
        self.performance_profile = crate::performance::Profile::from_id(&self.performance_profile).id().to_string();
        self
    }

    /// The Pango font description for terminals, e.g. "JetBrains Mono 12".
    pub fn font_description(&self) -> String {
        let family = if self.font_family.trim().is_empty() { "Monospace" } else { self.font_family.trim() };
        format!("{family} {}", self.font_size)
    }

    /// Whether waiting-for-input notifications can be sent (they need detection).
    pub fn notifications_enabled(&self) -> bool {
        self.detect_awaiting_input && self.notify_awaiting_input
    }

    /// Whether pull request badges are looked up.
    pub fn pull_requests_enabled(&self) -> bool {
        self.github_enabled && self.show_pull_request_status
    }
}

/// Why a base reference is not accepted, or None.
pub fn base_ref_problem(value: &str) -> Option<&'static str> {
    let value = value.trim();
    if value.starts_with('-') {
        Some("A base reference cannot start with a hyphen.")
    } else if value.chars().any(|c| c.is_whitespace() || c.is_control()) {
        Some("A base reference cannot contain spaces.")
    } else {
        None
    }
}

/// Reads the settings; a missing or unreadable file gives the defaults.
pub fn load(path: &Path) -> Settings {
    let settings: Settings = std::fs::read(path).ok().and_then(|data| serde_json::from_slice(&data).ok()).unwrap_or_default();
    settings.sanitized()
}

pub fn save(path: &Path, settings: &Settings) -> Result<(), String> {
    let data = serde_json::to_vec_pretty(settings).map_err(|error| error.to_string())?;
    write_private(path, &data)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn show_archived_is_remembered_under_the_mac_key() {
        let settings = Settings { show_archived: true, ..Settings::default() };
        let json = serde_json::to_value(&settings).expect("json");
        assert_eq!(json["showArchived"], true);
        let older: Settings = serde_json::from_str("{}").expect("older file");
        assert!(!older.show_archived, "a file without the key hides archived worktrees");
    }

    #[test]
    fn zoom_steps_clamp_and_reset() {
        let mut settings = Settings::default();
        settings.zoom(1);
        assert_eq!(settings.font_scale, 1.1);
        settings.zoom(100);
        assert_eq!(settings.font_scale, MAX_ZOOM);
        settings.zoom(0);
        assert_eq!(settings.font_scale, 1.0);
        settings.zoom(-100);
        assert_eq!(settings.font_scale, MIN_ZOOM);
    }

    #[test]
    fn an_old_file_with_only_the_zoom_keeps_working() {
        let settings: Settings = serde_json::from_str(r#"{"fontScale": 1.3}"#).expect("old file");
        let settings = settings.sanitized();
        assert_eq!(settings.font_scale, 1.3);
        assert_eq!(settings.base_ref, "HEAD");
        assert!(settings.persistent_terminals && settings.triage_sort && settings.detect_awaiting_input);
        assert!(!settings.notify_awaiting_input && !settings.github_enabled);
    }

    #[test]
    fn bad_values_fall_back() {
        let settings = Settings { appearance: "neon".into(), base_ref: " ".into(), font_size: 99.0, ..Settings::default() }.sanitized();
        assert_eq!((settings.appearance.as_str(), settings.base_ref.as_str(), settings.font_size), ("dark", "HEAD", MAX_FONT_SIZE));
        assert_eq!(Settings::default().font_description(), "Monospace 11");
        assert_eq!(base_ref_problem("--all"), Some("A base reference cannot start with a hyphen."));
        assert_eq!(base_ref_problem("origin/main"), None);
        let profile = Settings { performance_profile: "turbo".into(), ..Settings::default() }.sanitized();
        assert_eq!(profile.performance_profile, "auto");
    }
}
