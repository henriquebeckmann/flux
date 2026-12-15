//! Flux core: command registry, history, persistence, navigation and the bridge to the
//! extension runtime. It knows nothing about GPUI: every rule that can be tested without a
//! window (selection, filtering, grid movement, forms, panels, confirmations, management) lives here.

mod calc;
pub mod clipboard;
mod config;
pub mod dates;
mod db;
mod extensions;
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
pub use config::{Config, DEFAULT_HOTKEY, FileConfig};
pub use db::Db;
pub use extensions::{ExtError, InstallOutcome, Installed, Manager, PACKAGE_EXTENSION, Packaged, package};
use flux_api::*;
use flux_runtime::{RuntimeConfig, RuntimeHandle};
pub use form::{FormState, is_focusable, validate as validate_field};
pub use gridnav::{GridLayout, GridRow, columns_for};
pub use launcher_size::LauncherSize;
pub use reset_policy::ResetPolicy;
pub use logs::{ExtLogs, LogLine, fmt_ts, log_path, tail_file};
pub use manage::NativeAction;
pub use navigator::{Closed, Entry, Navigator, Outcome, Screen};
pub use panel::{ActionPanelModel, PanelEntry, PanelRow, PanelTarget};
pub use quicklinks::Quicklink;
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
const SETTING_HISTORY: &str = "usage_history";
const SETTING_SHELL_DETAIL: &str = "shell_history_detail";
const SETTING_CLIPBOARD_DETAIL: &str = "clipboard_history_detail";
const SETTING_CLIPBOARD_LIMIT: &str = "clipboard_history_limit";
const SETTING_LAUNCHER_SIZE: &str = "launcher_size";
const SETTING_RESET_POLICY: &str = "reset_to_root";
const SETTING_ERROR_SOUND: &str = "error_sound";
/// The calculator's result row at the top of the root search.
pub const CALC_RESULT: &str = "calc:result";
/// Prefix of the command ids of installed applications (`app:firefox.desktop`).
const APP_PREFIX: &str = "app:";
/// View ids at or above this belong to screens built by the core itself.
const NATIVE_BASE: u64 = 1 << 48;
const HISTORY_LIMIT: usize = 50;

fn app_command(app: &AppEntry) -> CommandInfo {
    CommandInfo {
        id: format!("{APP_PREFIX}{}", app.id),
        title: app.name.clone(),
        subtitle: Some(app.comment.clone().unwrap_or_else(|| "Application".into())),
        icon: Some(app.icon.clone().unwrap_or_else(|| "app".into())),
        mode: CommandMode::NoView,
        extension: None,
        confirm: None,
        disabled_by_default: false,
    }
}

fn quicklink_command(link: &Quicklink) -> CommandInfo {
    CommandInfo { id: link.command_id(), title: link.name.clone(), subtitle: Some(link.url.clone()), icon: Some("link".into()), mode: CommandMode::NoView, extension: None, confirm: None, disabled_by_default: false }
}

/// A command's icon: an absolute path is an image file, anything else a builtin name or text.
fn command_icon(icon: &str) -> Icon {
    if icon.starts_with('/') {
        let image = Image { source: ImageSource::Path(icon.into()), mask: ImageMask::None, fallback: Some("app".into()) };
        return Icon { kind: IconKind::Image(image), tint: None };
    }
    Icon::from_str(icon)
}

/// The tile colour of a command by what it is for: settings blue, clipboard and emojis green, links orange,
/// secrets purple, power red, shell dark grey. Extension commands are matched by their icon name; anything
/// else keeps the colour the launcher picks from its name.
fn category_tint(id: &str, icon: &str) -> Option<&'static str> {
    Some(match id {
        BUILTIN_SETTINGS | BUILTIN_EXTENSIONS => "blue",
        BUILTIN_CLIPBOARD | BUILTIN_EMOJIS => "green",
        BUILTIN_QUICKLINKS | BUILTIN_QUICKLINK_CREATE | BUILTIN_CALCULATOR => "orange",
        BUILTIN_SHELL | BUILTIN_SHELL_EXEC => manage::SHELL_TILE,
        BUILTIN_RELOAD => "gray",
        BUILTIN_QUIT => "red",
        _ => match icon {
            "key" | "key-round" => "purple",
            "lock" | "circle-power" | "power" | "moon" | "log-out" | "rotate-cw" => "red",
            _ => return None,
        },
    })
}

/// Now, in Unix seconds.
fn now_secs() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

fn builtins() -> Vec<CommandInfo> {
    let mk = |id: &str, title: &str, subtitle: &str, icon: &str| CommandInfo {
        id: id.into(),
        title: title.into(),
        subtitle: Some(subtitle.into()),
        icon: Some(icon.into()),
        mode: CommandMode::NoView,
        extension: None,
        confirm: None,
        disabled_by_default: false,
    };
    let mut ext = mk(BUILTIN_EXTENSIONS, "Manage Extensions", "Enable, disable, reload, inspect and remove extensions", "puzzle");
    ext.mode = CommandMode::View;
    let mut settings = mk(BUILTIN_SETTINGS, "Settings", "Applications and other launcher preferences", "gear");
    settings.mode = CommandMode::View;
    let mut calc = mk(BUILTIN_CALCULATOR, "Calculator History", "Calculations made in the search", "calculator");
    calc.mode = CommandMode::View;
    let mut emojis = mk(BUILTIN_EMOJIS, "Search Emojis", "Browse emojis and copy one", "smile");
    emojis.mode = CommandMode::View;
    let mut shell = mk(BUILTIN_SHELL, "Search Shell History", "Find a command you ran and run or copy it", "square-terminal");
    shell.mode = CommandMode::View;
    let mut shell_exec = mk(BUILTIN_SHELL_EXEC, "Execute Shell Command", "Run a command and see its output", "terminal");
    shell_exec.mode = CommandMode::View;
    let mut clipboard = mk(BUILTIN_CLIPBOARD, "Clipboard History", "Find something you copied and copy it again", "clipboard-list");
    clipboard.mode = CommandMode::View;
    let mut quicklinks = mk(BUILTIN_QUICKLINKS, "Search Quicklinks", "Find, edit and delete your saved links", "link");
    quicklinks.mode = CommandMode::View;
    let mut quicklink_create = mk(BUILTIN_QUICKLINK_CREATE, "Create Quicklink", "Save a link and open it from the launcher by name or keyword", "bookmark-plus");
    quicklink_create.mode = CommandMode::View;
    vec![
        ext,
        settings,
        calc,
        clipboard,
        quicklinks,
        quicklink_create,
        emojis,
        shell,
        shell_exec,
        mk(BUILTIN_RELOAD, "Reload Extensions", "Reloads the Lua extensions", "refresh"),
        mk(BUILTIN_QUIT, "Quit Flux", "Closes the launcher", "circle-x"),
    ]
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
    /// Start an installed application, or one of its desktop actions.
    LaunchApp { app: Box<AppEntry>, action: Option<usize> },
    /// Scan the installed applications again and hand them to [`Core::set_apps`].
    RescanApps,
    /// Run a command from the shell history with the user's shell, detached from the launcher.
    RunShell(String),
    /// Read the shell history and hand it to [`Core::set_shell_history`].
    LoadShellHistory,
    /// Run a command with the user's shell, wait for it and hand what it printed to [`Core::set_shell_output`]
    /// for the output screen `view`.
    ExecShell { view: u64, command: String },
    /// Put a clipboard-history entry that is not plain text (a saved image, a list of files) on the clipboard.
    CopyClip { kind: clipboard::ClipKind, content: String },
    /// Read the local time zone and hand it to [`Core::set_utc_offset`].
    LoadClipboard,
    /// Delete files the clipboard history no longer needs (saved images).
    DeleteFiles(Vec<String>),
    /// Give the open launcher window this size (width, height) in logical pixels.
    ResizeLauncher(u32, u32),
}

/// What submitting a form built by the core does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NativeForm {
    ClipboardLimit,
    /// Create a quicklink (`None`) or change that one.
    Quicklink(Option<i64>),
}

/// One visible list item, ready to draw.
#[derive(Debug, Clone, PartialEq)]
pub struct ItemData {
    pub key: String,
    pub title: String,
    pub subtitle: Option<String>,
    pub icon: Option<Icon>,
    pub accessories: Vec<Accessory>,
    /// Drawn as the calculator's expression → result card instead of a row (title = result, subtitle = expression).
    pub card: bool,
}

/// One visible grid cell, ready to draw.
#[derive(Debug, Clone, PartialEq)]
pub struct CellData {
    pub key: String,
    pub content: GridContent,
    pub title: Option<String>,
    pub subtitle: Option<String>,
}

/// What is shown for the current screen and search: the visible items and the display rows.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Model {
    pub vis: Visible,
    pub rows: Vec<DisplayRow>,
    pub layout: Option<GridLayout>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum DetailItem {
    Markdown(Vec<markdown::Block>),
    ProgressBar { value: Option<f32>, label: Option<String> },
    Loading { label: Option<String> },
    Image(Image),
    Swatch { color: String, label: Option<String> },
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct DetailModel {
    pub items: Vec<DetailItem>,
    pub metadata: Vec<MetaItem>,
}

/// The blocks of a detail screen or of a list item's detail, ready to draw (markdown parsed).
fn detail_items(blocks: &[DetailBlock]) -> Vec<DetailItem> {
    blocks
        .iter()
        .map(|b| match b {
            DetailBlock::Markdown(s) => DetailItem::Markdown(markdown::parse(s)),
            DetailBlock::ProgressBar { value, label } => DetailItem::ProgressBar { value: *value, label: label.clone() },
            DetailBlock::LoadingIndicator { label } => DetailItem::Loading { label: label.clone() },
            DetailBlock::Image(image) => DetailItem::Image(image.clone()),
            DetailBlock::Swatch { color, label } => DetailItem::Swatch { color: color.clone(), label: label.clone() },
        })
        .collect()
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
    pending_run: Option<String>,
    apps: Vec<AppEntry>,
    /// Desktop-file ids the user hid in Settings.
    hidden_apps: HashSet<String>,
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
    root_results: Vec<CommandInfo>,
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
            apps: vec![],
            hidden_apps: HashSet::new(),
            command_overrides: HashMap::new(),
            commands_view: None,
            calc_row: None,
            calc_pending: None,
            history_enabled: true,
            error_sound: true,
            root_results: vec![],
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
            quicklinks_view: None,
            utc_offset: 0,
            exec_view: None,
            singles: None,
        };
        core.hidden_apps = core.db.hidden_apps();
        core.command_overrides = core.db.command_overrides();
        core.quicklinks = core.db.quicklinks();
        core.history_enabled = core.db.setting(SETTING_HISTORY).as_deref() != Some("off");
        core.error_sound = core.db.setting(SETTING_ERROR_SOUND).as_deref() != Some("off");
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

    pub fn commands(&self) -> Vec<CommandInfo> {
        let mut all: Vec<CommandInfo> = self.extension_commands.iter().filter(|c| manage::command_enabled(c, &self.command_overrides)).cloned().collect();
        all.extend(self.apps.iter().filter(|a| !self.hidden_apps.contains(&a.id)).map(app_command));
        all.extend(self.quicklinks.iter().map(quicklink_command));
        all.extend(builtins());
        all
    }

    /// Replaces the list of installed applications shown in the root search.
    pub fn set_apps(&mut self, apps: Vec<AppEntry>) {
        self.apps = apps;
        self.refresh_applications();
        self.refresh_root();
    }

    /// Ranked commands for an arbitrary query (frecency applied).
    pub fn search(&self, query: &str) -> Vec<CommandInfo> {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
        let history = if self.history_enabled { self.db.history() } else { vec![] };
        let ids: Vec<String> = self.quicklinks.iter().map(Quicklink::command_id).collect();
        let aliases: HashMap<&str, &str> = self.quicklinks.iter().zip(&ids).filter(|(l, _)| !l.keyword.is_empty()).map(|(l, id)| (id.as_str(), l.keyword.as_str())).collect();
        search::search(&self.commands(), query, &history, &aliases, now)
    }

    fn app(&self, command_id: &str) -> Option<&AppEntry> {
        let id = command_id.strip_prefix(APP_PREFIX)?;
        self.apps.iter().find(|a| a.id == id)
    }

    fn dirty(&mut self) {
        self.rev += 1;
        *self.memo.borrow_mut() = None;
        *self.detail_memo.borrow_mut() = None;
    }

    fn nav_mut(&mut self) -> &mut Navigator {
        self.dirty();
        &mut self.nav
    }

    fn refresh_root(&mut self) {
        let q = if self.nav.is_root() { self.nav.top().query.clone() } else { String::new() };
        self.root_results = self.search(&q);
        let typed = q.trim();
        let mut at_top = None;
        if let Some((link, rest)) = quicklinks::split_query(&q, &self.quicklinks).filter(|(l, rest)| l.takes_query() && !rest.is_empty()) {
            // "gh rust": the keyword plus what goes into the link's {query}
            let ctx = quicklinks::Context { query: rest, ..Default::default() };
            let id = link.command_id();
            self.root_results.retain(|c| c.id != id);
            self.root_results.insert(0, CommandInfo { title: format!("{}: {rest}", link.name), subtitle: Some(quicklinks::expand(&link.url, &ctx)), ..quicklink_command(link) });
            at_top = Some(link.id);
        }
        if !typed.is_empty() {
            // Search quicklinks are offered for anything typed, after the matches
            for link in self.quicklinks.iter().filter(|l| l.kind == quicklinks::Kind::Search && Some(l.id) != at_top) {
                let ctx = quicklinks::Context { query: typed, ..Default::default() };
                let id = link.command_id();
                self.root_results.retain(|c| c.id != id);
                self.root_results.push(CommandInfo {
                    title: format!("Search {} for \"{typed}\"", link.name),
                    subtitle: Some(quicklinks::expand(&link.url, &ctx)),
                    icon: Some("search".into()),
                    ..quicklink_command(link)
                });
            }
        }
        self.calc_row = calc::evaluate_for_display(&q).map(|result| (q.trim().to_string(), result));
        if let Some((expr, result)) = &self.calc_row {
            let row = CommandInfo {
                id: CALC_RESULT.into(),
                title: result.clone(),
                subtitle: Some(expr.clone()),
                icon: Some("calculator".into()),
                mode: CommandMode::NoView,
                extension: None,
                confirm: None,
                disabled_by_default: false,
            };
            self.root_results.insert(0, row);
        }
        self.dirty();
        self.resync_selection();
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
        effects.extend(self.pending.drain(..));
        effects
    }

    pub fn placeholder(&self) -> String {
        match self.screen() {
            Screen::View { title, node: ViewNode::List(v), .. } => v.search_bar_placeholder.clone().unwrap_or_else(|| format!("Search {title}…")),
            Screen::View { title, node: ViewNode::Grid(v), .. } => v.search_bar_placeholder.clone().unwrap_or_else(|| format!("Search {title}…")),
            Screen::View { title, node: ViewNode::Input(v), .. } => v.placeholder.clone().unwrap_or_else(|| title.clone()),
            _ => "Search commands…".into(),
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

    fn build_model(&self) -> Model {
        let q = self.query();
        match self.screen() {
            Screen::Root => {
                let n = self.root_results.len();
                let vis = Visible {
                    items: (0..n).map(|i| VItem { section: 0, item: i }).collect(),
                    sections: if n > 0 { vec![VSection { section: 0, pinned: false, start: 0, len: n }] } else { vec![] },
                };
                let mut rows: Vec<DisplayRow> = (0..n).map(DisplayRow::Item).collect();
                // the calculator card is item 0; "Results" heads the commands found, only while searching (never a count)
                let cards = usize::from(self.calc_row.is_some());
                if !q.trim().is_empty() && n > cards {
                    rows.insert(cards, DisplayRow::Header { title: Some("Results".into()), subtitle: None });
                }
                if self.calc_row.is_some() {
                    rows.insert(0, DisplayRow::Header { title: Some("Calculator".into()), subtitle: None });
                }
                Model { rows, vis, layout: None }
            }
            Screen::View { node: ViewNode::List(v), .. } => {
                let pins = self.pins_of(v.pin_scope.as_deref());
                let vis = visible::visible_list(v, q, self.core_filter(v.events.filter_change), &pins);
                Model { rows: visible::display_list(v, &vis, q), vis, layout: None }
            }
            Screen::View { node: ViewNode::Grid(v), .. } => {
                let pins = self.pins_of(v.pin_scope.as_deref());
                let vis = visible::visible_grid(v, q, self.core_filter(v.events.filter_change), &pins);
                let (layout, rows) = visible::display_grid(v, &vis, self.grid_columns(v), q);
                Model { rows, vis, layout: Some(layout) }
            }
            _ => Model::default(),
        }
    }

    /// Pinned keys of a view's scope, in pinning order (empty when the view is not pinnable).
    fn pins_of(&self, scope: Option<&str>) -> Vec<String> {
        scope.map(|s| self.db.pins(s)).unwrap_or_default()
    }

    /// The pin scope of the current view, if its items can be pinned.
    fn pin_scope(&self) -> Option<&str> {
        match self.screen().node()? {
            ViewNode::List(v) => v.pin_scope.as_deref(),
            ViewNode::Grid(v) => v.pin_scope.as_deref(),
            _ => None,
        }
    }

    /// `Some(pinned)` for the selected item of a pinnable view; `None` when nothing can be pinned here.
    pub fn selected_pinned(&self) -> Option<bool> {
        let key = self.selected_key()?;
        Some(self.db.pins(self.pin_scope()?).contains(&key))
    }

    /// Pins the selected item (or unpins it when it is pinned). Pinned items move to the "Pinned" section; the
    /// selection follows the item. Returns whether anything changed.
    pub fn toggle_pin(&mut self) -> bool {
        let (Some(scope), Some(key), Some(pinned)) = (self.pin_scope().map(String::from), self.selected_key(), self.selected_pinned()) else { return false };
        self.db.set_pinned(&scope, &key, !pinned);
        self.nav_mut().top_mut().selected_key = Some(key);
        self.resync_selection();
        self.bump();
        true
    }

    /// The filter the core applies itself (views without `on_filter_change`).
    fn core_filter(&self, handled_by_extension: bool) -> Option<&str> {
        if handled_by_extension { None } else { self.nav.top().filter.as_deref() }
    }

    fn grid_columns(&self, v: &GridView) -> usize {
        v.columns.map(|c| c as usize).unwrap_or(self.grid_cols).max(1)
    }

    /// Visible items and display rows (memoised until something changes).
    pub fn model(&self) -> Rc<Model> {
        if let Some((rev, cols, m)) = &*self.memo.borrow() {
            if *rev == self.rev && *cols == self.grid_cols {
                return m.clone();
            }
        }
        let m = Rc::new(self.build_model());
        *self.memo.borrow_mut() = Some((self.rev, self.grid_cols, m.clone()));
        m
    }

    pub fn item_count(&self) -> usize {
        self.model().vis.len()
    }

    /// `(expression, result)` of the selected entry while the Calculator History is on screen:
    /// the UI shows it in the card above the list.
    pub fn calc_preview(&self) -> Option<(String, String)> {
        let Screen::View { view_id, .. } = self.screen() else { return None };
        if self.calc_view != Some(*view_id) {
            return None;
        }
        let item = self.item(self.selected())?;
        Some((item.subtitle?, item.title))
    }

    /// The i-th visible item of the root, a list or (as text) anything else listable.
    pub fn item(&self, index: usize) -> Option<ItemData> {
        let model = self.model();
        let vi = *model.vis.items.get(index)?;
        match self.screen() {
            Screen::Root => self.root_results.get(vi.item).map(|c| {
                let quicklink = quicklinks::id_of(&c.id).and_then(|id| self.quicklinks.iter().find(|l| l.id == id));
                // what a row is, as a plain word; applications and the calculator need none
                let kind = match quicklink {
                    Some(l) if l.kind == quicklinks::Kind::Search => Some("Search"),
                    Some(_) => Some("Quicklink"),
                    None if c.id == CALC_RESULT || c.id.starts_with(APP_PREFIX) => None,
                    None => Some("Command"),
                };
                let accessories = kind.map(|text| vec![Accessory { text: Some(text.into()), ..Default::default() }]).unwrap_or_default();
                ItemData {
                    key: c.id.clone(),
                    title: c.title.clone(),
                    subtitle: c.subtitle.clone(),
                    icon: match quicklink {
                        Some(l) => Some(quicklinks::icon(l)),
                        None => c.icon.as_deref().map(command_icon).map(|i| match category_tint(&c.id, c.icon.as_deref().unwrap_or("")) {
                            Some(tint) if !matches!(i.kind, IconKind::Image(_)) => Icon { tint: Some(tint.into()), ..i },
                            _ => i,
                        }),
                    },
                    accessories,
                    card: c.id == CALC_RESULT,
                }
            }),
            Screen::View { node: ViewNode::List(v), .. } => {
                let it = v.sections.get(vi.section)?.items.get(vi.item)?;
                Some(ItemData { key: it.key.clone(), title: it.title.clone(), subtitle: it.subtitle.clone(), icon: it.icon.clone(), accessories: it.accessories.clone(), card: false })
            }
            _ => None,
        }
    }

    pub fn cell(&self, index: usize) -> Option<CellData> {
        let model = self.model();
        let vi = *model.vis.items.get(index)?;
        let Screen::View { node: ViewNode::Grid(v), .. } = self.screen() else { return None };
        let it = v.sections.get(vi.section)?.items.get(vi.item)?;
        Some(CellData { key: it.key.clone(), content: it.content.clone(), title: it.title.clone(), subtitle: it.subtitle.clone() })
    }

    fn key_at(&self, index: usize) -> Option<String> {
        let model = self.model();
        let vi = *model.vis.items.get(index)?;
        match self.screen() {
            Screen::Root => self.root_results.get(vi.item).map(|c| c.id.clone()),
            Screen::View { node: ViewNode::List(v), .. } => Some(v.sections.get(vi.section)?.items.get(vi.item)?.key.clone()),
            Screen::View { node: ViewNode::Grid(v), .. } => Some(v.sections.get(vi.section)?.items.get(vi.item)?.key.clone()),
            _ => None,
        }
    }

    fn index_of_key(&self, key: &str) -> Option<usize> {
        (0..self.item_count()).find(|i| self.key_at(*i).as_deref() == Some(key))
    }

    /// Key of the selected item.
    pub fn selected_key(&self) -> Option<String> {
        self.key_at(self.selected())
    }

    pub fn empty_view(&self) -> (String, Option<String>, Option<Icon>) {
        let from = |e: &EmptyView| (e.title.clone().unwrap_or_else(|| "No results".into()), e.description.clone(), e.icon.clone());
        match self.screen() {
            Screen::Loading { .. } => ("Loading…".into(), None, None),
            Screen::View { node: ViewNode::List(v), .. } => from(&v.empty),
            Screen::View { node: ViewNode::Grid(v), .. } => from(&v.empty),
            _ => ("No commands found".into(), None, None),
        }
    }

    /// Cell box (w, h) for the current grid, and its forced column count.
    pub fn grid_geometry(&self) -> Option<(f32, f32, Option<u32>, GridFit)> {
        match self.top_node() {
            Some(ViewNode::Grid(v)) => {
                let (w, h) = v.size.cell();
                Some((w, h, v.columns, v.fit))
            }
            _ => None,
        }
    }

    /// For grids that ask for it, the title of the selected cell (shown in the footer, not under the cells).
    pub fn footer_title(&self) -> Option<String> {
        match self.top_node() {
            Some(ViewNode::Grid(v)) if v.title_in_footer => self.cell(self.selected()).and_then(|c| c.title),
            _ => None,
        }
    }

    pub fn grid_titles_in_footer(&self) -> bool {
        matches!(self.top_node(), Some(ViewNode::Grid(v)) if v.title_in_footer)
    }

    /// The UI reports how many columns fit; the model re-lays out when it changes.
    pub fn set_grid_columns(&mut self, cols: usize) {
        let cols = cols.max(1);
        if cols != self.grid_cols {
            self.grid_cols = cols;
            self.dirty();
            self.resync_selection();
        }
    }

    pub fn detail(&self) -> Option<Rc<DetailModel>> {
        let Some(ViewNode::Detail(d)) = self.top_node() else { return None };
        if let Some((rev, m)) = &*self.detail_memo.borrow() {
            if *rev == self.rev {
                return Some(m.clone());
            }
        }
        let m = Rc::new(DetailModel { items: detail_items(&d.blocks), metadata: d.metadata.clone() });
        *self.detail_memo.borrow_mut() = Some((self.rev, m.clone()));
        Some(m)
    }

    /// Whether the list on screen is split with a detail panel (`is_showing_detail`).
    pub fn shows_item_detail(&self) -> bool {
        matches!(self.top_node(), Some(ViewNode::List(l)) if l.is_showing_detail)
    }

    /// The detail of the selected list item, to draw in the panel on the right while the list shows details.
    pub fn item_detail(&self) -> Option<DetailModel> {
        let Some(ViewNode::List(l)) = self.top_node() else { return None };
        if !l.is_showing_detail {
            return None;
        }
        let model = self.model();
        let vi = model.vis.items.get(self.selected())?;
        let d = l.sections.get(vi.section)?.items.get(vi.item)?.detail.as_ref()?;
        Some(DetailModel { items: detail_items(&d.blocks), metadata: d.metadata.clone() })
    }

    /// Title and shortcut of the primary action of the selected item (for the footer).
    pub fn primary_action_title(&self) -> Option<String> {
        match self.screen() {
            Screen::Root => self.root_results.get(self.selected()).map(|c| if c.id.starts_with(APP_PREFIX) { "Open" } else if c.id == CALC_RESULT { "Copy" } else { "Run" }.to_string()),
            Screen::View { node: ViewNode::Input(_), .. } => Some("Save".into()),
            Screen::View { node: ViewNode::Form(_), .. } => Some("Submit".into()),
            Screen::View { .. } => {
                let (_, sections) = self.selected_sections()?;
                resolve_actions(&sections).first().map(|r| r.spec.title.clone())
            }
            Screen::Loading { .. } => None,
        }
    }

    /// Actions available for what is selected: the item's own, then the view's global ones.
    fn selected_sections(&self) -> Option<(u64, Vec<ActionSection>)> {
        let Screen::View { view_id, node, .. } = self.screen() else { return None };
        let model = self.model();
        let vi = model.vis.items.get(self.selected());
        let mut out = match (node, vi) {
            (ViewNode::List(v), Some(vi)) => v.sections.get(vi.section)?.items.get(vi.item)?.actions.clone(),
            (ViewNode::Grid(v), Some(vi)) => v.sections.get(vi.section)?.items.get(vi.item)?.actions.clone(),
            _ => vec![],
        };
        out.extend(node.global_actions().iter().cloned());
        Some((*view_id, out))
    }

    // ------------------------------------------------------------- input

    fn bump(&mut self) {
        self.epoch += 1;
    }

    /// The user typed: update the search text of the current screen.
    pub fn set_query(&mut self, query: &str) {
        self.error = None;
        self.history_idx = None;
        let top = self.nav_mut().top_mut();
        top.query = query.to_string();
        top.selected = 0;
        top.selected_key = None;
        if self.nav.is_root() {
            self.refresh_root();
            self.track_calculation();
        }
        self.refresh_shell_view();
        self.refresh_clip_view();
        self.refresh_exec_view();
        self.resync_selection();
        if let Screen::View { view_id, node, .. } = self.screen() {
            if node.events().is_some_and(|e| e.search_change) {
                let (view_id, text) = (*view_id, self.query().to_string());
                self.runtime.send(RuntimeRequest::SearchChanged { view_id, text });
            }
        }
    }

    pub fn set_selected(&mut self, index: usize) {
        let n = self.item_count();
        let key = if n == 0 { None } else { self.key_at(index.min(n - 1)) };
        let top = self.nav_mut().top_mut();
        top.selected = if n == 0 { 0 } else { index.min(n - 1) };
        top.selected_key = key;
        self.report_selection();
    }

    /// After the visible set changed (typing, patch, relayout): keep the *same item* selected by
    /// key when it is still there, otherwise stay near the old position.
    fn resync_selection(&mut self) {
        self.drop_stale_filter();
        let n = self.item_count();
        let key = self.nav.top().selected_key.clone();
        let (selected, new_key) = match key.as_deref().and_then(|k| self.index_of_key(k)) {
            Some(i) => (i, key),
            None => {
                let i = if n == 0 { 0 } else { self.nav.top().selected.min(n - 1) };
                (i, if n == 0 { None } else { self.key_at(i) })
            }
        };
        let top = self.nav.top_mut();
        top.selected = selected;
        top.selected_key = new_key;
        self.report_selection();
    }

    /// Tells the extension when the selected item changed (only if it listens).
    fn report_selection(&mut self) {
        let Screen::View { view_id, node, .. } = self.screen() else { return };
        if !node.events().is_some_and(|e| e.selection_change) {
            return;
        }
        let (view_id, key) = (*view_id, self.nav.top().selected_key.clone());
        if self.nav.top().reported_key.as_ref() == Some(&key) {
            return;
        }
        self.nav.top_mut().reported_key = Some(key.clone());
        self.runtime.send(RuntimeRequest::SelectionChanged { view_id, key });
    }

    pub fn select_next(&mut self) {
        self.step(1);
    }

    pub fn select_prev(&mut self) {
        self.step(-1);
    }

    fn step(&mut self, delta: isize) {
        let len = self.item_count();
        if len > 0 {
            self.set_selected((self.selected() as isize + delta).rem_euclid(len as isize) as usize);
        }
    }

    pub fn select_first(&mut self) {
        self.set_selected(0);
    }

    pub fn select_last(&mut self) {
        let n = self.item_count();
        self.set_selected(n.saturating_sub(1));
    }

    /// Grid arrows (also used by lists: up/down = prev/next, left/right ignored).
    pub fn select_left(&mut self) {
        self.grid_move(|l, i| l.left(i));
    }

    pub fn select_right(&mut self) {
        self.grid_move(|l, i| l.right(i));
    }

    pub fn select_up(&mut self) {
        match self.model().layout.is_some() {
            true => self.grid_move(|l, i| l.up(i)),
            false => self.select_prev(),
        }
    }

    pub fn select_down(&mut self) {
        match self.model().layout.is_some() {
            true => self.grid_move(|l, i| l.down(i)),
            false => self.select_next(),
        }
    }

    fn grid_move(&mut self, f: impl Fn(&GridLayout, usize) -> usize) {
        let model = self.model();
        if let Some(layout) = &model.layout {
            let to = f(layout, self.selected());
            self.set_selected(to);
        }
    }

    /// Ctrl+Up: previous (older) search; the text must be reloaded from [`Core::query`].
    pub fn history_prev(&mut self) -> bool {
        if !self.nav.is_root() {
            return false;
        }
        if self.history_idx.is_none() {
            self.history = if self.history_enabled { self.db.recent_searches(HISTORY_LIMIT) } else { vec![] };
        }
        if self.history.is_empty() {
            return false;
        }
        let idx = self.history_idx.map(|i| (i + 1).min(self.history.len() - 1)).unwrap_or(0);
        self.apply_history(Some(idx));
        true
    }

    /// Ctrl+Down: newer search, ending at an empty box.
    pub fn history_next(&mut self) -> bool {
        let Some(i) = self.history_idx else { return false };
        self.apply_history(i.checked_sub(1));
        true
    }

    fn apply_history(&mut self, idx: Option<usize>) {
        let text = idx.map(|i| self.history[i].clone()).unwrap_or_default();
        let top = self.nav_mut().top_mut();
        top.query = text;
        top.selected = 0;
        top.selected_key = None;
        self.history_idx = idx;
        self.refresh_root();
        self.bump();
    }

    // ----------------------------------------------------------- running

    fn notify_closed(&mut self, closed: Closed) {
        match closed {
            Closed::View(view_id) => {
                self.native.remove(&view_id);
                if self.manage_view == Some(view_id) {
                    self.manage_view = None;
                }
                if self.apps_view == Some(view_id) {
                    self.apps_view = None;
                }
                if self.settings_view == Some(view_id) {
                    self.settings_view = None;
                }
                if self.calc_view == Some(view_id) {
                    self.calc_view = None;
                }
                if self.shell_view == Some(view_id) {
                    self.shell_view = None;
                }
                if self.exec_view == Some(view_id) {
                    self.exec_view = None;
                }
                if self.clip_view == Some(view_id) {
                    self.clip_view = None;
                }
                if self.quicklinks_view == Some(view_id) {
                    self.quicklinks_view = None;
                }
                self.native_forms.remove(&view_id);
                self.runtime.send(RuntimeRequest::ViewClosed { view_id });
            }
            Closed::Command(command_id) => self.runtime.send(RuntimeRequest::CancelCommand { command_id }),
        }
    }

    /// `flux run <id>`: back to a blank root, then the command as if Enter was pressed on it. A command of an
    /// extension that is not loaded yet waits for the extensions instead of failing.
    pub fn open_command(&mut self, id: &str) -> Vec<Effect> {
        if !self.extensions_ready && !self.commands().iter().any(|c| c.id == id) {
            self.pending_run = Some(id.to_string());
            return vec![];
        }
        for closed in self.nav_mut().reset() {
            self.notify_closed(closed);
        }
        self.history_idx = None;
        self.panel = None;
        self.filter_menu = None;
        self.confirm = None;
        self.set_query("");
        self.run_command(id)
    }

    pub fn run_command(&mut self, id: &str) -> Vec<Effect> {
        self.start_command(id, true)
    }

    /// Runs a command; `ask` lets its manifest's `confirm` stop it first (the popup runs it again with `ask` off).
    fn start_command(&mut self, id: &str, ask: bool) -> Vec<Effect> {
        if id == CALC_RESULT {
            let Some((_, result)) = self.calc_row.clone() else { return vec![] };
            self.panel = None;
            self.filter_menu = None;
            return self.finish(vec![Effect::CopyText(result), Effect::Hide]);
        }
        let Some(cmd) = self.commands().into_iter().find(|c| c.id == id) else {
            self.error = Some(format!("unknown command: {id}"));
            return vec![];
        };
        if let Some(c) = cmd.confirm.as_ref().filter(|_| ask) {
            self.panel = None;
            self.filter_menu = None;
            self.confirm = Some(Confirmation { title: c.title.clone(), message: c.message.clone(), destructive: true, view_id: 0, action_id: 0, command: Some(id.to_string()) });
            return vec![];
        }
        self.record_use(id);
        self.panel = None;
        self.filter_menu = None;
        if let Some(link) = quicklinks::id_of(id).and_then(|i| self.quicklinks.iter().find(|l| l.id == i)).cloned() {
            let typed = if self.nav.is_root() {
                let query = self.query();
                let after_keyword = quicklinks::split_query(query, &self.quicklinks).filter(|(l, _)| l.id == link.id).map(|(_, rest)| rest.to_string());
                // a Search quicklink takes the whole search when it was not addressed by name or keyword
                after_keyword.or_else(|| (link.kind == quicklinks::Kind::Search).then(|| query.trim().to_string()))
            } else {
                None
            };
            let effects = self.open_quicklink(&link, &typed.unwrap_or_default());
            return self.finish(effects);
        }
        if let Some(app) = self.app(id).cloned() {
            return self.finish(vec![Effect::LaunchApp { app: Box::new(app), action: None }, Effect::Hide]);
        }
        let effects = match id {
            BUILTIN_QUIT => vec![Effect::Quit],
            BUILTIN_RELOAD => {
                self.runtime.send(RuntimeRequest::Reload);
                vec![Effect::RescanApps, Effect::Hide]
            }
            BUILTIN_EXTENSIONS => {
                self.open_manage_extensions();
                vec![]
            }
            BUILTIN_CALCULATOR => {
                self.open_calc_history();
                vec![]
            }
            BUILTIN_SHELL => {
                let id = self.push_native("Shell History", manage::shell_screen(&self.shell_history, "", now_secs(), self.shell_detail));
                self.shell_view = Some(id);
                vec![Effect::LoadShellHistory]
            }
            BUILTIN_CLIPBOARD => {
                let n = self.clipboard_screen("");
                let id = self.push_native("Clipboard History", n);
                self.clip_view = Some(id);
                vec![Effect::LoadClipboard]
            }
            BUILTIN_QUICKLINKS => {
                self.open_quicklinks();
                vec![]
            }
            BUILTIN_QUICKLINK_CREATE => {
                self.open_quicklink_form(None);
                vec![]
            }
            BUILTIN_SHELL_EXEC => {
                let id = self.push_native("Execute Shell Command", manage::shell_exec_screen(""));
                self.exec_view = Some(id);
                vec![]
            }
            BUILTIN_EMOJIS => {
                self.push_native("Emojis", manage::emoji_grid());
                vec![]
            }
            BUILTIN_SETTINGS => {
                let id = self.push_native("Settings", manage::settings_list(self.history_enabled, self.error_sound, self.clip_limit, self.launcher_size, self.reset_after));
                self.settings_view = Some(id);
                vec![]
            }
            _ => {
                self.runtime.send(RuntimeRequest::RunCommand { command_id: id.into() });
                self.nav_mut().push_loading(id, &cmd.title);
                self.bump();
                vec![]
            }
        };
        if !self.nav.is_root() && self.nav.top().icon.is_none() {
            let icon = cmd.icon.as_deref().map(command_icon);
            self.nav_mut().top_mut().icon = icon;
        }
        self.finish(effects)
    }

    /// Enter: run the selected command, trigger the primary action, or submit the input.
    pub fn activate(&mut self) -> Vec<Effect> {
        self.error = None;
        if self.confirm.is_some() {
            return self.confirm_accept();
        }
        match self.screen().clone() {
            Screen::Root => {
                let Some(cmd) = self.root_results.get(self.selected()).cloned() else { return vec![] };
                let query = self.query().to_string();
                if cmd.id != CALC_RESULT {
                    self.record_search(&query);
                }
                self.run_command(&cmd.id)
            }
            Screen::View { node: ViewNode::Input(_), view_id, .. } => {
                let text = self.query().to_string();
                self.runtime.send(RuntimeRequest::SubmitInput { view_id, text });
                vec![]
            }
            Screen::View { node: ViewNode::Form(_), .. } => self.form_submit(),
            Screen::View { .. } => {
                self.trigger_shortcut(&KeyInput { key: "enter".into(), ..Default::default() });
                self.finish(vec![])
            }
            Screen::Loading { .. } => vec![],
        }
    }

    /// Runs the action bound to `input`: view key bindings first, then the selected item's actions
    /// (enter, ctrl+enter, custom shortcuts). Effects of native actions are in [`Core::take_effects`].
    pub fn trigger_shortcut(&mut self, input: &KeyInput) -> bool {
        let Screen::View { view_id, node, .. } = self.screen() else { return false };
        let view_id = *view_id;
        if let Some(kb) = node.events().and_then(|e| e.key_bindings.iter().find(|k| k.shortcut.matches(input))) {
            let action = kb.action;
            self.runtime.send(RuntimeRequest::InvokeAction { view_id, action_id: action });
            return true;
        }
        if matches!(node, ViewNode::Form(_)) && input.ctrl && input.key == "enter" {
            let effects = self.form_submit();
            self.pending.extend(effects);
            return true;
        }
        let is_form = matches!(node, ViewNode::Form(_));
        let Some((view_id, sections)) = self.selected_sections() else { return false };
        let hit = resolve_actions(&sections)
            .into_iter()
            .find(|r| {
                let sc = if is_form { r.spec.shortcut.as_ref() } else { r.shortcut.as_ref() };
                sc.is_some_and(|s: &Shortcut| s.matches(input))
            })
            .map(|r| r.spec.clone());
        match hit {
            Some(spec) => {
                let effects = self.invoke_spec(view_id, &spec);
                self.pending.extend(effects);
                true
            }
            None => false,
        }
    }

    fn invoke_spec(&mut self, view_id: u64, spec: &ActionSpec) -> Vec<Effect> {
        if let Some(c) = &spec.confirm {
            self.confirm = Some(Confirmation {
                title: c.title.clone(),
                message: c.message.clone(),
                destructive: spec.style == ActionStyle::Destructive,
                view_id,
                action_id: spec.id,
                command: None,
            });
            return vec![];
        }
        self.invoke(view_id, spec.id)
    }

    fn invoke(&mut self, view_id: u64, action_id: u64) -> Vec<Effect> {
        if view_id >= NATIVE_BASE {
            return self.run_native(view_id, action_id);
        }
        self.runtime.send(RuntimeRequest::InvokeAction { view_id, action_id });
        vec![]
    }

    // -------------------------------------------------------- confirmation

    pub fn confirmation(&self) -> Option<&Confirmation> {
        self.confirm.as_ref()
    }

    pub fn confirm_accept(&mut self) -> Vec<Effect> {
        let Some(c) = self.confirm.take() else { return vec![] };
        if let Some(command) = c.command {
            return self.start_command(&command, false);
        }
        let e = self.invoke(c.view_id, c.action_id);
        self.finish(e)
    }

    pub fn confirm_cancel(&mut self) {
        self.confirm = None;
    }

    // ------------------------------------------------------- action panel

    pub fn panel(&self) -> Option<&ActionPanelModel> {
        self.panel.as_ref()
    }

    pub fn panel_mut(&mut self) -> Option<&mut ActionPanelModel> {
        self.panel.as_mut()
    }

    // ------------------------------------------------------- header filter

    /// The header filter of the current view, if it declares one.
    pub fn view_filter(&self) -> Option<&flux_api::ViewFilter> {
        self.screen().node().and_then(|n| n.filter())
    }

    /// A view update can remove the chosen option (or the whole filter): go back to "all" instead of
    /// keeping a hidden choice that still narrows the list.
    fn drop_stale_filter(&mut self) {
        let Some(cur) = self.nav.top().filter.as_deref() else { return };
        if self.view_filter().is_some_and(|f| f.options.iter().any(|o| o.value == cur)) {
            return;
        }
        self.nav_mut().top_mut().filter = None;
    }

    /// Label of the chosen option (the "all" label when nothing is chosen).
    pub fn filter_label(&self) -> Option<String> {
        let f = self.view_filter()?;
        let cur = self.nav.top().filter.as_deref();
        Some(cur.and_then(|c| f.options.iter().find(|o| o.value == c)).map_or_else(|| f.all_label.clone(), |o| o.title.clone()))
    }

    /// Rows of the filter menu: `(label, chosen)`, "all" first.
    pub fn filter_rows(&self) -> Vec<(String, bool)> {
        let Some(f) = self.view_filter() else { return vec![] };
        let cur = self.nav.top().filter.as_deref();
        std::iter::once((f.all_label.clone(), cur.is_none()))
            .chain(f.options.iter().map(|o| (o.title.clone(), cur == Some(o.value.as_str()))))
            .collect()
    }

    /// Highlighted row of the open filter menu.
    pub fn filter_menu(&self) -> Option<usize> {
        self.filter_menu
    }

    /// Opens (or closes) the filter menu. Returns whether it is open.
    pub fn toggle_filter_menu(&mut self) -> bool {
        if self.filter_menu.take().is_some() {
            return false;
        }
        if self.view_filter().is_none() || self.confirm.is_some() {
            return false;
        }
        self.panel = None;
        let at = self.filter_rows().iter().position(|(_, on)| *on).unwrap_or(0);
        self.filter_menu = Some(at);
        true
    }

    pub fn close_filter_menu(&mut self) {
        self.filter_menu = None;
    }

    pub fn filter_menu_move(&mut self, delta: isize) {
        let n = self.filter_rows().len() as isize;
        if let (Some(at), true) = (self.filter_menu.as_mut(), n > 0) {
            *at = (*at as isize + delta).rem_euclid(n) as usize;
        }
    }

    /// Highlights a row (mouse).
    pub fn filter_menu_set(&mut self, row: usize) {
        if let Some(at) = self.filter_menu.as_mut() {
            *at = row;
        }
    }

    /// Chooses the highlighted row and closes the menu.
    pub fn filter_menu_select(&mut self) {
        let Some(at) = self.filter_menu.take() else { return };
        let value = match (at, self.view_filter()) {
            (0, _) | (_, None) => None,
            (i, Some(f)) => f.options.get(i - 1).map(|o| o.value.clone()),
        };
        self.set_filter(value);
    }

    /// Picks an option of the header filter (`None` = all). The query is kept; the selection restarts.
    pub fn set_filter(&mut self, value: Option<String>) {
        if self.view_filter().is_none() || self.nav.top().filter == value {
            return;
        }
        let top = self.nav_mut().top_mut();
        top.filter = value.clone();
        top.selected = 0;
        top.selected_key = None;
        self.resync_selection();
        if let Screen::View { view_id, node, .. } = self.screen() {
            if node.events().is_some_and(|e| e.filter_change) {
                let view_id = *view_id;
                self.runtime.send(RuntimeRequest::FilterChanged { view_id, value });
            }
        }
    }

    /// Ctrl+K. Returns whether a panel is now open.
    pub fn toggle_panel(&mut self) -> bool {
        self.filter_menu = None;
        if self.panel.take().is_some() {
            return false;
        }
        if self.confirm.is_some() {
            return false;
        }
        let model = match self.screen() {
            Screen::Root => self.root_results.get(self.selected()).map(|cmd| {
                let entry = |section: Option<&str>, title: &str, d: Option<&str>, sc: Option<Shortcut>, target| PanelEntry {
                    section: section.map(String::from),
                    title: title.into(),
                    description: d.map(String::from),
                    shortcut: sc,
                    style: ActionStyle::Default,
                    confirm: None,
                    target,
                };
                if let (CALC_RESULT, Some((expr, result))) = (cmd.id.as_str(), &self.calc_row) {
                    return ActionPanelModel::new(vec![
                        entry(None, "Copy Result", None, Some(Shortcut::new("enter")), PanelTarget::CopyAndClose(result.clone())),
                        entry(None, "Copy Expression", None, None, PanelTarget::CopyAndClose(expr.clone())),
                        entry(None, "Copy Expression and Result", None, None, PanelTarget::CopyAndClose(format!("{expr} = {result}"))),
                    ]);
                }
                let app = self.app(&cmd.id);
                let mut entries = vec![match app {
                    Some(a) => entry(None, "Open", Some(&cmd.title), Some(Shortcut::new("enter")), PanelTarget::LaunchApp { app_id: a.id.clone(), action: None }),
                    None => entry(None, "Run", Some(&cmd.title), Some(Shortcut::new("enter")), PanelTarget::RunCommand(cmd.id.clone())),
                }];
                if let Some(a) = app {
                    for (i, act) in a.actions.iter().enumerate() {
                        entries.push(entry(None, &act.name, None, None, PanelTarget::LaunchApp { app_id: a.id.clone(), action: Some(i) }));
                    }
                }
                // Applications and the Settings / Calculator History screens only list their own actions.
                if app.is_none() && cmd.id != BUILTIN_SETTINGS && cmd.id != BUILTIN_CALCULATOR && cmd.id != BUILTIN_EMOJIS && cmd.id != BUILTIN_SHELL && cmd.id != BUILTIN_SHELL_EXEC && cmd.id != BUILTIN_CLIPBOARD {
                    if let Some(ext) = &cmd.extension {
                        let prefs = format!("{ext}:__preferences");
                        if cmd.id != prefs && self.extension_commands.iter().any(|c| c.id == prefs) {
                            entries.push(entry(None, "Configure Extension", Some(ext), None, PanelTarget::RunCommand(prefs)));
                        }
                    }
                    entries.push(entry(Some("Launcher"), "Manage Extensions", None, None, PanelTarget::ManageExtensions));
                    entries.push(entry(Some("Launcher"), "Reload Extensions", None, None, PanelTarget::Reload));
                    entries.push(entry(Some("Launcher"), "Quit Flux", None, None, PanelTarget::Quit));
                }
                ActionPanelModel::new(entries)
            }),
            Screen::View { node: ViewNode::Input(_), .. } => None,
            Screen::View { node: ViewNode::Form(_), .. } => {
                let sections = self.selected_sections();
                let mut m = match &sections {
                    Some((id, s)) => ActionPanelModel::from_sections_with(*id, s, false),
                    None => ActionPanelModel::new(vec![]),
                };
                m.prepend(PanelEntry {
                    section: None,
                    title: "Submit Form".into(),
                    description: None,
                    shortcut: Some(Shortcut::new("enter").ctrl()),
                    style: ActionStyle::Default,
                    confirm: None,
                    target: PanelTarget::SubmitForm,
                });
                Some(m)
            }
            Screen::View { .. } => {
                let pinned = self.selected_pinned();
                self.selected_sections().map(|(view_id, s)| ActionPanelModel::from_sections(view_id, &s)).map(|mut m| {
                    if let Some(pinned) = pinned {
                        m.push(PanelEntry {
                            section: None,
                            title: if pinned { "Unpin" } else { "Pin" }.into(),
                            description: None,
                            shortcut: Shortcut::parse("ctrl+shift+p").ok(),
                            style: ActionStyle::Default,
                            confirm: None,
                            target: PanelTarget::TogglePin,
                        });
                    }
                    m
                }).filter(|m| !m.is_empty())
            }
            Screen::Loading { .. } => None,
        };
        self.panel = model;
        self.panel.is_some()
    }

    pub fn close_panel(&mut self) {
        self.panel = None;
        self.filter_menu = None;
    }

    /// Executes the panel's selected entry and closes the panel.
    pub fn run_panel_selected(&mut self) -> Vec<Effect> {
        let Some(entry) = self.panel.as_ref().and_then(|p| p.current()).cloned() else { return vec![] };
        self.panel = None;
        self.filter_menu = None;
        let effects = match entry.target {
            PanelTarget::Runtime { view_id, action_id } => match entry.confirm {
                Some(c) => {
                    self.confirm = Some(Confirmation { title: c.title, message: c.message, destructive: entry.style == ActionStyle::Destructive, view_id, action_id, command: None });
                    vec![]
                }
                None => self.invoke(view_id, action_id),
            },
            PanelTarget::RunCommand(id) => self.run_command(&id),
            PanelTarget::Reload => self.run_command(BUILTIN_RELOAD),
            PanelTarget::ManageExtensions => self.run_command(BUILTIN_EXTENSIONS),
            PanelTarget::Quit => vec![Effect::Quit],
            PanelTarget::SubmitForm => self.form_submit(),
            PanelTarget::CopyAndClose(text) => vec![Effect::CopyText(text), Effect::Hide],
            PanelTarget::TogglePin => {
                self.toggle_pin();
                vec![]
            }
            PanelTarget::LaunchApp { app_id, action } => match self.apps.iter().find(|a| a.id == app_id).cloned() {
                Some(app) => {
                    self.record_use(&format!("{APP_PREFIX}{app_id}"));
                    vec![Effect::LaunchApp { app: Box::new(app), action }, Effect::Hide]
                }
                None => vec![],
            },
        };
        self.finish(effects)
    }

    // --------------------------------------------------------------- forms

    pub fn form(&self) -> Option<(&FormView, &FormState)> {
        let e = self.nav.top();
        match (e.screen.node(), e.form.as_ref()) {
            (Some(ViewNode::Form(v)), Some(s)) => Some((v, s)),
            _ => None,
        }
    }

    /// The user edited a field.
    pub fn form_set(&mut self, id: &str, value: FieldValue) {
        let (view_id, notify) = {
            let entry = self.nav.top_mut();
            let (Screen::View { view_id, node: ViewNode::Form(v), .. }, Some(st)) = (&entry.screen, entry.form.as_mut()) else { return };
            st.set(v, id, value.clone());
            (*view_id, v.fields.iter().any(|f| f.id == id && f.change_events))
        };
        if notify {
            self.runtime.send(RuntimeRequest::FormChanged { view_id, field: id.into(), value });
        }
        self.dirty();
    }

    pub fn form_focus_next(&mut self) {
        let entry = self.nav.top_mut();
        if let (Some(ViewNode::Form(v)), Some(st)) = (entry.screen.node(), entry.form.as_mut()) {
            st.focus_next(v);
        }
    }

    pub fn form_focus_prev(&mut self) {
        let entry = self.nav.top_mut();
        if let (Some(ViewNode::Form(v)), Some(st)) = (entry.screen.node(), entry.form.as_mut()) {
            st.focus_prev(v);
        }
    }

    pub fn form_focus(&mut self, id: &str) {
        let entry = self.nav.top_mut();
        if let (Some(ViewNode::Form(v)), Some(st)) = (entry.screen.node(), entry.form.as_mut()) {
            st.set_focus(v, id);
        }
    }

    /// Validates declaratively; only a valid form reaches the extension's `on_submit`.
    pub fn form_submit(&mut self) -> Vec<Effect> {
        let entry = self.nav.top_mut();
        let (Screen::View { view_id, node: ViewNode::Form(v), .. }, Some(st)) = (&entry.screen, entry.form.as_mut()) else { return vec![] };
        let view_id = *view_id;
        if st.validate_all(v).is_empty() {
            let values = st.submit_values(v);
            match self.native_forms.get(&view_id).copied() {
                Some(NativeForm::ClipboardLimit) => {
                    self.submit_clipboard_limit(&values);
                    self.dirty();
                    return vec![];
                }
                Some(NativeForm::Quicklink(id)) => {
                    self.submit_quicklink(id, &values);
                    self.dirty();
                    return vec![];
                }
                None => {}
            }
            self.runtime.send(RuntimeRequest::FormSubmit { view_id, values });
        } else {
            self.error = Some("Fix the highlighted fields to submit".into());
        }
        self.dirty();
        vec![]
    }

    // --------------------------------------------------------- navigation

    /// Escape: close the confirmation, then the panel, then go back one screen, else clear the
    /// search, else hide.
    pub fn back(&mut self) -> Vec<Effect> {
        if self.confirm.take().is_some() {
            return vec![];
        }
        if self.filter_menu.take().is_some() {
            return vec![];
        }
        if self.panel.take().is_some() {
            return vec![];
        }
        if let Some(closed) = self.nav_mut().back() {
            self.notify_closed(closed);
            self.error = None;
            if self.navigator().is_root() {
                // the search only got us into the command; submenus keep theirs
                self.set_query("");
            }
            self.refresh_root();
            self.bump();
            return vec![];
        }
        if !self.query().is_empty() {
            self.set_query("");
            self.bump();
            return vec![];
        }
        vec![Effect::Hide]
    }

    /// Opens a link from a detail page. Only web and mail links leave the launcher.
    pub fn open_url(&mut self, url: &str) -> Vec<Effect> {
        if url.starts_with("http://") || url.starts_with("https://") || url.starts_with("mailto:") {
            vec![Effect::OpenUrl(url.to_string())]
        } else {
            self.error = Some(format!("refusing to open '{url}' (only http, https and mailto links)"));
            vec![]
        }
    }

    /// Applies a runtime event to the state. Effects are for the application shell.
    pub fn on_event(&mut self, event: RuntimeEvent) -> Vec<Effect> {
        match event {
            RuntimeEvent::CommandsRegistered(cmds) => {
                self.extension_commands = cmds;
                self.extensions_ready = true;
                self.refresh_root();
                if let Some(id) = self.pending_run.take() {
                    return self.open_command(&id);
                }
            }
            RuntimeEvent::Nav(nav) => {
                // Live refreshes (a process list updating every 2 s) must not close what the user
                // is doing: only real navigation dismisses the panel and confirmations.
                let live = matches!(&nav, NavEvent::Update { .. } | NavEvent::FormErrors { .. } | NavEvent::SetSearch { .. });
                if !live {
                    self.panel = None;
                    self.filter_menu = None;
                    self.confirm = None;
                    self.error = None;
                }
                let was_input = matches!(self.top_node(), Some(ViewNode::Input(_)));
                let changed_stack = !matches!(&nav, NavEvent::Replace { .. } | NavEvent::Update { .. } | NavEvent::FormErrors { .. } | NavEvent::SetSearch { .. });
                let silent = matches!(&nav, NavEvent::Update { .. } | NavEvent::FormErrors { .. } | NavEvent::SetSearch { .. });
                let top_before = self.nav.top().screen.view_id();
                let out = self.nav_mut().apply(nav);
                if let Some(e) = out.error {
                    self.error = Some(e);
                }
                for c in out.closed {
                    self.notify_closed(c);
                }
                if out.search_changed.is_some() && out.search_changed == top_before {
                    self.bump(); // the UI reloads its text field
                }
                if silent && out.patched != top_before {
                    // a covered screen was patched: nothing visible changed
                } else {
                    self.resync_selection();
                }
                if !silent && (changed_stack || was_input || matches!(self.top_node(), Some(ViewNode::Input(_)))) {
                    self.bump();
                }
            }
            RuntimeEvent::ExtensionError { extension, message } => {
                let name = extension.split(':').next().unwrap_or(&extension).to_string();
                self.logs.push(&name, LogLevel::Error, &message);
                self.error = Some(format!("{extension}: {message}"));
                self.nav_mut().fail_loading();
                self.refresh_root();
                self.bump();
            }
            RuntimeEvent::Log { extension, level, message } => self.logs.push(&extension, level, &message),
            RuntimeEvent::ExtensionsChanged(infos) => {
                self.infos = infos;
                self.refresh_manage_extensions();
            }
            RuntimeEvent::ExtensionLoaded { .. } | RuntimeEvent::CommandStarted { .. } => {}
            RuntimeEvent::ExtensionUnloaded { extension, views, .. } => self.extension_gone(&extension, &views, "was disabled"),
            RuntimeEvent::ExtensionReloaded { extension, views, .. } => self.extension_gone(&extension, &views, "was reloaded"),
            RuntimeEvent::ExtensionCrashed { extension, views, reason, .. } => {
                self.logs.push(&extension, LogLevel::Error, &reason);
                self.extension_gone(&extension, &views, &format!("crashed ({reason})"));
            }
            RuntimeEvent::CommandCancelled { command_id } => {
                if self.nav_mut().finish_loading(&command_id) {
                    self.refresh_root();
                    self.bump();
                }
            }
            RuntimeEvent::CommandFinished { command_id } => {
                if self.nav_mut().finish_loading(&command_id) {
                    self.refresh_root();
                    self.bump();
                    return vec![Effect::Hide];
                }
            }
            RuntimeEvent::CloseLauncher => return vec![Effect::Hide],
        }
        vec![]
    }

    /// The extension's worker is gone: the screens it owned can no longer react, so they are
    /// closed (the runtime has already dropped them) instead of lingering until the user presses Esc.
    fn extension_gone(&mut self, extension: &str, views: &[u64], what: &str) {
        if self.nav_mut().close_extension(views, extension) {
            self.panel = None;
            self.filter_menu = None;
            self.confirm = None;
            self.error = Some(format!("{extension} {what}; its screen was closed"));
            self.resync_selection();
            self.bump();
        }
        self.refresh_root();
    }

    // ------------------------------------------------------- visibility

    pub fn on_hide(&mut self, now: Instant) {
        self.hidden_since = Some(now);
        self.flush_calc();
        self.panel = None;
        self.filter_menu = None;
        self.confirm = None;
        self.error = None;
    }

    /// Called when the launcher is shown again. Returns true if the state was reset to a
    /// clean root because it had been hidden for at least `reset_after`.
    pub fn on_show(&mut self, now: Instant) -> bool {
        self.flush_calc();
        let reset = self.hidden_since.take().is_some_and(|t| now.duration_since(t) >= self.reset_after);
        if reset {
            let closed = self.nav_mut().reset();
            for c in closed {
                self.notify_closed(c);
            }
            self.history_idx = None;
        }
        if self.nav.is_root() {
            // The root always opens blank, on the first result; frecency may have changed too.
            if self.query().is_empty() {
                self.refresh_root();
            } else {
                self.set_query("");
            }
            self.set_selected(0);
        } else {
            self.refresh_root();
        }
        self.bump();
        reset
    }

    /// Loads the extension in `path` as well (`flux dev`) and watches it for changes.
    pub fn attach_dir(&mut self, path: PathBuf) {
        if let Some(s) = &self.singles {
            if let Ok(mut v) = s.lock() {
                if !v.contains(&path) {
                    v.push(path.clone());
                }
            }
        }
        self.runtime.send(RuntimeRequest::AddExtensionDir { path });
    }

    pub fn detach_dir(&mut self, path: PathBuf) {
        if let Some(s) = &self.singles {
            if let Ok(mut v) = s.lock() {
                v.retain(|p| p != &path);
            }
        }
        self.runtime.send(RuntimeRequest::RemoveExtensionDir { path });
    }

    /// Enables or disables an extension and remembers the choice.
    pub fn set_extension_enabled(&mut self, name: &str, enabled: bool) {
        self.db.set_extension_enabled(name, enabled);
        self.runtime.send(RuntimeRequest::SetEnabled { name: name.into(), enabled });
    }

    pub fn reload_extension(&self, name: &str) {
        self.runtime.send(RuntimeRequest::ReloadExtension { name: name.into() });
    }

    pub fn shutdown(&self) {
        self.runtime.send(RuntimeRequest::Shutdown);
    }

    pub fn reload(&self) {
        self.runtime.send(RuntimeRequest::Reload);
    }

    // ------------------------------------------------ built-in screens

    fn push_native(&mut self, title: &str, native: manage::Native) -> u64 {
        self.next_native += 1;
        let id = NATIVE_BASE + self.next_native;
        self.native.insert(id, native.actions);
        self.nav_mut().push_view(id, title, native.node);
        self.panel = None;
        self.filter_menu = None;
        self.resync_selection();
        self.bump();
        id
    }

    fn can_remove(&self, i: &ExtensionInfo) -> bool {
        self.manager.is_some() && i.source == ExtensionSource::Installed
    }

    fn open_manage_extensions(&mut self) {
        let n = manage::extensions_list(&self.infos, |i| self.can_remove(i));
        let id = self.push_native("Manage Extensions", n);
        self.manage_view = Some(id);
    }

    /// The list of extensions changed while "Manage Extensions" is open: patch it in place.
    fn refresh_manage_extensions(&mut self) {
        let Some(id) = self.manage_view else { return };
        let fresh = manage::extensions_list(&self.infos, |i| self.can_remove(i));
        self.replace_native(id, fresh);
    }

    /// Follows the calculation being typed without saving it yet: the history only gets the
    /// *final* one. While the search stays the same calculation (growing, shrinking, or briefly
    /// incomplete such as `10 * 10 +`) the pending one is just replaced; once the search is about
    /// something else (another calculation, other text, or empty) the pending one is saved.
    fn track_calculation(&mut self) {
        let q = self.query().trim().to_string();
        let related = |pending: &str| !q.is_empty() && (q.starts_with(pending) || pending.starts_with(&q));
        if self.calc_pending.as_ref().is_some_and(|(p, _)| !related(p)) {
            self.flush_calc();
        }
        if let Some(row) = self.calc_row.clone() {
            if self.history_enabled {
                self.calc_pending = Some(row);
            }
        }
    }

    /// Saves the pending calculation (when the history is on) and forgets it.
    fn flush_calc(&mut self) {
        let Some((expr, result)) = self.calc_pending.take() else { return };
        if self.history_enabled {
            self.db.record_calc(&expr, &result);
            self.refresh_calc_history();
        }
    }

    fn open_calc_history(&mut self) {
        self.flush_calc();
        let n = self.calc_history_screen();
        let id = self.push_native("Calculator History", n);
        self.calc_view = Some(id);
    }

    fn calc_history_screen(&self) -> manage::Native {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_micros() as i64).unwrap_or(0);
        manage::calculator_history(&self.db.calc_history(db::CALC_HISTORY_LIMIT), now)
    }

    fn refresh_calc_history(&mut self) {
        let Some(id) = self.calc_view else { return };
        let fresh = self.calc_history_screen();
        self.replace_native(id, fresh);
    }

    /// Swaps the content of the open native screen `id` for `fresh`, patching the view in place.
    fn replace_native(&mut self, id: u64, fresh: manage::Native) {
        let old = self.nav.entry_for_view(id).and_then(|e| e.screen.node().cloned());
        let Some(old) = old else { return };
        if let Some(patch) = diff_views(&old, &fresh.node) {
            self.nav_mut().apply(NavEvent::Update { view_id: id, patch });
        }
        self.native.insert(id, fresh.actions);
        if self.nav.top().screen.view_id() == Some(id) {
            self.resync_selection();
        }
        self.dirty();
    }

    fn record_use(&self, id: &str) {
        if self.history_enabled {
            self.db.record_use(id);
        }
    }

    fn record_search(&self, query: &str) {
        if self.history_enabled {
            self.db.record_search(query);
        }
    }

    fn refresh_settings(&mut self) {
        let Some(id) = self.settings_view else { return };
        let fresh = manage::settings_list(self.history_enabled, self.error_sound, self.clip_limit, self.launcher_size, self.reset_after);
        self.replace_native(id, fresh);
    }

    fn open_commands(&mut self, ext: &str) {
        let n = self.commands_screen(ext);
        let id = self.push_native("Commands", n);
        self.commands_view = Some((id, ext.to_string()));
    }

    fn commands_screen(&self, ext: &str) -> manage::Native {
        let cmds: Vec<CommandInfo> = self.extension_commands.iter().filter(|c| c.extension.as_deref() == Some(ext)).cloned().collect();
        let title = self.infos.iter().find(|i| i.name == ext).map(|i| i.title.clone()).unwrap_or_else(|| ext.to_string());
        manage::commands_list(&title, ext, &cmds, &self.command_overrides)
    }

    fn open_applications(&mut self) {
        let n = manage::applications_list(&self.apps, &self.hidden_apps);
        let id = self.push_native("Applications", n);
        self.apps_view = Some(id);
    }

    /// The applications or the hidden set changed while Settings > Applications is open: patch it in place.
    fn refresh_applications(&mut self) {
        let Some(id) = self.apps_view else { return };
        let fresh = manage::applications_list(&self.apps, &self.hidden_apps);
        self.replace_native(id, fresh);
    }

    /// The shell history was (re)read: show it in the Shell screen if it is open.
    pub fn set_shell_history(&mut self, history: shell::History) {
        self.shell_history = history;
        self.refresh_shell_view();
    }

    /// Rebuild the Shell screen for the current search (it filters the history itself) and patch it in place.
    fn refresh_shell_view(&mut self) {
        let Some(id) = self.shell_view else { return };
        let Some(query) = self.nav.entry_for_view(id).map(|e| e.query.clone()) else { return };
        let fresh = manage::shell_screen(&self.shell_history, &query, now_secs(), self.shell_detail);
        self.replace_native(id, fresh);
    }

    fn clipboard_screen(&self, query: &str) -> manage::Native {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_micros() as i64).unwrap_or(0);
        manage::clipboard_screen(&self.db.clip_history(self.clip_limit), query, now, self.utc_offset, self.clip_detail)
    }

    /// Rebuild the Clipboard History screen for the current search and patch it in place.
    fn refresh_clip_view(&mut self) {
        let Some(id) = self.clip_view else { return };
        let Some(query) = self.nav.entry_for_view(id).map(|e| e.query.clone()) else { return };
        let fresh = self.clipboard_screen(&query);
        self.replace_native(id, fresh);
    }

    /// Keep `n` clipboard entries from now on: remembered, and the oldest past it go at once.
    fn apply_clip_limit(&mut self, n: usize) {
        self.clip_limit = n;
        self.db.set_setting(SETTING_CLIPBOARD_LIMIT, &n.to_string());
        let gone = self.db.trim_clips(n);
        if !gone.is_empty() {
            self.pending.push(Effect::DeleteFiles(gone));
        }
        self.refresh_settings();
        self.refresh_clip_view();
    }

    /// The Clipboard History Limit form was submitted: the number of the dropdown, or the custom one.
    fn submit_clipboard_limit(&mut self, values: &[(String, FieldValue)]) {
        let text = |id: &str| values.iter().find(|(k, _)| k == id).and_then(|(_, v)| v.as_text()).unwrap_or("").trim().to_string();
        let choice = text("limit");
        let n = if choice == manage::LIMIT_CUSTOM { text("custom").parse::<usize>().ok() } else { choice.parse().ok() };
        match n.filter(|n| db::CLIPBOARD_LIMIT_RANGE.contains(n)) {
            Some(n) => {
                self.apply_clip_limit(n);
                self.back();
            }
            None => {
                let r = &db::CLIPBOARD_LIMIT_RANGE;
                self.error = Some(format!("Custom amount must be a whole number between {} and {}", r.start(), r.end()));
            }
        }
    }

    /// The local time zone was read: the times of the clipboard history are shown in it.
    pub fn set_utc_offset(&mut self, secs: i64) {
        self.utc_offset = secs;
        self.refresh_clip_view();
    }

    /// The watcher saw something copied. Remembered unless the usage history is off (a saved image is then
    /// dropped). Returns what the shell must do: delete files that are no longer needed.
    pub fn record_clipboard(&mut self, capture: ClipCapture) -> Vec<Effect> {
        let mut gone = vec![];
        if self.history_enabled {
            let kind = clipboard::classify(&capture.kind, &capture.content);
            gone = self.db.record_clip(kind, &capture.content, &capture.hash, &capture.info, &capture.app, self.clip_limit);
            self.refresh_clip_view();
        } else if capture.kind == "image" {
            gone.push(capture.content);
        }
        if gone.is_empty() { vec![] } else { vec![Effect::DeleteFiles(gone)] }
    }

    fn open_quicklinks(&mut self) {
        let id = self.push_native("Quicklinks", manage::quicklinks_screen(&self.quicklinks));
        self.quicklinks_view = Some(id);
    }

    fn open_quicklink_form(&mut self, link: Option<&Quicklink>) {
        let title = if link.is_some() { "Edit Quicklink" } else { "Create Quicklink" };
        let id = self.push_native(title, manage::quicklink_form(link));
        self.native_forms.insert(id, NativeForm::Quicklink(link.map(|l| l.id)));
    }

    /// The quicklinks changed: read them again and patch the open screen and the root search.
    fn reload_quicklinks(&mut self) {
        self.quicklinks = self.db.quicklinks();
        if let Some(id) = self.quicklinks_view {
            self.replace_native(id, manage::quicklinks_screen(&self.quicklinks));
        }
        self.refresh_root();
    }

    /// The Create/Edit Quicklink form was submitted: save it and go back, or say what is wrong.
    fn submit_quicklink(&mut self, id: Option<i64>, values: &[(String, FieldValue)]) {
        let text = |key: &str| values.iter().find(|(k, _)| k == key).and_then(|(_, v)| v.as_text()).unwrap_or("").to_string();
        let kind = quicklinks::Kind::parse(&text("kind"));
        match quicklinks::validate(&text("name"), &text("url"), &text("keyword"), kind, id, &self.quicklinks) {
            Ok(link) => {
                self.db.save_quicklink(id, &link);
                self.reload_quicklinks();
                self.back();
            }
            Err(message) => self.error = Some(message),
        }
    }

    /// Opens a quicklink in the browser with `typed` (what followed its keyword) in its `{query}`.
    fn open_quicklink(&mut self, link: &Quicklink, typed: &str) -> Vec<Effect> {
        self.panel = None;
        self.filter_menu = None;
        let clipboard = if link.needs_clipboard() && self.history_enabled {
            self.db.clip_history(20).into_iter().find(|e| e.kind.is_text()).map(|e| e.content).unwrap_or_default()
        } else {
            String::new()
        };
        let date = shell::local_time(now_secs(), self.utc_offset);
        let url = quicklinks::expand(&link.url, &quicklinks::Context { query: typed, clipboard: &clipboard, date: &date[..10.min(date.len())] });
        let mut effects = self.open_url(&url);
        if !effects.is_empty() {
            effects.push(Effect::Hide);
        }
        effects
    }

    /// Rebuild the Execute Shell Command screen for what is typed so far.
    fn refresh_exec_view(&mut self) {
        let Some(id) = self.exec_view else { return };
        let Some(query) = self.nav.entry_for_view(id).map(|e| e.query.clone()) else { return };
        self.replace_native(id, manage::shell_exec_screen(&query));
    }

    /// A command started by [`Effect::ExecShell`] finished: show its output, if that screen is still open.
    pub fn set_shell_output(&mut self, view: u64, command: &str, output: ShellOutput) {
        self.replace_native(view, manage::shell_output(command, Some(&output)));
    }

    fn info_of(&self, name: &str) -> Option<ExtensionInfo> {
        self.infos.iter().find(|i| i.name == name).cloned()
    }

    fn run_native(&mut self, view_id: u64, action_id: u64) -> Vec<Effect> {
        let Some(action) = self.native.get(&view_id).and_then(|m| m.get(&action_id)).cloned() else { return vec![] };
        match action {
            NativeAction::ShowInfo(name) => {
                if let Some(i) = self.info_of(&name) {
                    self.push_native(&i.title.clone(), manage::info_detail(&i));
                }
            }
            NativeAction::OpenApplications => self.open_applications(),
            NativeAction::OpenResetPolicy => {
                self.push_native("Reset to Root", manage::reset_policy_list(self.reset_after));
            }
            NativeAction::SetResetPolicy(policy) => {
                self.reset_after = policy.after();
                self.db.set_setting(SETTING_RESET_POLICY, policy.as_str());
                self.replace_native(view_id, manage::reset_policy_list(self.reset_after));
                self.refresh_settings();
            }
            NativeAction::OpenLauncherSize => {
                self.push_native("Launcher Size", manage::launcher_size_list(self.launcher_size));
            }
            NativeAction::SetLauncherSize(size) => {
                self.launcher_size = size;
                self.db.set_setting(SETTING_LAUNCHER_SIZE, size.as_str());
                let (w, h) = size.dimensions();
                self.pending.push(Effect::ResizeLauncher(w, h));
                self.replace_native(view_id, manage::launcher_size_list(size));
                self.refresh_settings();
            }
            NativeAction::OpenClipboardLimit => {
                let form = manage::clipboard_limit_form(&db::CLIPBOARD_LIMITS, db::CLIPBOARD_LIMIT, &db::CLIPBOARD_LIMIT_RANGE, self.clip_limit);
                let id = self.push_native("Clipboard History Limit", form);
                self.native_forms.insert(id, NativeForm::ClipboardLimit);
            }
            NativeAction::SetClipboardLimit(n) => {
                self.apply_clip_limit(n);
                self.replace_native(view_id, manage::clipboard_limit_list(&db::CLIPBOARD_LIMITS, n));
            }
            NativeAction::CopyAndClose(text) => {
                self.pending.push(Effect::CopyText(text));
                self.pending.push(Effect::Hide);
            }
            NativeAction::RunShell(command) => {
                self.pending.push(Effect::RunShell(command));
                self.pending.push(Effect::Hide);
            }
            NativeAction::ToggleShellDetail => {
                self.shell_detail = !self.shell_detail;
                self.db.set_setting(SETTING_SHELL_DETAIL, if self.shell_detail { "on" } else { "off" });
                self.refresh_shell_view();
            }
            NativeAction::CopyClip { kind, content } => {
                match kind {
                    clipboard::ClipKind::Image | clipboard::ClipKind::Files => self.pending.push(Effect::CopyClip { kind, content }),
                    _ => self.pending.push(Effect::CopyText(content)),
                }
                self.pending.push(Effect::Hide);
            }
            NativeAction::OpenLink(url) => {
                let effects = self.open_url(&url);
                if !effects.is_empty() {
                    self.pending.extend(effects);
                    self.pending.push(Effect::Hide);
                }
            }
            NativeAction::DeleteClip(id) => {
                let gone = self.db.delete_clip(id);
                if !gone.is_empty() {
                    self.pending.push(Effect::DeleteFiles(gone));
                }
                self.refresh_clip_view();
            }
            NativeAction::ClearClipboard => {
                let gone = self.db.clear_clips();
                if !gone.is_empty() {
                    self.pending.push(Effect::DeleteFiles(gone));
                }
                self.refresh_clip_view();
            }
            NativeAction::ToggleClipboardDetail => {
                self.clip_detail = !self.clip_detail;
                self.db.set_setting(SETTING_CLIPBOARD_DETAIL, if self.clip_detail { "on" } else { "off" });
                self.refresh_clip_view();
            }
            NativeAction::OpenQuicklink(id) => {
                if let Some(link) = self.quicklinks.iter().find(|l| l.id == id).cloned() {
                    self.record_use(&link.command_id());
                    let effects = self.open_quicklink(&link, "");
                    self.pending.extend(effects);
                }
            }
            NativeAction::CreateQuicklink => self.open_quicklink_form(None),
            NativeAction::EditQuicklink(id) => {
                if let Some(link) = self.quicklinks.iter().find(|l| l.id == id).cloned() {
                    self.open_quicklink_form(Some(&link));
                }
            }
            NativeAction::DuplicateQuicklink(id) => {
                if let Some(link) = self.quicklinks.iter().find(|l| l.id == id).cloned() {
                    let copy = Quicklink { name: format!("{} Copy", link.name), keyword: String::new(), ..link };
                    self.db.save_quicklink(None, &copy);
                    self.reload_quicklinks();
                }
            }
            NativeAction::DeleteQuicklink(id) => {
                self.db.delete_quicklink(id);
                self.reload_quicklinks();
            }
            NativeAction::ExecShell(command) => {
                let view = self.push_native("Output", manage::shell_output(&command, None));
                self.pending.push(Effect::ExecShell { view, command });
            }
            NativeAction::RerunShell(command) => {
                self.replace_native(view_id, manage::shell_output(&command, None));
                self.pending.push(Effect::ExecShell { view: view_id, command });
            }
            NativeAction::DeleteCalc(expr) => {
                self.db.delete_calc(&expr);
                self.refresh_calc_history();
            }
            NativeAction::EditCalc(text) => {
                // back to the root, then fill its search (going back clears it)
                self.panel = None;
                self.confirm = None;
                if let Some(closed) = self.nav_mut().back() {
                    self.notify_closed(closed);
                }
                self.set_query(&text);
                self.bump();
            }
            NativeAction::ClearCalcHistory => {
                self.calc_pending = None;
                self.db.clear_calc_history();
                self.refresh_calc_history();
            }
            NativeAction::SetHistoryEnabled(enabled) => {
                self.history_enabled = enabled;
                if !enabled {
                    self.calc_pending = None;
                }
                self.db.set_setting(SETTING_HISTORY, if enabled { "on" } else { "off" });
                self.history.clear();
                self.history_idx = None;
                self.refresh_settings();
                self.refresh_root();
            }
            NativeAction::SetErrorSound(on) => {
                self.error_sound = on;
                self.db.set_setting(SETTING_ERROR_SOUND, if on { "on" } else { "off" });
                self.refresh_settings();
            }
            NativeAction::ResetHistory => {
                self.db.clear_history();
                self.history.clear();
                self.history_idx = None;
                self.refresh_root();
            }
            NativeAction::ShowCommands(ext) => self.open_commands(&ext),
            NativeAction::SetCommandEnabled { ext, id, enabled } => {
                self.db.set_command_enabled(&id, enabled);
                self.command_overrides.insert(id, enabled);
                if let Some((view, open)) = self.commands_view.clone().filter(|(_, open)| *open == ext) {
                    let fresh = self.commands_screen(&open);
                    self.replace_native(view, fresh);
                }
                self.refresh_root();
            }
            NativeAction::SetAppHidden { id, hidden } => {
                self.db.set_app_hidden(&id, hidden);
                if hidden {
                    self.hidden_apps.insert(id);
                } else {
                    self.hidden_apps.remove(&id);
                }
                self.refresh_applications();
                self.refresh_root();
            }
            NativeAction::Toggle { name, enable } => {
                self.db.set_extension_enabled(&name, enable);
                self.runtime.send(RuntimeRequest::SetEnabled { name, enabled: enable });
            }
            NativeAction::Reload(name) => self.runtime.send(RuntimeRequest::ReloadExtension { name }),
            NativeAction::ShowLogs(name) => {
                let lines = self.logs.lines(&name, 200);
                let hint = self.log_dir.as_ref().map(|d| log_path(d, &name).display().to_string()).unwrap_or_else(|| "(in memory)".into());
                self.push_native(&format!("{name}: logs"), manage::logs_detail(&name, &lines, &hint));
            }
            NativeAction::ShowErrors(name) => {
                if let Some(i) = self.info_of(&name) {
                    let recent = self.logs.errors(&name);
                    self.push_native(&format!("{name}: errors"), manage::errors_detail(&i, &recent));
                }
            }
            NativeAction::Remove(name) => match &self.manager {
                Some(m) => match m.remove(&name, false, self.data_root.as_deref()) {
                    Ok(()) => self.runtime.send(RuntimeRequest::Reload),
                    Err(e) => self.error = Some(e.to_string()),
                },
                None => self.error = Some("this build cannot remove extensions".into()),
            },
            NativeAction::OpenFolder(dir) => self.pending.push(Effect::OpenPath(dir)),
            NativeAction::CopyPath(dir) => self.pending.push(Effect::CopyText(dir)),
            NativeAction::SetPermission { name, cap, revoke } => {
                let Some(capability) = Capability::parse(&cap) else { return vec![] };
                let result = perms::update(&self.config_dir.clone(), &name, |o| {
                    if revoke {
                        o.revoke.insert(capability);
                    } else {
                        o.revoke.remove(&capability);
                    }
                });
                match result {
                    Ok(_) => self.runtime.send(RuntimeRequest::ReloadExtension { name }),
                    Err(e) => self.error = Some(e),
                }
            }
        }
        vec![]
    }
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
