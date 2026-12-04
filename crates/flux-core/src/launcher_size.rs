//! How big the launcher window is (Settings > Launcher Size). The shell reads it when it opens the window.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LauncherSize {
    Compact,
    #[default]
    Medium,
    Large,
}

impl LauncherSize {
    pub const ALL: [LauncherSize; 3] = [LauncherSize::Compact, LauncherSize::Medium, LauncherSize::Large];

    pub fn as_str(self) -> &'static str {
        match self {
            LauncherSize::Compact => "compact",
            LauncherSize::Medium => "medium",
            LauncherSize::Large => "large",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|v| v.as_str() == s)
    }

    pub fn label(self) -> &'static str {
        match self {
            LauncherSize::Compact => "Compact",
            LauncherSize::Medium => "Medium",
            LauncherSize::Large => "Large",
        }
    }

    /// Window width and height in logical pixels.
    pub fn dimensions(self) -> (u32, u32) {
        match self {
            LauncherSize::Compact => (680, 440),
            LauncherSize::Medium => (860, 580),
            LauncherSize::Large => (1040, 700),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_round_trip_and_grow() {
        for s in LauncherSize::ALL {
            assert_eq!(LauncherSize::parse(s.as_str()), Some(s));
        }
        assert_eq!(LauncherSize::parse("huge"), None);
        let area = |s: LauncherSize| s.dimensions().0 * s.dimensions().1;
        assert!(area(LauncherSize::Compact) < area(LauncherSize::Medium) && area(LauncherSize::Medium) < area(LauncherSize::Large));
    }
}
