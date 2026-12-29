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

fn custom_command(cmd: &custom_commands::CustomCommand) -> CommandInfo {
    CommandInfo {
        id: cmd.command_id(),
        title: cmd.name.clone(),
        subtitle: Some(cmd.command.lines().next().unwrap_or_default().to_string()),
        icon: Some(manage::CUSTOM_ICON.into()),
        mode: CommandMode::NoView,
        extension: None,
        confirm: None,
        disabled_by_default: false,
    }
}

fn snippet_command(s: &snippets::Snippet) -> CommandInfo {
    CommandInfo {
        id: s.command_id(),
        title: s.name.clone(),
        subtitle: Some(s.text.lines().find(|l| !l.trim().is_empty()).unwrap_or_default().to_string()),
        icon: Some(manage::SNIPPET_ICON.into()),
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
        BUILTIN_SHELL | BUILTIN_SHELL_EXEC | SHELL_RUN | BUILTIN_CUSTOM_COMMANDS | BUILTIN_CUSTOM_COMMAND_CREATE => manage::SHELL_TILE,
        id if custom_commands::id_of(id).is_some() => manage::CUSTOM_TINT,
        BUILTIN_SNIPPETS | BUILTIN_SNIPPET_CREATE => manage::SNIPPET_TINT,
        id if snippets::file_of(id).is_some() => manage::SNIPPET_TINT,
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
    let mut custom = mk(BUILTIN_CUSTOM_COMMANDS, "Search Custom Commands", "Find, run, edit and delete your saved shell commands", manage::CUSTOM_ICON);
    custom.mode = CommandMode::View;
    let mut custom_create = mk(BUILTIN_CUSTOM_COMMAND_CREATE, "Create Custom Command", "Save a shell command and run it from the launcher by name", "terminal");
    custom_create.mode = CommandMode::View;
    let mut snippets = mk(BUILTIN_SNIPPETS, "Search Snippets", "Find, paste, edit and delete your saved texts", manage::SNIPPET_ICON);
    snippets.mode = CommandMode::View;
    let mut snippet_create = mk(BUILTIN_SNIPPET_CREATE, "Create Snippet", "Save a text with placeholders and paste it from the launcher", "file-text");
    snippet_create.mode = CommandMode::View;
    let mut quicklink_create = mk(BUILTIN_QUICKLINK_CREATE, "Create Quicklink", "Save a link and open it from the launcher by name or keyword", "bookmark-plus");
    quicklink_create.mode = CommandMode::View;
    vec![
        ext,
        settings,
        calc,
        clipboard,
        quicklinks,
        quicklink_create,
        custom,
        custom_create,
        snippets,
        snippet_create,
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
        all.extend(self.custom_commands.iter().map(custom_command));
        all.extend(self.snippets.iter().map(snippet_command));
        all.extend(builtins());
        all
    }

    /// Replaces the programs in the `PATH`: typing one of them offers to run the line as a shell command.
    pub fn set_path_commands(&mut self, commands: HashSet<String>) {
        self.path_commands = commands;
        self.refresh_root();
    }

    /// The typed line, when it looks like a shell command: its program is in the `PATH` (or is a path to a file).
    pub(crate) fn typed_shell_command(&self) -> Option<String> {
        let typed = self.query().trim();
        let program = manage::cli_of(typed);
        let runnable = self.path_commands.contains(program) || (program.contains('/') && std::path::Path::new(program).is_file());
        (!typed.is_empty() && runnable).then(|| typed.to_string())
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
        let mut aliases: HashMap<&str, &str> = self.quicklinks.iter().zip(&ids).filter(|(l, _)| !l.keyword.is_empty()).map(|(l, id)| (id.as_str(), l.keyword.as_str())).collect();
        let snippet_ids: Vec<String> = self.snippets.iter().map(snippets::Snippet::command_id).collect();
        aliases.extend(self.snippets.iter().zip(&snippet_ids).filter(|(s, _)| !s.keyword.is_empty()).map(|(s, id)| (id.as_str(), s.keyword.as_str())));
        aliases.extend(self.aliases.iter().map(|(id, a)| (id.as_str(), a.as_str())));
        search::search(&self.commands(), query, &history, &aliases, now)
    }

    /// Splits the root list shown with nothing typed into Favorites (in the order the user gave them), Suggestions
    /// (the most used), Applications, Commands and Quicklinks; each other group keeps the ranking order.
    fn group_root(&mut self) {
        let used: HashSet<String> =
            if self.history_enabled { self.db.history().into_iter().filter(|(_, count, _)| *count > 0.).map(|(id, ..)| id).collect() } else { HashSet::new() };
        let mut rest = std::mem::take(&mut self.root_results);
        let favorites: Vec<CommandInfo> = self.db.pins(ROOT_FAVORITES).iter().filter_map(|id| rest.iter().find(|c| &c.id == id).cloned()).collect();
        rest.retain(|c| !favorites.iter().any(|f| f.id == c.id));
        let mut suggestions = vec![];
        rest.retain(|c| {
            let suggest = suggestions.len() < ROOT_SUGGESTIONS && used.contains(&c.id);
            if suggest {
                suggestions.push(c.clone());
            }
            !suggest
        });
        let (apps, rest): (Vec<_>, Vec<_>) = rest.into_iter().partition(|c| c.id.starts_with(APP_PREFIX));
        let (links, rest): (Vec<_>, Vec<_>) = rest.into_iter().partition(|c| quicklinks::id_of(&c.id).is_some());
        let (custom, rest): (Vec<_>, Vec<_>) = rest.into_iter().partition(|c| custom_commands::id_of(&c.id).is_some());
        let (snips, commands): (Vec<_>, Vec<_>) = rest.into_iter().partition(|c| snippets::file_of(&c.id).is_some());
        for (title, group) in [
            ("Favorites", favorites),
            ("Suggestions", suggestions),
            ("Applications", apps),
            ("Commands", commands),
            ("Custom Commands", custom),
            ("Snippets", snips),
            ("Quicklinks", links),
        ] {
            if !group.is_empty() {
                self.root_sections.push((title, group.len()));
                self.root_results.extend(group);
            }
        }
    }

    /// Every fallback command, in the user's order, on or off.
    pub(crate) fn fallbacks(&self) -> Vec<fallbacks::Fallback> {
        fallbacks::ordered(&self.quicklinks, &self.db.setting(SETTING_FALLBACKS).unwrap_or_default())
    }

    /// Whether the root row at `index` is a fallback.
    pub(crate) fn is_fallback_row(&self, index: usize) -> bool {
        self.nav.is_root() && index < self.root_results.len() && index >= self.root_results.len() - self.root_fallbacks
    }

    pub(crate) fn app(&self, command_id: &str) -> Option<&AppEntry> {
        let id = command_id.strip_prefix(APP_PREFIX)?;
        self.apps.iter().find(|a| a.id == id)
    }

    pub(crate) fn refresh_root(&mut self) {
        let q = if self.nav.is_root() { self.nav.top().query.clone() } else { String::new() };
        self.root_results = self.search(&q);
        let typed = q.trim();
        self.root_sections.clear();
        if typed.is_empty() {
            self.group_root();
        }
        let mut at_top = None;
        if let Some((link, rest)) = quicklinks::split_query(&q, &self.quicklinks).filter(|(l, rest)| l.takes_query() && !rest.is_empty()) {
            // "gh rust": the keyword plus what goes into the link's {query}
            let ctx = quicklinks::Context { query: rest, ..Default::default() };
            let id = link.command_id();
            self.root_results.retain(|c| c.id != id);
            self.root_results.insert(0, CommandInfo { title: format!("{}: {rest}", link.name), subtitle: Some(quicklinks::expand(&link.url, &ctx)), ..quicklink_command(link) });
            at_top = Some(link.id);
        }
        if at_top.is_none()
            && let Some((cmd, rest)) = custom_commands::split_query(&q, &self.custom_commands, &self.aliases).filter(|(_, rest)| !rest.is_empty())
        {
            // "kill port 8080": the command's name (or alias) plus the value of its first argument
            let id = cmd.command_id();
            self.root_results.retain(|c| c.id != id);
            let arg = cmd.args.first().map(String::as_str).unwrap_or_default();
            self.root_results.insert(0, CommandInfo { title: format!("{}: {rest}", cmd.name), subtitle: Some(format!("{arg} = {rest}")), ..custom_command(cmd) });
        }
        if self.nav.is_root()
            && let Some(command) = self.typed_shell_command()
        {
            let row = CommandInfo {
                id: SHELL_RUN.into(),
                title: format!("Run \u{201c}{command}\u{201d}"),
                subtitle: Some("Runs with your shell and shows the output".into()),
                icon: Some("terminal".into()),
                mode: CommandMode::NoView,
                extension: None,
                confirm: None,
                disabled_by_default: false,
            };
            // a line with arguments ("killall quickshell") is a command: first, ahead of the loose fuzzy matches; a lone
            // word ("htop") may as well be an app or a command of the launcher, so it goes after the matches
            if command.contains(char::is_whitespace) {
                self.root_results.insert(usize::from(at_top.is_some()), row);
            } else {
                self.root_results.push(row);
            }
        }
        self.root_fallbacks = 0;
        if !typed.is_empty() && self.nav.is_root() {
            // the fallbacks, after the matches: a Search quicklink leaves the results to be one of them
            let shell_row = self.root_results.iter().any(|c| c.id == SHELL_RUN);
            for f in self.fallbacks().into_iter().filter(|f| f.enabled) {
                if f.id == fallbacks::SHELL && shell_row {
                    continue; // the shell row already offers to run it
                }
                let quicklink = quicklinks::id_of(&f.id).and_then(|id| self.quicklinks.iter().find(|l| l.id == id));
                if quicklink.is_some_and(|l| Some(l.id) == at_top) {
                    continue; // addressed by its keyword: it leads already
                }
                self.root_results.retain(|c| c.id != f.id);
                let subtitle = match quicklink {
                    Some(l) => Some(quicklinks::expand(&l.url, &quicklinks::Context { query: typed, ..Default::default() })),
                    None => Some(f.name.clone()),
                };
                let base = quicklink.map(quicklink_command).unwrap_or_else(|| CommandInfo {
                    id: f.id.clone(),
                    title: String::new(),
                    subtitle: None,
                    icon: None,
                    mode: CommandMode::NoView,
                    extension: None,
                    confirm: None,
                    disabled_by_default: false,
                });
                self.root_results.push(CommandInfo { title: f.title(typed), subtitle, icon: Some(f.icon.into()), ..base });
                self.root_fallbacks += 1;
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
