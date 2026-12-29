//! Built-in screens for managing extensions ("Manage Extensions"). They are ordinary view trees
//! built by the core (no Lua); their actions are [`NativeAction`]s the core executes itself.

use std::collections::HashMap;

use flux_api::*;

use crate::clipboard::{self, ClipEntry, ClipKind};
use crate::logs::LogLine;
use crate::quicklinks::{Kind, Quicklink};

mod calculator_screen;
mod clipboard_screens;
mod custom_command_screens;
mod emoji_screen;
mod extension_screens;
mod quicklink_screens;
mod settings_screens;
mod shell_screens;
mod snippet_screens;

pub use calculator_screen::*;
pub use clipboard_screens::*;
pub use custom_command_screens::*;
pub use emoji_screen::*;
pub use extension_screens::*;
pub use quicklink_screens::*;
pub use settings_screens::*;
pub use shell_screens::*;
pub use snippet_screens::*;

#[derive(Debug, Clone, PartialEq)]
pub enum NativeAction {
    ShowInfo(String),
    /// Open the screen that turns the commands of an extension on and off.
    ShowCommands(String),
    SetCommandEnabled {
        ext: String,
        id: String,
        enabled: bool,
    },
    Toggle {
        name: String,
        enable: bool,
    },
    Reload(String),
    ShowLogs(String),
    ShowErrors(String),
    Remove(String),
    OpenFolder(String),
    CopyPath(String),
    /// Take a permission away from an extension (`revoke`) or give it back; reloads the extension.
    /// Open Settings > Applications.
    OpenApplications,
    /// Open Settings > Fallback Commands.
    OpenFallbacks,
    /// Run a custom command (asking for its arguments first, if it has any).
    RunCustomCommand(i64),
    CreateCustomCommand,
    EditCustomCommand(i64),
    DuplicateCustomCommand(i64),
    DeleteCustomCommand(i64),
    /// Expand a snippet (asking for its arguments first) and paste it into the window behind, or only copy it.
    PasteSnippet(String),
    CopySnippet(String),
    CreateSnippet,
    EditSnippet(String),
    DuplicateSnippet(String),
    DeleteSnippet(String),
    OpenSnippetsFolder,
    SetFallbackEnabled {
        id: String,
        enabled: bool,
    },
    /// Move a fallback this many places (negative = up).
    MoveFallback {
        id: String,
        delta: isize,
    },
    /// Open Settings > Clipboard History Limit.
    OpenClipboardLimit,
    /// Open Settings > Reset to Root.
    OpenResetPolicy,
    SetResetPolicy(crate::ResetPolicy),
    /// Open Settings > Launcher Size.
    OpenLauncherSize,
    SetLauncherSize(crate::LauncherSize),
    /// Keep this many clipboard-history entries.
    SetClipboardLimit(usize),
    /// Forget how often and how recently everything was used.
    ResetHistory,
    /// Turn the remembering of launches and searches (and the ranking built on it) on or off.
    SetHistoryEnabled(bool),
    SetErrorSound(bool),
    SetRootSubtitles(bool),
    /// Copy the text and close the launcher.
    CopyAndClose(String),
    /// Run a command with the user's shell, detached, and close the launcher.
    RunShell(String),
    /// Show or hide the detail panel of the Shell History screen.
    ToggleShellDetail,
    /// Run a command and show its output in a new screen.
    ExecShell(String),
    /// Run the command of the open output screen again, in place.
    RerunShell {
        command: String,
        args: Vec<String>,
    },
    /// Run a saved command detached with its positional parameters, and close the launcher.
    RunScript {
        command: String,
        args: Vec<String>,
    },
    /// Remove one calculation from the calculator history.
    DeleteCalc(String),
    ClearCalcHistory,
    /// Leave the calculator history and put the text in the launcher's search, to edit or continue it.
    EditCalc(String),
    /// Put a clipboard-history entry back on the clipboard and close the launcher.
    CopyClip {
        kind: ClipKind,
        content: String,
    },
    /// Remove one entry from the clipboard history.
    DeleteClip(i64),
    /// Open a link of the clipboard history in the browser and close the launcher.
    OpenLink(String),
    ClearClipboard,
    /// Show or hide the detail panel of the Clipboard History screen.
    ToggleClipboardDetail,
    /// Open a quicklink in the browser and close the launcher.
    OpenQuicklink(i64),
    /// Open the form to create a quicklink.
    CreateQuicklink,
    EditQuicklink(i64),
    /// Save a copy of a quicklink (without its keyword, which is unique).
    DuplicateQuicklink(i64),
    DeleteQuicklink(i64),
    /// Hide an installed application from the root list and search, or show it again.
    SetAppHidden {
        id: String,
        hidden: bool,
    },
    SetPermission {
        name: String,
        cap: String,
        revoke: bool,
    },
}

pub struct Native {
    pub node: ViewNode,
    pub actions: HashMap<u64, NativeAction>,
}

struct Ids {
    next: u64,
    map: HashMap<u64, NativeAction>,
}

impl Ids {
    fn new() -> Self {
        Self { next: 0, map: HashMap::new() }
    }

    fn action(&mut self, title: &str, a: NativeAction) -> ActionSpec {
        self.next += 1;
        self.map.insert(self.next, a);
        ActionSpec { id: self.next, title: title.into(), ..Default::default() }
    }
}

fn icon(name: &str, tint: &str) -> Icon {
    Icon { kind: IconKind::Named(name.into()), tint: Some(tint.into()) }
}

/// A header-filter option with just a value and a title.
fn plain_option(value: &str, title: &str) -> FieldOption {
    FieldOption { value: value.into(), title: title.into(), icon: None, section: None }
}

fn tags(items: &[String]) -> Vec<Tag> {
    items.iter().map(|t| Tag { text: t.clone(), color: None }).collect()
}

/// "5 min ago", "2 d ago"… for a time `secs` in the past.
fn ago(secs: i64) -> String {
    match secs {
        s if s < 60 => "just now".into(),
        s if s < 3600 => format!("{} min ago", s / 60),
        s if s < 86_400 => format!("{} h ago", s / 3600),
        s => format!("{} d ago", s / 86_400),
    }
}

fn fence(text: &str) -> String {
    format!("```\n{}\n```", text.replace("```", "'''"))
}
