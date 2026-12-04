//! When the launcher goes back to its root after being hidden (Settings > Reset to Root). `reset_after_secs` in
//! `config.toml` is the default; what is chosen in Settings is remembered and wins.

use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResetPolicy {
    /// Every time it is shown.
    Always,
    TenSeconds,
    OneMinute,
    /// It keeps the screen and the search until the user leaves them.
    Never,
}

impl ResetPolicy {
    pub const ALL: [ResetPolicy; 4] = [ResetPolicy::Always, ResetPolicy::TenSeconds, ResetPolicy::OneMinute, ResetPolicy::Never];

    pub fn as_str(self) -> &'static str {
        match self {
            ResetPolicy::Always => "always",
            ResetPolicy::TenSeconds => "10s",
            ResetPolicy::OneMinute => "1m",
            ResetPolicy::Never => "never",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|p| p.as_str() == s)
    }

    pub fn label(self) -> &'static str {
        match self {
            ResetPolicy::Always => "Always",
            ResetPolicy::TenSeconds => "After 10 seconds",
            ResetPolicy::OneMinute => "After 1 minute",
            ResetPolicy::Never => "Never",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            ResetPolicy::Always => "Every time it opens, it starts at the root with an empty search",
            ResetPolicy::TenSeconds => "Keeps where you were if you come back within 10 seconds",
            ResetPolicy::OneMinute => "Keeps where you were if you come back within a minute",
            ResetPolicy::Never => "Always opens where you left it",
        }
    }

    /// How long it may stay hidden before the next show starts at the root.
    pub fn after(self) -> Duration {
        match self {
            ResetPolicy::Always => Duration::ZERO,
            ResetPolicy::TenSeconds => Duration::from_secs(10),
            ResetPolicy::OneMinute => Duration::from_secs(60),
            ResetPolicy::Never => Duration::MAX,
        }
    }

    /// The policy for a duration, `None` for one only `config.toml` can express (30 s…).
    pub fn from_duration(d: Duration) -> Option<Self> {
        Self::ALL.into_iter().find(|p| p.after() == d)
    }
}

/// What Settings shows for a duration.
pub fn label_of(d: Duration) -> String {
    match ResetPolicy::from_duration(d) {
        Some(p) => p.label().into(),
        None => format!("After {} seconds (config.toml)", d.as_secs()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn policies_round_trip_and_map_back_from_durations() {
        for p in ResetPolicy::ALL {
            assert_eq!(ResetPolicy::parse(p.as_str()), Some(p));
            assert_eq!(ResetPolicy::from_duration(p.after()), Some(p));
        }
        assert_eq!(ResetPolicy::parse("often"), None);
        assert_eq!(ResetPolicy::from_duration(Duration::from_secs(30)), None);
        assert_eq!(label_of(Duration::from_secs(30)), "After 30 seconds (config.toml)");
        assert_eq!(label_of(Duration::ZERO), "Always");
    }
}
