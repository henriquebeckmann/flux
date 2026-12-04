//! The user's shell: its history file and running a command with it.

use std::path::PathBuf;
use std::process::Command;

fn var(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.is_empty())
}

/// `$SHELL`, or `/bin/sh` when it is not set.
fn shell() -> String {
    var("SHELL").unwrap_or_else(|| "/bin/sh".into())
}

/// Where the history of the shell named `kind` (the file name of `$SHELL`) lives.
fn history_path(kind: &str) -> Option<PathBuf> {
    let home = var("HOME").map(PathBuf::from);
    let histfile = var("HISTFILE").map(PathBuf::from);
    match kind {
        "zsh" => histfile.or_else(|| home.map(|h| h.join(".zsh_history"))),
        "bash" => histfile.or_else(|| home.map(|h| h.join(".bash_history"))),
        "fish" => {
            let data = var("XDG_DATA_HOME").map(PathBuf::from).or_else(|| home.map(|h| h.join(".local/share")))?;
            Some(data.join("fish/fish_history"))
        }
        _ => None,
    }
}

/// The history file of the user's shell: the shell's name (`zsh`, `bash`, `fish`…) and the raw bytes
/// (empty when there is no file). Parsing is up to the caller (`flux_core::shell`).
pub fn read_history() -> (String, Vec<u8>) {
    let shell = shell();
    let name = shell.rsplit('/').next().unwrap_or(&shell).to_string();
    let data = history_path(&name).and_then(|p| std::fs::read(p).ok()).unwrap_or_default();
    (name, data)
}

/// Runs `command` with the user's shell, detached from the launcher. Not interactive (`-c`): an interactive
/// shell loads the whole rc file first (~700 ms with oh-my-zsh), so aliases and functions defined there are not available.
pub fn run(command: &str) -> Result<(), String> {
    let shell = shell();
    let mut cmd = Command::new(&shell);
    cmd.args(["-c", command]);
    crate::apps::spawn_detached(cmd).map_err(|e| format!("cannot run with {shell}: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_shell_has_its_own_history_file() {
        // Only the HISTFILE-less defaults are checked, from a known HOME.
        let home = PathBuf::from(var("HOME").unwrap_or_else(|| "/home/x".into()));
        if var("HISTFILE").is_none() {
            assert_eq!(history_path("zsh"), Some(home.join(".zsh_history")));
            assert_eq!(history_path("bash"), Some(home.join(".bash_history")));
        }
        assert!(history_path("fish").is_some_and(|p| p.ends_with("fish/fish_history")));
        assert_eq!(history_path("nu"), None);
    }
}
