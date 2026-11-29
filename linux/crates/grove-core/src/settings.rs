//! Settings for the Linux preview. Only the terminal font zoom is stored, in
//! `$XDG_CONFIG_HOME/grove/settings.json`.
use crate::paths::write_private;
use serde::{Deserialize, Serialize};
use std::path::Path;

pub const MIN_ZOOM: f64 = 0.5;
pub const MAX_ZOOM: f64 = 3.0;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub font_scale: f64,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { font_scale: 1.0 }
    }
}

impl Settings {
    /// `delta` steps of 0.1; 0 resets to 100%. The result stays within 50%–300%.
    pub fn zoom(&mut self, delta: i32) {
        self.font_scale = if delta == 0 {
            1.0
        } else {
            ((self.font_scale * 10.0).round() + f64::from(delta)).clamp(MIN_ZOOM * 10.0, MAX_ZOOM * 10.0) / 10.0
        };
    }
}

/// Reads the settings; a missing or unreadable file gives the defaults.
pub fn load(path: &Path) -> Settings {
    let mut settings: Settings = std::fs::read(path).ok().and_then(|data| serde_json::from_slice(&data).ok()).unwrap_or_default();
    settings.font_scale = settings.font_scale.clamp(MIN_ZOOM, MAX_ZOOM);
    settings
}

pub fn save(path: &Path, settings: &Settings) -> Result<(), String> {
    let data = serde_json::to_vec_pretty(settings).map_err(|error| error.to_string())?;
    write_private(path, &data)
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
