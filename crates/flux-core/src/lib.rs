//! Flux core: command registry, history, persistence, navigation and the bridge to the
//! extension runtime. It knows nothing about GPUI: every rule that can be tested without a
//! window (selection, filtering, grid movement, forms, panels, confirmations, management) lives here.

mod aliases;
mod calc;
pub mod clipboard;
mod config;
pub mod custom_commands;
pub mod dates;
mod db;
mod engine;
mod extensions;
mod fallbacks;
mod form;
mod gridnav;
mod launcher_size;
mod logs;
mod manage;
pub mod markdown;
mod navigator;
mod panel;
pub mod perms;
pub mod quicklinks;
mod reset_policy;
mod search;
pub mod shell;
pub mod snippets;
pub mod template;
mod visible;
mod watch;

use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    path::PathBuf,
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use async_channel::Receiver;
pub use config::{Blur, Config, DEFAULT_HOTKEY, FileConfig};
pub use db::Db;
use engine::builtins::*;
pub use engine::model::{CellData, DetailItem, DetailModel, ItemData, Model};
pub use extensions::{ExtError, InstallOutcome, Installed, Manager, PACKAGE_EXTENSION, Packaged, package};
use flux_api::*;
use flux_runtime::{RuntimeConfig, RuntimeHandle};
pub use form::{FormState, is_focusable, validate as validate_field};
pub use gridnav::{GridLayout, GridRow, columns_for};
pub use launcher_size::LauncherSize;
pub use logs::{ExtLogs, LogLine, fmt_ts, log_path, tail_file};
pub use manage::NativeAction;
pub use navigator::{Closed, Entry, Navigator, Outcome, Screen};
pub use panel::{ActionPanelModel, PanelEntry, PanelRow, PanelTarget};
pub use quicklinks::Quicklink;
pub use reset_policy::ResetPolicy;
pub use search::{fuzzy_score, search};
pub use visible::{DisplayRow, VItem, VSection, Visible};

const BUILTIN_RELOAD: &str = "builtin:reload";
const BUILTIN_QUIT: &str = "builtin:quit";
const BUILTIN_EXTENSIONS: &str = "builtin:extensions";
const BUILTIN_SETTINGS: &str = "builtin:settings";
const BUILTIN_CALCULATOR: &str = "builtin:calculator";
const BUILTIN_EMOJIS: &str = "builtin:emojis";
const BUILTIN_SHELL: &str = "builtin:shell";
const BUILTIN_SHELL_EXEC: &str = "builtin:shell-exec";
const BUILTIN_CLIPBOARD: &str = "builtin:clipboard";
const BUILTIN_QUICKLINKS: &str = "builtin:quicklinks";
const BUILTIN_QUICKLINK_CREATE: &str = "builtin:quicklink-create";
const BUILTIN_CUSTOM_COMMANDS: &str = "builtin:custom-commands";
const BUILTIN_CUSTOM_COMMAND_CREATE: &str = "builtin:custom-command-create";
const BUILTIN_SNIPPETS: &str = "builtin:snippets";
const BUILTIN_SNIPPET_CREATE: &str = "builtin:snippet-create";
const SETTING_HISTORY: &str = "usage_history";
const SETTING_SHELL_DETAIL: &str = "shell_history_detail";
const SETTING_CLIPBOARD_DETAIL: &str = "clipboard_history_detail";
const SETTING_CLIPBOARD_LIMIT: &str = "clipboard_history_limit";
const SETTING_LAUNCHER_SIZE: &str = "launcher_size";
const SETTING_RESET_POLICY: &str = "reset_to_root";
const SETTING_ERROR_SOUND: &str = "error_sound";
const SETTING_ROOT_SUBTITLES: &str = "root_subtitles";
/// The order and switches of the fallback commands (see `fallbacks::encode`).
const SETTING_FALLBACKS: &str = "fallbacks";
/// The calculator's result row at the top of the root search.
pub const CALC_RESULT: &str = "calc:result";
/// The root row that runs what is typed as a shell command, offered when its first word is a program in the `PATH`.
pub const SHELL_RUN: &str = "shell:run";
/// Prefix of the command ids of installed applications (`app:firefox.desktop`).
const APP_PREFIX: &str = "app:";
/// The pin scope of the root's Favorites.
const ROOT_FAVORITES: &str = "root";
/// How many of the most used commands head the root list under "Suggestions".
const ROOT_SUGGESTIONS: usize = 3;
/// View ids at or above this belong to screens built by the core itself.
const NATIVE_BASE: u64 = 1 << 48;
const HISTORY_LIMIT: usize = 50;

/// Now, in Unix seconds.
fn now_secs() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// Something the application shell must do, produced by the core.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    /// Hide the launcher window (the process stays alive).
    Hide,
    /// Exit the application.
    Quit,
    /// Open a file or folder with the desktop's default application.
    OpenPath(String),
    /// Open an http(s)/mailto link in the browser.
    OpenUrl(String),
    CopyText(String),
    /// Put the text into the application behind the launcher (copy, then Ctrl+V once the launcher is hidden), or
    /// only copy it when that cannot be done. Comes with [`Effect::Hide`].
    PasteText(String),
    /// Start an installed application, or one of its desktop actions.
    LaunchApp {
        app: Box<AppEntry>,
        action: Option<usize>,
    },
    /// Scan the installed applications again and hand them to [`Core::set_apps`].
    RescanApps,
    /// Run a command from the shell history with the user's shell, detached from the launcher.
    RunShell(String),
    /// Run a saved command detached, its `args` as positional parameters (`$1`…), never pasted into the text.
    RunScript {
        command: String,
        args: Vec<String>,
    },
    /// Read the shell history and hand it to [`Core::set_shell_history`].
    LoadShellHistory,
    /// Run a command with the user's shell, wait for it and hand what it printed to [`Core::set_shell_output`]
    /// for the output screen `view`.
    ExecShell {
        view: u64,
        command: String,
        /// Positional parameters (`$1`…) for a saved command; empty for a typed one.
        args: Vec<String>,
    },
    /// Put a clipboard-history entry that is not plain text (a saved image, a list of files) on the clipboard.
    CopyClip {
        kind: clipboard::ClipKind,
        content: String,
    },
    /// Read the local time zone and hand it to [`Core::set_utc_offset`].
    LoadClipboard,
    /// Delete files the clipboard history no longer needs (saved images).
    DeleteFiles(Vec<String>),
    /// Give the open launcher window this size (width, height) in logical pixels.
    ResizeLauncher(u32, u32),
}

/// What submitting a form built by the core does.
#[derive(Debug, Clone, PartialEq, Eq)]
enum NativeForm {
    ClipboardLimit,
    /// Create a quicklink (`None`) or change that one.
    Quicklink(Option<i64>),
    /// Set the alias of the command with this id.
    Alias(String),
    /// Create a custom command (`None`) or change that one.
    CustomCommand(Option<i64>),
    /// Ask for the arguments of this custom command, then run it.
    CustomArgs(i64),
    /// Create a snippet (`None`) or change the one in that file.
    Snippet(Option<String>),
    /// Ask for the arguments of the snippet in `file`, then paste it (or copy it).
    SnippetArgs {
        file: String,
        paste: bool,
    },
}

/// A destructive action waiting for the user's answer.
#[derive(Debug, Clone, PartialEq)]
pub struct Confirmation {
    pub title: String,
    pub message: Option<String>,
    pub destructive: bool,
    view_id: u64,
    action_id: u64,
    /// A command waiting to run (its manifest asks first); then `view_id` and `action_id` are unused.
    command: Option<String>,
}

pub struct Core {
    db: Arc<Db>,
    runtime: RuntimeHandle,
    extension_commands: Vec<CommandInfo>,
    /// Whether the extensions have announced their commands yet.
    extensions_ready: bool,
    /// A `flux run` that arrived before the extensions did.
    pending_run: Option<(String, Option<String>)>,
    /// Text for the search of the command `flux run --text` started, put in once its first screen arrives.
    pending_query: Option<String>,
    apps: Vec<AppEntry>,
    /// Desktop-file ids the user hid in Settings.
    hidden_apps: HashSet<String>,
    /// The programs in the `PATH`, to tell a typed shell command from a search.
    path_commands: HashSet<String>,
    /// What the user chose for extension commands (`true` = on). Commands not in it follow `disabled_by_default`.
    command_overrides: HashMap<String, bool>,
    /// The open "Commands" screen of an extension: (view id, extension name).
    commands_view: Option<(u64, String)>,
    /// `(expression, result)` when the root search shows a calculation.
    calc_row: Option<(String, String)>,
    /// The calculation being typed, `(expression, result)`. It only reaches the history once it
    /// settles (see [`Core::track_calculation`]), so `10 * 1` on the way to `10 * 10` is never saved.
    calc_pending: Option<(String, String)>,
    /// Whether launches and searches are remembered (and used to rank). Off in Settings.
    history_enabled: bool,
    error_sound: bool,
    /// Whether the root search shows each result's subtitle (app comment, command description, link) as a second line.
    root_subtitles: bool,
    root_results: Vec<CommandInfo>,
    /// With nothing typed, the titled groups `root_results` is split into, in order, with how many items each has.
    root_sections: Vec<(&'static str, usize)>,
    /// How many rows at the end of `root_results` are fallbacks (`Use "…" with…`).
    root_fallbacks: usize,
    nav: Navigator,
    panel: Option<ActionPanelModel>,
    /// Header filter menu: highlighted row (0 = all).
    filter_menu: Option<usize>,
    confirm: Option<Confirmation>,
    error: Option<String>,
    history: Vec<String>,
    history_idx: Option<usize>,
    hidden_since: Option<Instant>,
    reset_after: Duration,
    epoch: u64,
    /// Bumped whenever what is visible may have changed (invalidates the memoised model).
    rev: u64,
    grid_cols: usize,
    memo: RefCell<Option<(u64, usize, Rc<Model>)>>,
    detail_memo: RefCell<Option<(u64, Rc<DetailModel>)>>,
    pending: Vec<Effect>,
    // management
    infos: Vec<ExtensionInfo>,
    logs: Arc<ExtLogs>,
    manager: Option<Manager>,
    data_root: Option<PathBuf>,
    log_dir: Option<PathBuf>,
    /// Where `permissions.toml` lives.
    pub(crate) config_dir: PathBuf,
    native: HashMap<u64, HashMap<u64, NativeAction>>,
    next_native: u64,
    manage_view: Option<u64>,
    /// The open Settings > Applications screen, kept in step with `apps` and `hidden_apps`.
    apps_view: Option<u64>,
    /// The open Settings > Fallback Commands screen.
    fallbacks_view: Option<u64>,
    /// The open Settings screen (its rows show the current values).
    settings_view: Option<u64>,
    /// The open Calculator History screen.
    calc_view: Option<u64>,
    shell_view: Option<u64>,
    shell_history: shell::History,
    /// The Shell History screen is split with the detail of the selected command (remembered between runs).
    shell_detail: bool,
    clip_view: Option<u64>,
    clip_detail: bool,
    /// How many clipboard-history entries are kept.
    clip_limit: usize,
    launcher_size: LauncherSize,
    /// The open native forms and what submitting each one does.
    native_forms: HashMap<u64, NativeForm>,
    quicklinks: Vec<Quicklink>,
    custom_commands: Vec<custom_commands::CustomCommand>,
    /// The open Search Custom Commands screen.
    custom_view: Option<u64>,
    snippets: Vec<snippets::Snippet>,
    /// Snippet files that could not be read, shown in Search Snippets.
    snippet_errors: Vec<String>,
    /// Where the snippet files are (`None` until `start` sets it, or a test does).
    snippets_dir: Option<std::path::PathBuf>,
    /// The open Search Snippets screen.
    snippets_view: Option<u64>,
    /// The aliases given to commands and applications: command id → alias.
    aliases: HashMap<String, String>,
    /// The open Quicklinks screen.
    quicklinks_view: Option<u64>,
    /// Seconds the local time zone is ahead of UTC, for the times of the clipboard history.
    utc_offset: i64,
    /// The open Execute Shell Command screen (the one where the command is typed).
    exec_view: Option<u64>,
    singles: Option<watch::Singles>,
}

impl Core {
    /// Opens the database, starts the Lua runtime and (in `dev`) hot reload.
    pub fn start(config: &Config, secrets: Arc<dyn SecretStore>) -> anyhow::Result<(Core, Receiver<RuntimeEvent>)> {
        let db = Arc::new(Db::open(&config.db_path())?);
        let (tx, rx) = async_channel::unbounded();
        let data_root = config.data_dir.join("extensions");
        let runtime = flux_runtime::spawn(
            RuntimeConfig {
                extension_dirs: config.extension_dirs.clone(),
                installed_dir: Some(config.installed_dir.clone()),
                disabled: db.disabled_extensions(),
                data_dir: data_root.clone(),
                storage: db.clone(),
                secrets,
                app_version: env!("CARGO_PKG_VERSION").into(),
                limits: config.limits,
                restart: config.restart,
                permissions_file: Some(Config::config_dir().join("permissions.toml")),
                host: config.host.clone(),
            },
            tx,
        );
        let singles = config.dev.then(|| watch::spawn(config.extension_dirs.clone(), runtime.clone()));
        let mut core = Core::new(db.clone(), runtime, Duration::from_secs(config.reset_after_secs));
        core.singles = singles;
        core.manager = Some(Manager::new(config.installed_dir.clone(), db));
        core.logs = Arc::new(ExtLogs::with_files(config.log_dir.clone()));
        core.data_root = Some(data_root);
        core.log_dir = Some(config.log_dir.clone());
        core.set_snippets_dir(config.data_dir.join("snippets"));
        Ok((core, rx))
    }

    /// Assembles a core from parts (used by `start` and by tests with a detached runtime).
    pub fn new(db: Arc<Db>, runtime: RuntimeHandle, reset_after: Duration) -> Core {
        let mut core = Core {
            db,
            runtime,
            extension_commands: vec![],
            extensions_ready: false,
            pending_run: None,
            pending_query: None,
            apps: vec![],
            hidden_apps: HashSet::new(),
            path_commands: HashSet::new(),
            command_overrides: HashMap::new(),
            commands_view: None,
            calc_row: None,
            calc_pending: None,
            history_enabled: true,
            error_sound: true,
            root_subtitles: false,
            root_results: vec![],
            root_sections: vec![],
            root_fallbacks: 0,
            nav: Navigator::default(),
            panel: None,
            filter_menu: None,
            confirm: None,
            error: None,
            history: vec![],
            history_idx: None,
            hidden_since: None,
            reset_after,
            epoch: 0,
            rev: 0,
            grid_cols: 5,
            memo: RefCell::new(None),
            detail_memo: RefCell::new(None),
            pending: vec![],
            infos: vec![],
            logs: Arc::new(ExtLogs::in_memory()),
            manager: None,
            data_root: None,
            log_dir: None,
            config_dir: Config::config_dir(),
            native: HashMap::new(),
            next_native: 0,
            manage_view: None,
            apps_view: None,
            fallbacks_view: None,
            settings_view: None,
            calc_view: None,
            shell_view: None,
            shell_history: shell::History::default(),
            shell_detail: false,
            clip_view: None,
            clip_detail: true,
            clip_limit: db::CLIPBOARD_LIMIT,
            launcher_size: LauncherSize::default(),
            native_forms: HashMap::new(),
            quicklinks: vec![],
            custom_commands: vec![],
            custom_view: None,
            snippets: vec![],
            snippet_errors: vec![],
            snippets_dir: None,
            snippets_view: None,
            aliases: HashMap::new(),
            quicklinks_view: None,
            utc_offset: 0,
            exec_view: None,
            singles: None,
        };
        core.hidden_apps = core.db.hidden_apps();
        core.command_overrides = core.db.command_overrides();
        core.quicklinks = core.db.quicklinks();
        core.aliases = core.db.aliases();
        core.custom_commands = core.db.custom_commands();
        core.history_enabled = core.db.setting(SETTING_HISTORY).as_deref() != Some("off");
        core.error_sound = core.db.setting(SETTING_ERROR_SOUND).as_deref() != Some("off");
        core.root_subtitles = core.db.setting(SETTING_ROOT_SUBTITLES).as_deref() == Some("on");
        core.shell_detail = core.db.setting(SETTING_SHELL_DETAIL).as_deref() == Some("on");
        core.clip_detail = core.db.setting(SETTING_CLIPBOARD_DETAIL).as_deref() != Some("off");
        core.clip_limit = core.db.setting(SETTING_CLIPBOARD_LIMIT).and_then(|v| v.parse().ok()).filter(|n| *n > 0).unwrap_or(db::CLIPBOARD_LIMIT);
        if let Some(p) = core.db.setting(SETTING_RESET_POLICY).and_then(|v| ResetPolicy::parse(&v)) {
            core.reset_after = p.after();
        }
        core.launcher_size = core.db.setting(SETTING_LAUNCHER_SIZE).and_then(|v| LauncherSize::parse(&v)).unwrap_or_default();
        core.refresh_root();
        core
    }

    /// The size the launcher window opens with.
    /// Whether a failed edit (e.g. Backspace on a field that cannot delete more) plays the system bell.
    pub fn error_sound(&self) -> bool {
        self.error_sound
    }

    /// Whether the root search shows a second line under each result; the text is searched either way.
    pub fn root_subtitles(&self) -> bool {
        self.root_subtitles
    }

    pub fn launcher_size(&self) -> LauncherSize {
        self.launcher_size
    }

    pub fn logs(&self) -> &Arc<ExtLogs> {
        &self.logs
    }

    pub fn extensions(&self) -> &[ExtensionInfo] {
        &self.infos
    }

    // ------------------------------------------------------------ queries

    fn dirty(&mut self) {
        self.rev += 1;
        *self.memo.borrow_mut() = None;
        *self.detail_memo.borrow_mut() = None;
    }

    fn nav_mut(&mut self) -> &mut Navigator {
        self.dirty();
        &mut self.nav
    }

    /// A handle to the extension runtime (the daemon uses it to answer `flux status`).
    pub fn runtime_handle(&self) -> RuntimeHandle {
        self.runtime.clone()
    }

    pub fn screen(&self) -> &Screen {
        &self.nav.top().screen
    }

    pub fn navigator(&self) -> &Navigator {
        &self.nav
    }

    /// View ids of every screen currently on the stack (UI widgets of closed screens can be dropped).
    pub fn navigator_view_ids(&self) -> Vec<u64> {
        self.nav.view_ids()
    }

    fn top_node(&self) -> Option<&ViewNode> {
        self.nav.top().screen.node()
    }

    /// Changes whenever the screen shown (or its text) was changed by the core, so the UI
    /// knows to reload its text field from [`Core::query`].
    pub fn epoch(&self) -> u64 {
        self.epoch
    }

    pub fn query(&self) -> &str {
        &self.nav.top().query
    }

    pub fn selected(&self) -> usize {
        self.nav.top().selected
    }

    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    pub fn set_error(&mut self, message: String) {
        self.error = Some(message);
    }

    pub fn clear_error(&mut self) {
        self.error = None;
    }

    /// Effects produced outside a call that returns them (native actions run from shortcuts).
    pub fn take_effects(&mut self) -> Vec<Effect> {
        std::mem::take(&mut self.pending)
    }

    fn finish(&mut self, mut effects: Vec<Effect>) -> Vec<Effect> {
        effects.append(&mut self.pending);
        effects
    }

    pub fn placeholder(&self) -> String {
        match self.screen() {
            Screen::View { title, node: ViewNode::List(v), .. } => v.search_bar_placeholder.clone().unwrap_or_else(|| format!("Search {title}…")),
            Screen::View { title, node: ViewNode::Grid(v), .. } => v.search_bar_placeholder.clone().unwrap_or_else(|| format!("Search {title}…")),
            Screen::View { title, node: ViewNode::Input(v), .. } => v.placeholder.clone().unwrap_or_else(|| title.clone()),
            _ => "Search for apps and commands…".into(),
        }
    }

    pub fn is_secure_input(&self) -> bool {
        matches!(self.top_node(), Some(ViewNode::Input(v)) if v.secure)
    }

    /// Whether the search field is part of the current screen (not for detail pages and forms).
    pub fn shows_search_field(&self) -> bool {
        !matches!(self.top_node(), Some(ViewNode::Detail(_) | ViewNode::Form(_)))
    }

    /// The screen shows a thin indeterminate bar (`is_loading`, or a command still starting).
    pub fn is_loading(&self) -> bool {
        match self.screen() {
            Screen::Loading { .. } => true,
            Screen::View { node, .. } => node.is_loading(),
            Screen::Root => false,
        }
    }

    // ------------------------------------------------------- visible items
}

#[cfg(test)]
impl Core {
    pub(crate) fn set_history_enabled_for_test(&mut self, enabled: bool) {
        self.history_enabled = enabled;
    }

    pub(crate) fn push_native_for_test(&mut self, info: &ExtensionInfo) {
        self.push_native(&info.title.clone(), manage::info_detail(info));
    }

    /// (view id, action id) of the native action with this title on the top screen.
    pub(crate) fn native_action_for_test(&self, title: &str) -> Option<(u64, u64)> {
        let ViewNode::Detail(d) = self.top_node()? else { return None };
        let id = d.actions.iter().flat_map(|s| &s.actions).find(|a| a.title == title)?.id;
        Some((self.nav.top().screen.view_id()?, id))
    }

    pub(crate) fn run_native_for_test(&mut self, view_id: u64, action_id: u64) {
        self.run_native(view_id, action_id);
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
impl Core {
    pub(crate) fn calc_history_is_empty(&self) -> bool {
        self.db.calc_history(1).is_empty()
    }
}
