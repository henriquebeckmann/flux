//! The built-in commands and the root search: what the launcher lists before any extension view is open.

use crate::*;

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
    CommandInfo {
        id: link.command_id(),
        title: link.name.clone(),
        subtitle: Some(link.url.clone()),
        icon: Some("link".into()),
        mode: CommandMode::NoView,
        extension: None,
        confirm: None,
        disabled_by_default: false,
    }
}

/// A command's icon: an absolute path is an image file, anything else a builtin name or text.
pub(crate) fn command_icon(icon: &str) -> Icon {
    if icon.starts_with('/') {
        let image = Image { source: ImageSource::Path(icon.into()), mask: ImageMask::None, fallback: Some("app".into()) };
        return Icon { kind: IconKind::Image(image), tint: None };
    }
    Icon::from_str(icon)
}

/// The tile colour of a command by what it is for: settings blue, clipboard and emojis green, links orange,
/// secrets purple, power red, shell dark grey. Extension commands are matched by their icon name; anything
/// else keeps the colour the launcher picks from its name.
pub(crate) fn category_tint(id: &str, icon: &str) -> Option<&'static str> {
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

pub(crate) fn builtins() -> Vec<CommandInfo> {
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

impl Core {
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

    pub(crate) fn app(&self, command_id: &str) -> Option<&AppEntry> {
        let id = command_id.strip_prefix(APP_PREFIX)?;
        self.apps.iter().find(|a| a.id == id)
    }

    pub(crate) fn refresh_root(&mut self) {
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
}
