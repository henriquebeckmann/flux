//! Opening a link in a browser that is already running. The desktop's default handler starts the default
//! browser even when another one is open; here a running browser gets the link (as a new tab) and only when
//! none runs does the caller fall back to the default handler.

use std::{collections::HashSet, process::Command};

struct Browser {
    /// The name the main process shows in `/proc/<pid>/comm` (the kernel keeps 15 characters).
    comm: &'static str,
    /// What to run with the link; the browser hands it to the running instance.
    command: &'static str,
    /// Start of its desktop-file id, to tell if it is the default browser.
    desktop: &'static str,
}

const BROWSERS: &[Browser] = &[
    Browser { comm: "firefox", command: "firefox", desktop: "firefox" },
    Browser { comm: "firefox-bin", command: "firefox", desktop: "firefox" },
    Browser { comm: "zen", command: "zen-browser", desktop: "zen" },
    Browser { comm: "librewolf", command: "librewolf", desktop: "librewolf" },
    Browser { comm: "brave", command: "brave", desktop: "brave" },
    Browser { comm: "chrome", command: "google-chrome-stable", desktop: "google-chrome" },
    Browser { comm: "chromium", command: "chromium", desktop: "chromium" },
    Browser { comm: "vivaldi-bin", command: "vivaldi", desktop: "vivaldi" },
    Browser { comm: "msedge", command: "microsoft-edge-stable", desktop: "microsoft-edge" },
    Browser { comm: "opera", command: "opera", desktop: "opera" },
    Browser { comm: "epiphany", command: "epiphany", desktop: "org.gnome.epiphany" },
    Browser { comm: "falkon", command: "falkon", desktop: "org.kde.falkon" },
];

/// The running browser to use: the default one if it runs, else the first running (in the order above).
fn pick<'a>(running: &HashSet<String>, default_desktop: Option<&str>, installed: impl Fn(&str) -> bool) -> Option<&'a Browser> {
    let mut candidates = BROWSERS.iter().filter(|b| running.contains(b.comm) && installed(b.command));
    let all: Vec<&Browser> = candidates.by_ref().collect();
    default_desktop.and_then(|d| all.iter().copied().find(|b| d.starts_with(b.desktop))).or_else(|| all.first().copied())
}

/// The names of the running processes.
fn running() -> HashSet<String> {
    let Ok(dir) = std::fs::read_dir("/proc") else { return HashSet::new() };
    dir.flatten()
        .filter(|e| e.file_name().to_string_lossy().bytes().all(|b| b.is_ascii_digit()))
        .filter_map(|e| std::fs::read_to_string(e.path().join("comm")).ok())
        .map(|c| c.trim().to_string())
        .collect()
}

fn default_browser() -> Option<String> {
    let out = Command::new("xdg-mime").args(["query", "default", "x-scheme-handler/https"]).output().ok()?;
    let id = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (!id.is_empty()).then_some(id)
}

/// Gives `url` to a running browser. `false` when none runs (or it could not be started): open it the usual way.
pub fn open_in_running(url: &str) -> bool {
    let running = running();
    let default = default_browser();
    let Some(browser) = pick(&running, default.as_deref(), crate::apps::executable_exists) else { return false };
    let mut cmd = Command::new(browser.command);
    cmd.arg(url);
    match crate::apps::spawn_detached(cmd) {
        Ok(()) => true,
        Err(e) => {
            log::warn!("cannot hand the link to {}: {e}", browser.command);
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(names: &[&str]) -> HashSet<String> {
        names.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn a_running_browser_is_used_even_when_it_is_not_the_default() {
        let all = |_: &str| true;
        assert_eq!(pick(&set(&["firefox", "zsh"]), Some("brave-browser.desktop"), all).unwrap().command, "firefox");
    }

    #[test]
    fn the_default_browser_wins_when_it_runs_too() {
        let all = |_: &str| true;
        assert_eq!(pick(&set(&["firefox", "brave"]), Some("brave-browser.desktop"), all).unwrap().command, "brave");
        assert_eq!(pick(&set(&["firefox", "brave"]), None, all).unwrap().command, "firefox", "no default known: the first listed");
    }

    #[test]
    fn no_running_browser_means_the_default_handler_does_it() {
        assert!(pick(&set(&["zsh", "firefox-esr"]), Some("brave-browser.desktop"), |_| true).is_none());
        assert!(pick(&set(&["firefox"]), None, |_| false).is_none(), "one that cannot be started is skipped");
    }
}
