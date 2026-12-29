//! Putting text into the application behind the launcher: copy it (`wl-copy`, which keeps serving it after the
//! launcher is gone), wait for that application to have the keyboard again, then press Ctrl+V for it with `wtype`
//! (a virtual keyboard, which compositors with the virtual-keyboard protocol accept: Hyprland, sway, KDE…).

use std::io::Write;
use std::process::{Command, Stdio};
use std::time::Duration;

/// How long the hidden launcher's surface takes to give the keyboard back to the window behind it.
const FOCUS_RETURN: Duration = Duration::from_millis(150);

/// What [`paste`] managed to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pasted {
    /// The text was copied and Ctrl+V pressed.
    Pasted,
    /// Only copied: `wtype` is not installed (or failed); the user pastes by hand.
    Copied(String),
}

/// Copies `text`, then (after the launcher hid) presses Ctrl+V in the focused window. Blocks for a moment: call it
/// off the UI thread. `Err` when the text could not even be copied.
pub fn paste(text: &str) -> Result<Pasted, String> {
    copy_text(text)?;
    std::thread::sleep(FOCUS_RETURN);
    Ok(match press_ctrl_v("wtype") {
        Ok(()) => Pasted::Pasted,
        Err(e) => Pasted::Copied(e),
    })
}

/// Puts plain text on the clipboard with `wl-copy`.
pub fn copy_text(text: &str) -> Result<(), String> {
    let mut child = Command::new("wl-copy")
        .args(["--type", "text/plain;charset=utf-8"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("cannot run wl-copy: {e}"))?;
    child.stdin.take().ok_or("no stdin")?.write_all(text.as_bytes()).map_err(|e| e.to_string())?;
    // wl-copy forks to serve the selection once it has read everything; this returns quickly.
    child.wait().map_err(|e| e.to_string())?;
    Ok(())
}

/// `wtype -M ctrl -k v -m ctrl`: Ctrl down, V, Ctrl up.
fn press_ctrl_v(program: &str) -> Result<(), String> {
    let status = Command::new(program)
        .args(["-M", "ctrl", "-k", "v", "-m", "ctrl"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|e| format!("cannot run {program}: {e}"))?;
    if status.success() { Ok(()) } else { Err(format!("{program} failed ({status})")) }
}

/// A desktop notification (`notify-send`), best effort: nothing happens without one.
pub fn notify(title: &str, body: &str) {
    let _ = Command::new("notify-send").args(["--app-name=Flux", title, body]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_key_presser_is_reported_not_fatal() {
        let e = press_ctrl_v("/nonexistent/wtype").unwrap_err();
        assert!(e.starts_with("cannot run /nonexistent/wtype"), "{e}");
    }
}
