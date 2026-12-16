//! The performance profile (the Mac's PerformanceProfile.swift): Auto, High
//! Performance or Efficient, and the tier it gives. On Linux, Auto follows the
//! system's power saver mode (GLib's power profile monitor) instead of macOS
//! Low Power Mode and thermal pressure. Efficient reads change counts without
//! line counts and less often, stops terminal cursors blinking and turns off
//! GTK animations.

/// What the user chose, saved in settings.json under the Mac's raw values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Profile {
    Auto,
    HighPerformance,
    Efficient,
}

/// What is in effect.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tier {
    HighPerformance,
    Efficient,
}

pub const PROFILES: [Profile; 3] = [Profile::Auto, Profile::HighPerformance, Profile::Efficient];

/// The trigger Auto reacts to.
pub const POWER_SAVER: &str = "Power saver enabled";
/// What the profiles change, for the header menu and Settings → Performance.
pub const EXPLANATION: &str = "Efficient reads change counts without line counts and every 15 s instead of 5 s, keeps terminal cursors steady and turns off animations. Auto follows the system's power saver mode.";

impl Profile {
    pub fn id(self) -> &'static str {
        match self {
            Profile::Auto => "auto",
            Profile::HighPerformance => "highPerformance",
            Profile::Efficient => "efficient",
        }
    }

    /// An unknown or empty value is Auto, as on the Mac.
    pub fn from_id(id: &str) -> Profile {
        PROFILES.into_iter().find(|profile| profile.id() == id).unwrap_or(Profile::Auto)
    }

    pub fn label(self) -> &'static str {
        match self {
            Profile::Auto => "Auto (System-Aware)",
            Profile::HighPerformance => "High Performance",
            Profile::Efficient => "Efficient",
        }
    }

    /// The tier for this choice while `triggers` are active (Auto is Efficient while any is).
    pub fn tier(self, triggers: &[&str]) -> Tier {
        match self {
            Profile::Auto if triggers.is_empty() => Tier::HighPerformance,
            Profile::Auto | Profile::Efficient => Tier::Efficient,
            Profile::HighPerformance => Tier::HighPerformance,
        }
    }
}

impl Tier {
    /// The pill's text (fixed short labels, as on the Mac).
    pub fn short_label(self) -> &'static str {
        match self {
            Tier::HighPerformance => "High Perf",
            Tier::Efficient => "Efficient",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Tier::HighPerformance => "High Performance",
            Tier::Efficient => "Efficient",
        }
    }

    /// The pill's accessible name (the Mac's VoiceOver label).
    pub fn accessible_label(self) -> String {
        format!("Performance profile: {}", self.label())
    }

    /// Seconds between change-count refreshes (the Mac's `statusPollInterval`).
    pub fn slow_ticks(self) -> u64 {
        match self {
            Tier::HighPerformance => 5,
            Tier::Efficient => 15,
        }
    }

    /// Whether the sidebar reads added and removed line counts (Efficient shows "•" only).
    pub fn line_counts(self) -> bool {
        self == Tier::HighPerformance
    }

    /// Whether terminal cursors blink and GTK animates.
    pub fn animations(self) -> bool {
        self == Tier::HighPerformance
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_follows_the_power_saver() {
        assert_eq!(Profile::Auto.tier(&[]), Tier::HighPerformance);
        assert_eq!(Profile::Auto.tier(&[POWER_SAVER]), Tier::Efficient);
        assert_eq!(Profile::HighPerformance.tier(&[POWER_SAVER]), Tier::HighPerformance);
        assert_eq!(Profile::Efficient.tier(&[]), Tier::Efficient);
    }

    #[test]
    fn ids_are_the_mac_raw_values() {
        assert_eq!(PROFILES.map(Profile::id), ["auto", "highPerformance", "efficient"]);
        assert_eq!(Profile::from_id("efficient"), Profile::Efficient);
        assert_eq!(Profile::from_id("turbo"), Profile::Auto);
        assert_eq!(Tier::Efficient.accessible_label(), "Performance profile: Efficient");
        assert_eq!((Tier::Efficient.slow_ticks(), Tier::HighPerformance.slow_ticks()), (15, 5));
    }
}
