//! Built-in screens for managing extensions ("Manage Extensions"). They are ordinary view trees
//! built by the core (no Lua); their actions are [`NativeAction`]s the core executes itself.

use std::collections::HashMap;

use flux_api::*;

use crate::clipboard::{self, ClipEntry, ClipKind};
use crate::logs::LogLine;
use crate::quicklinks::{Kind, Quicklink};

#[derive(Debug, Clone, PartialEq)]
pub enum NativeAction {
    ShowInfo(String),
    /// Open the screen that turns the commands of an extension on and off.
    ShowCommands(String),
    SetCommandEnabled { ext: String, id: String, enabled: bool },
    Toggle { name: String, enable: bool },
    Reload(String),
    ShowLogs(String),
    ShowErrors(String),
    Remove(String),
    OpenFolder(String),
    CopyPath(String),
    /// Take a permission away from an extension (`revoke`) or give it back; reloads the extension.
    /// Open Settings > Applications.
    OpenApplications,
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
    /// Copy the text and close the launcher.
    CopyAndClose(String),
    /// Run a command with the user's shell, detached, and close the launcher.
    RunShell(String),
    /// Show or hide the detail panel of the Shell History screen.
    ToggleShellDetail,
    /// Run a command and show its output in a new screen.
    ExecShell(String),
    /// Run the command of the open output screen again, in place.
    RerunShell(String),
    /// Remove one calculation from the calculator history.
    DeleteCalc(String),
    ClearCalcHistory,
    /// Leave the calculator history and put the text in the launcher's search, to edit or continue it.
    EditCalc(String),
    /// Put a clipboard-history entry back on the clipboard and close the launcher.
    CopyClip { kind: ClipKind, content: String },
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
    SetAppHidden { id: String, hidden: bool },
    SetPermission { name: String, cap: String, revoke: bool },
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

fn status_text(s: &ExtensionStatus) -> (&'static str, &'static str, &'static str, &'static str) {
    // (label, icon, color, tag color)
    match s {
        ExtensionStatus::Loaded => ("Running", "check", "green", "green"),
        ExtensionStatus::Disabled => ("Disabled", "x", "gray", "gray"),
        ExtensionStatus::Invalid { .. } => ("Invalid", "warning", "red", "red"),
        ExtensionStatus::Crashed { .. } => ("Restarted", "warning", "orange", "orange"),
        ExtensionStatus::Failed { .. } => ("Failed", "warning", "red", "red"),
    }
}

/// A header-filter option with just a value and a title.
fn plain_option(value: &str, title: &str) -> FieldOption {
    FieldOption { value: value.into(), title: title.into(), icon: None, section: None }
}

fn tags(items: &[String]) -> Vec<Tag> {
    items.iter().map(|t| Tag { text: t.clone(), color: None }).collect()
}

/// The "Manage Extensions" list. `can_remove` tells which extensions `flux remove` could delete.
pub fn extensions_list(infos: &[ExtensionInfo], can_remove: impl Fn(&ExtensionInfo) -> bool) -> Native {
    let mut ids = Ids::new();
    let (mut running, mut disabled, mut broken) = (Vec::new(), Vec::new(), Vec::new());
    for i in infos {
        let (label, icon_name, tint, tag_color) = status_text(&i.status);
        let mut sections = vec![ActionSection {
            title: None,
            actions: vec![ids.action("Show Details", NativeAction::ShowInfo(i.name.clone())), ids.action(if i.enabled { "Disable" } else { "Enable" }, NativeAction::Toggle { name: i.name.clone(), enable: !i.enabled })],
        }];
        let mut more = vec![ids.action("Manage Commands", NativeAction::ShowCommands(i.name.clone())), ids.action("Reload", NativeAction::Reload(i.name.clone())), ids.action("Show Logs", NativeAction::ShowLogs(i.name.clone()))];
        if matches!(i.status, ExtensionStatus::Invalid { .. } | ExtensionStatus::Crashed { .. } | ExtensionStatus::Failed { .. }) {
            more.insert(0, ids.action("Show Errors", NativeAction::ShowErrors(i.name.clone())));
        }
        sections.push(ActionSection { title: Some("Extension".into()), actions: more });
        let mut files = vec![ids.action("Open Folder", NativeAction::OpenFolder(i.dir.clone())), ids.action("Copy Path", NativeAction::CopyPath(i.dir.clone()))];
        if can_remove(i) {
            let mut remove = ids.action("Remove Extension", NativeAction::Remove(i.name.clone()));
            remove.style = ActionStyle::Destructive;
            remove.confirm = Some(Confirm { title: format!("Remove {}?", i.title), message: Some("The extension's files are deleted. Its stored data is kept.".into()) });
            files.push(remove);
        }
        sections.push(ActionSection { title: Some("Files".into()), actions: files });
        let mut accessories = Vec::new();
        if !i.version.is_empty() {
            accessories.push(Accessory { text: Some(format!("v{}", i.version)), ..Default::default() });
        }
        accessories.push(Accessory { tag: Some(Tag { text: if i.source == ExtensionSource::Dev { "dev".into() } else { "installed".into() }, color: None }), ..Default::default() });
        accessories.push(Accessory { tag: Some(Tag { text: label.into(), color: Some(tag_color.into()) }), ..Default::default() });
        let item = ListItem {
            key: i.name.clone(),
            title: i.title.clone(),
            subtitle: Some(match &i.description {
                Some(d) => format!("{} · {d}", i.name),
                None => i.name.clone(),
            }),
            icon: Some(icon(icon_name, tint)),
            accessories,
            keywords: i.commands.clone(),
            group: None,
            actions: sections,
            detail: None,
        };
        match i.status {
            ExtensionStatus::Loaded => &mut running,
            ExtensionStatus::Disabled => &mut disabled,
            _ => &mut broken,
        }
        .push(item);
    }
    let node = ViewNode::List(ListView {
        title: Some("Manage Extensions".into()),
        search_bar_placeholder: Some("Search extensions…".into()),
        empty: EmptyView { title: Some("No extensions found".into()), description: Some("Install one with `flux install <path>`".into()), icon: Some(icon("package", "gray")) },
        sections: vec![
            Section { key: "running".into(), title: Some("Running".into()), items: running, ..Default::default() },
            Section { key: "disabled".into(), title: Some("Disabled".into()), items: disabled, ..Default::default() },
            Section { key: "broken".into(), title: Some("Needs Attention".into()), items: broken, ..Default::default() },
        ],
        filter: Some(ViewFilter {
            all_label: "All Extensions".into(),
            options: vec![plain_option("running", "Running"), plain_option("disabled", "Disabled"), plain_option("broken", "Needs Attention")],
        }),
        ..Default::default()
    });
    Native { node, actions: ids.map }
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

/// The calculator history: `(expression, result, used_at in microseconds)`, newest first.
pub fn calculator_history(entries: &[(String, String, i64)], now_micros: i64) -> Native {
    let mut ids = Ids::new();
    let items = entries
        .iter()
        .map(|(expr, result, used_at)| {
            let edit = ids.action("Edit Expression", NativeAction::EditCalc(expr.clone()));
            let copy_result = ids.action("Copy Result", NativeAction::CopyAndClose(result.clone()));
            let mut cont = ids.action("Continue from Result", NativeAction::EditCalc(result.clone()));
            cont.shortcut = Some(Shortcut::new("r").ctrl());
            let copy_expr = ids.action("Copy Expression", NativeAction::CopyAndClose(expr.clone()));
            let copy_both = ids.action("Copy Expression and Result", NativeAction::CopyAndClose(format!("{expr} = {result}")));
            let delete = ids.action("Delete Entry", NativeAction::DeleteCalc(expr.clone()));
            let mut clear = ids.action("Clear History", NativeAction::ClearCalcHistory);
            clear.style = ActionStyle::Destructive;
            clear.confirm = Some(Confirm { title: "Clear the calculator history?".into(), message: Some("Every saved calculation is deleted.".into()) });
            ListItem {
                key: expr.clone(),
                title: result.clone(),
                subtitle: Some(expr.clone()),
                icon: Some(icon("calculator", "green")),
                accessories: vec![Accessory { text: Some(ago((now_micros - used_at) / 1_000_000)), ..Default::default() }],
                keywords: vec![],
                group: None,
                actions: vec![
                    ActionSection { title: None, actions: vec![edit, copy_result, cont, copy_expr, copy_both] },
                    ActionSection { title: None, actions: vec![delete, clear] },
                ],
                detail: None,
            }
        })
        .collect();
    let node = ViewNode::List(ListView {
        title: Some("Calculator History".into()),
        search_bar_placeholder: Some("Search calculations…".into()),
        empty: EmptyView { title: Some("No calculations yet".into()), description: Some("Type an expression such as 2*(3+4) in the launcher's search".into()), icon: Some(icon("calculator", "gray")) },
        sections: vec![Section { key: "all".into(), items, ..Default::default() }],
        ..Default::default()
    });
    Native { node, actions: ids.map }
}

/// How many clipboard rows the screen draws at once.
const CLIPBOARD_ROWS: usize = 1000;
/// Longest text shown in the detail's code block.
const CLIPBOARD_PREVIEW_CHARS: usize = 4000;

fn clip_icon(e: &ClipEntry) -> Icon {
    match e.kind {
        ClipKind::Text => icon("file-text", "gray"),
        ClipKind::Link => icon("link", "blue"),
        // no text + a tint: the row draws a tile filled with the colour
        ClipKind::Color => Icon { kind: IconKind::Text(String::new()), tint: clipboard::color(&e.content) },
        ClipKind::Email => icon("at", "orange"),
        ClipKind::Files => icon("file", "gray"),
        ClipKind::Image => Icon {
            kind: IconKind::Image(Image { source: ImageSource::Path(e.content.clone()), mask: ImageMask::RoundedRectangle, fallback: Some("image".into()) }),
            tint: None,
        },
    }
}

/// The Clipboard History screen: what was copied, newest first, filtered by the search. `now_micros` is the current
/// time and `utc_offset` the local time zone's distance from UTC in seconds. With `show_detail` each entry carries a
/// preview (text, picture, colour sample) and when it was copied; Ctrl+D switches that on and off.
pub fn clipboard_screen(entries: &[ClipEntry], query: &str, now_micros: i64, utc_offset: i64, show_detail: bool) -> Native {
    let mut ids = Ids::new();
    let query = query.trim();
    let mut matches: Vec<(i32, &ClipEntry)> = entries.iter().filter_map(|e| crate::search::fuzzy_score(query, &clipboard::haystack(e)).map(|s| (s, e))).collect();
    matches.sort_by_key(|(score, _)| std::cmp::Reverse(*score)); // stable: recency breaks ties
    let items = matches
        .into_iter()
        .take(CLIPBOARD_ROWS)
        .map(|(_, e)| {
            let copy = ids.action("Copy to Clipboard", NativeAction::CopyClip { kind: e.kind, content: e.content.clone() });
            let open = matches!(e.kind, ClipKind::Link | ClipKind::Email).then(|| {
                let (title, url) = if e.kind == ClipKind::Email { ("Send Email", format!("mailto:{}", e.content.trim())) } else { ("Open Link", e.content.trim().to_string()) };
                let mut a = ids.action(title, NativeAction::OpenLink(url));
                a.shortcut = Some(Shortcut::new("o").ctrl());
                a
            });
            let delete = ids.action("Delete Entry", NativeAction::DeleteClip(e.id));
            let mut clear = ids.action("Clear History", NativeAction::ClearClipboard);
            clear.style = ActionStyle::Destructive;
            clear.confirm = Some(Confirm { title: "Clear the clipboard history?".into(), message: Some("Everything that was copied is forgotten.".into()) });
            ListItem {
                key: format!("clip:{}", e.id),
                title: clipboard::title(e),
                icon: Some(clip_icon(e)),
                accessories: if show_detail { vec![] } else { vec![Accessory { text: Some(ago((now_micros - e.used_at) / 1_000_000)), ..Default::default() }] },
                actions: vec![ActionSection { title: None, actions: [Some(copy), open].into_iter().flatten().collect() }, ActionSection { title: None, actions: vec![delete, clear] }],
                detail: show_detail.then(|| clipboard_detail(e, utc_offset)),
                group: Some(e.kind.as_str().into()),
                ..Default::default()
            }
        })
        .collect();
    let mut toggle = ids.action(if show_detail { "Hide Detail" } else { "Show Detail" }, NativeAction::ToggleClipboardDetail);
    toggle.shortcut = Some(Shortcut::new("d").ctrl());
    let node = ViewNode::List(ListView {
        title: Some("Clipboard History".into()),
        search_bar_placeholder: Some("Type to filter entries\u{2026}".into()),
        filtering: false,
        is_showing_detail: show_detail,
        empty: EmptyView { title: Some("Nothing copied yet".into()), description: Some("What you copy shows up here while the launcher runs".into()), icon: Some(icon("clipboard", "gray")) },
        sections: vec![Section { key: "recent".into(), title: Some("Most recent".into()), items, ..Default::default() }],
        filter: Some(ViewFilter {
            all_label: "All Types".into(),
            options: [("text", "Text"), ("link", "Links"), ("email", "Emails"), ("color", "Colors"), ("image", "Images"), ("files", "Files")].map(|(v, t)| plain_option(v, t)).into(),
        }),
        actions: vec![ActionSection { title: None, actions: vec![toggle] }],
        ..Default::default()
    });
    Native { node, actions: ids.map }
}

/// The preview of an entry, then where it came from, what it is and when it was copied.
fn clipboard_detail(e: &ClipEntry, utc_offset: i64) -> ItemDetail {
    let label = |title: &str, text: String| MetaItem::Label { title: title.into(), text, icon: None };
    let when = |micros: i64| crate::shell::local_time(micros / 1_000_000, utc_offset);
    let mut metadata = vec![];
    let block = match e.kind {
        ClipKind::Color => DetailBlock::Swatch { color: clipboard::color(&e.content).unwrap_or_else(|| e.content.clone()), label: Some(clipboard::title(e)) },
        ClipKind::Image => DetailBlock::Image(Image { source: ImageSource::Path(e.content.clone()), mask: ImageMask::None, fallback: Some("image".into()) }),
        ClipKind::Files => DetailBlock::Markdown(fence(&clipboard::paths(&e.content).join("\n"))),
        ClipKind::Text | ClipKind::Link | ClipKind::Email => {
            let text: String = e.content.chars().take(CLIPBOARD_PREVIEW_CHARS).collect();
            DetailBlock::Markdown(fence(&text))
        }
    };
    if !e.app.is_empty() {
        metadata.push(label("Application", e.app.clone()));
    }
    metadata.push(label("Content type", e.kind.label().into()));
    match e.kind {
        ClipKind::Image if !e.info.is_empty() => metadata.push(label("Dimensions", e.info.clone())),
        ClipKind::Files => {
            let paths = clipboard::paths(&e.content);
            if let [one] = paths.as_slice() {
                metadata.push(label("Name", clipboard::file_name(one).into()));
                metadata.push(label("Path", one.clone()));
                metadata.push(label("Type", clipboard::file_type(one)));
            } else {
                metadata.push(label("Items", paths.len().to_string()));
            }
        }
        _ => {}
    }
    metadata.push(label("Times copied", e.times.to_string()));
    metadata.push(label("Last copied", when(e.used_at)));
    metadata.push(label("First copied", when(e.first_at)));
    ItemDetail { blocks: vec![block], metadata }
}

/// The Quicklinks screen: every saved link, filtered by the search on its name, link and keyword.
pub fn quicklinks_screen(links: &[Quicklink]) -> Native {
    let mut ids = Ids::new();
    let (mut found, mut searches) = (Vec::new(), Vec::new());
    for l in links {
        let item = {
            let open = ids.action("Open in Browser", NativeAction::OpenQuicklink(l.id));
            let mut edit = ids.action("Edit Quicklink", NativeAction::EditQuicklink(l.id));
            edit.shortcut = Some(Shortcut::new("e").ctrl());
            let mut duplicate = ids.action("Duplicate Quicklink", NativeAction::DuplicateQuicklink(l.id));
            duplicate.shortcut = Some(Shortcut::new("d").ctrl());
            let copy = ids.action("Copy Link", NativeAction::CopyAndClose(l.url.clone()));
            let mut delete = ids.action("Delete Quicklink", NativeAction::DeleteQuicklink(l.id));
            delete.style = ActionStyle::Destructive;
            delete.confirm = Some(Confirm { title: format!("Delete {}?", l.name), message: Some("The quicklink is removed from the launcher.".into()) });
            let mut create = ids.action("Create Quicklink", NativeAction::CreateQuicklink);
            create.shortcut = Some(Shortcut::new("n").ctrl());
            ListItem {
                key: format!("ql:{}", l.id),
                title: l.name.clone(),
                subtitle: Some(l.url.clone()),
                icon: Some(crate::quicklinks::icon(l)),
                accessories: [
                    (l.kind == Kind::Search).then(|| Accessory { tag: Some(Tag { text: "Search".into(), color: Some("purple".into()) }), ..Default::default() }),
                    (!l.keyword.is_empty()).then(|| Accessory { tag: Some(Tag { text: l.keyword.clone(), color: None }), ..Default::default() }),
                ]
                .into_iter()
                .flatten()
                .collect(),
                keywords: vec![l.keyword.clone()],
                actions: vec![
                    ActionSection { title: None, actions: vec![open, copy] },
                    ActionSection { title: None, actions: vec![create, edit, duplicate] },
                    ActionSection { title: None, actions: vec![delete] },
                ],
                ..Default::default()
            }
        };
        if l.kind == Kind::Search { &mut searches } else { &mut found }.push(item);
    }
    let node = ViewNode::List(ListView {
        title: Some("Quicklinks".into()),
        search_bar_placeholder: Some("Search quicklinks\u{2026}".into()),
        empty: EmptyView {
            title: Some("No quicklinks yet".into()),
            description: Some("Run \"Create Quicklink\" from the launcher to save your first link".into()),
            icon: Some(icon("link", "gray")),
        },
        sections: vec![Section { key: "link".into(), items: found, ..Default::default() }, Section { key: "search".into(), items: searches, ..Default::default() }],
        filter: Some(ViewFilter {
            all_label: "All Quicklinks".into(),
            options: vec![plain_option("link", "Links"), plain_option("search", "Searches")],
        }),
        pin_scope: Some("builtin:quicklinks".into()),
        ..Default::default()
    });
    Native { node, actions: ids.map }
}

/// The form to create a quicklink, or to change `link`.
pub fn quicklink_form(link: Option<&Quicklink>) -> Native {
    let title = if link.is_some() { "Edit Quicklink" } else { "Create Quicklink" };
    let mut kind = Field::new(
        "kind",
        FieldKind::Dropdown {
            options: vec![
                FieldOption { value: Kind::Link.as_str().into(), title: "Link".into(), icon: None, section: None },
                FieldOption { value: Kind::Search.as_str().into(), title: "Search".into(), icon: None, section: None },
            ],
        },
    );
    kind.title = Some("Type".into());
    kind.info = Some("Link opens when you find it by name or keyword. Search is also offered for anything you type in the launcher, and what you typed goes into {query}".into());
    kind.default = Some(FieldValue::Text(link.map_or(Kind::Link, |l| l.kind).as_str().into()));
    let mut name = Field::new("name", FieldKind::Text);
    name.title = Some("Name".into());
    name.placeholder = Some("GitHub".into());
    name.required = true;
    name.autofocus = true;
    name.default = link.map(|l| FieldValue::Text(l.name.clone()));
    let mut url = Field::new("url", FieldKind::Text);
    url.title = Some("Link".into());
    url.placeholder = Some("https://github.com/search?q={query}".into());
    url.info = Some("http, https or mailto. Placeholders: {query} is what you type after the keyword, {clipboard} the last text you copied, {date} today (YYYY-MM-DD)".into());
    url.required = true;
    url.default = link.map(|l| FieldValue::Text(l.url.clone()));
    let mut keyword = Field::new("keyword", FieldKind::Text);
    keyword.title = Some("Keyword".into());
    keyword.placeholder = Some("gh".into());
    keyword.info = Some("Optional. Type it in the launcher to find the link first; with {query}, text after it fills the link (\"gh rust\")".into());
    keyword.default = link.filter(|l| !l.keyword.is_empty()).map(|l| FieldValue::Text(l.keyword.clone()));
    let node = ViewNode::Form(FormView { title: Some(title.into()), submit_title: Some("Save".into()), fields: vec![name, kind, url, keyword], ..Default::default() });
    Native { node, actions: HashMap::new() }
}

/// The dark tile behind the terminal icon, in the Shell screen and on its root row.
pub(crate) const SHELL_TILE: &str = "#2e2e38";

/// How many history rows the Shell screen draws at once (the rest is one search away).
const SHELL_ROWS: usize = 200;

/// The Shell History screen: the commands of the user's shell filtered by the search (best match first, newest
/// first among equals) under a header with the shell's name and how many commands match. The core filters, so the
/// view comes with `filtering: false`. `now` is in Unix seconds. With `show_detail` the screen is split and each
/// command carries its detail (the command, when it ran, its CLI and the shell); Ctrl+D switches that on and off.
pub fn shell_screen(history: &crate::shell::History, query: &str, now: i64, show_detail: bool) -> Native {
    let mut ids = Ids::new();
    let query = query.trim();
    let mut matches: Vec<(i32, &crate::shell::Entry)> = history.entries.iter().filter_map(|e| crate::search::fuzzy_score(query, &e.command).map(|s| (s, e))).collect();
    matches.sort_by_key(|(score, _)| std::cmp::Reverse(*score)); // stable: recency breaks ties
    let total = matches.len();
    let items = matches
        .into_iter()
        .take(SHELL_ROWS)
        .map(|(_, e)| {
            // Enter runs it and shows what it printed; Ctrl+Enter starts it detached (programs with a window, long-running ones)
            let run = ids.action("Run Command", NativeAction::ExecShell(e.command.clone()));
            let background = ids.action("Run in Background", NativeAction::RunShell(e.command.clone()));
            let copy = ids.action("Copy Command", NativeAction::CopyAndClose(e.command.clone()));
            ListItem {
                key: format!("history:{}", e.command),
                title: e.command.clone(),
                icon: Some(icon("terminal", SHELL_TILE)),
                accessories: e.at.map(|at| Accessory { text: Some(ago((now - at).max(0))), ..Default::default() }).into_iter().collect(),
                actions: vec![ActionSection { title: None, actions: vec![run, background, copy] }],
                detail: show_detail.then(|| shell_detail(history, e)),
                ..Default::default()
            }
        })
        .collect();
    let mut toggle = ids.action(if show_detail { "Hide Detail" } else { "Show Detail" }, NativeAction::ToggleShellDetail);
    toggle.shortcut = Some(Shortcut::new("d").ctrl());
    let title = (!history.shell.is_empty()).then(|| format!("{} {total}", history.shell));
    let node = ViewNode::List(ListView {
        title: Some("Shell History".into()),
        search_bar_placeholder: Some("Search shell history\u{2026}".into()),
        filtering: false,
        is_showing_detail: show_detail,
        empty: EmptyView { title: Some("No commands found".into()), description: Some("Nothing in your shell history matches".into()), icon: Some(icon("terminal", "gray")) },
        sections: vec![Section { key: "all".into(), title, items, ..Default::default() }],
        actions: vec![ActionSection { title: None, actions: vec![toggle] }],
        ..Default::default()
    });
    Native { node, actions: ids.map }
}

/// The detail of one history entry: the command in a code block, then when it ran, its CLI and the shell.
fn shell_detail(history: &crate::shell::History, e: &crate::shell::Entry) -> ItemDetail {
    let mut metadata = vec![];
    if let Some(at) = e.at {
        metadata.push(MetaItem::Label { title: "Time".into(), text: crate::shell::local_time(at, history.utc_offset), icon: None });
    }
    metadata.push(MetaItem::TagList { title: "CLI".into(), tags: vec![Tag { text: cli_of(&e.command).into(), color: None }] });
    metadata.push(MetaItem::Label { title: "Shell".into(), text: history.shell.clone(), icon: Some(icon("terminal", "gray")) });
    ItemDetail { blocks: vec![DetailBlock::Markdown(fence(&e.command))], metadata }
}

/// The program a command line starts: its first word, past leading `VAR=value` assignments.
fn cli_of(command: &str) -> &str {
    let is_assignment = |w: &str| w.split_once('=').is_some_and(|(name, _)| !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'));
    let mut words = command.split_whitespace();
    let first = words.clone().next().unwrap_or("");
    words.find(|w| !is_assignment(w)).unwrap_or(first)
}

/// "Execute Shell Command": what is typed is the command; Enter runs it and shows the output.
pub fn shell_exec_screen(query: &str) -> Native {
    let mut ids = Ids::new();
    let query = query.trim();
    let items = if query.is_empty() {
        vec![]
    } else {
        let run = ids.action("Execute", NativeAction::ExecShell(query.into()));
        // Ctrl+Enter starts it detached and without the 30 s limit (a bar, a wallpaper daemon, anything that stays running)
        let background = ids.action("Run in Background", NativeAction::RunShell(query.into()));
        let copy = ids.action("Copy Command", NativeAction::CopyAndClose(query.into()));
        vec![ListItem {
            key: "exec".into(),
            title: format!("Execute \u{201c}{query}\u{201d}"),
            subtitle: Some("Runs with your shell and shows the output".into()),
            icon: Some(icon("terminal", SHELL_TILE)),
            actions: vec![ActionSection { title: None, actions: vec![run, background, copy] }],
            ..Default::default()
        }]
    };
    let node = ViewNode::List(ListView {
        title: Some("Execute Shell Command".into()),
        search_bar_placeholder: Some("Type a shell command\u{2026}".into()),
        filtering: false,
        empty: EmptyView { title: Some("Type a shell command".into()), description: Some("Press Enter to run it and see the output".into()), icon: Some(icon("terminal", "gray")) },
        sections: vec![Section { key: "all".into(), items, ..Default::default() }],
        ..Default::default()
    });
    Native { node, actions: ids.map }
}

/// The output screen of a command: `$ command` and what it printed in a code block. `None` = still running.
pub fn shell_output(command: &str, output: Option<&ShellOutput>) -> Native {
    let mut ids = Ids::new();
    let mut md = match output {
        Some(o) if !o.text.is_empty() => fence(&format!("$ {command}\n{}", o.text)),
        _ => fence(&format!("$ {command}")),
    };
    let mut sections = vec![];
    if let Some(o) = output {
        let note = if o.timed_out {
            Some("Stopped: it was still running after 30 seconds.".to_string())
        } else if o.code.is_none() {
            Some("The command was stopped before it finished.".to_string())
        } else if o.code != Some(0) {
            Some(format!("Exit code {}", o.code.unwrap_or_default()))
        } else if o.text.is_empty() {
            Some("No output.".to_string())
        } else {
            None
        };
        for line in note.into_iter().chain(o.truncated.then(|| "The output was cut: only the first 256 KB of each stream is shown.".to_string())) {
            md.push_str(&format!("\n\n_{line}_"));
        }
        let mut first = vec![];
        if !o.text.is_empty() {
            first.push(ids.action("Copy to Clipboard", NativeAction::CopyAndClose(o.text.clone())));
        }
        first.push(ids.action("Copy Command", NativeAction::CopyAndClose(command.into())));
        sections.push(ActionSection { title: None, actions: first });
        sections.push(ActionSection {
            title: None,
            actions: vec![ids.action("Run Again", NativeAction::RerunShell(command.into())), ids.action("Run in Background", NativeAction::RunShell(command.into()))],
        });
    }
    let node = ViewNode::Detail(DetailView { title: Some("Output".into()), is_loading: output.is_none(), blocks: vec![DetailBlock::Markdown(md)], actions: sections, ..Default::default() });
    Native { node, actions: ids.map }
}

/// The emoji picker: a grid of every emoji, one section per Unicode group. Skin-tone variants are left out
/// (they would multiply the grid by five); the default glyph is what gets copied. (The crate reports
/// that default as `SkinTone::Default`, not `None`, for every emoji that accepts a tone.) Cells are wide enough for
/// the name to wrap onto two lines.
pub fn emoji_grid() -> Native {
    let mut ids = Ids::new();
    let filter = ViewFilter {
        all_label: "All Categories".into(),
        options: emojis::Group::iter()
            .map(|g| FieldOption { value: format!("{g:?}"), title: emoji_group_title(g).into(), icon: None, section: None })
            .collect(),
    };
    let sections = emojis::Group::iter()
        .map(|group| {
            let items = group
                .emojis()
                .filter(|e| matches!(e.skin_tone(), None | Some(emojis::SkinTone::Default)))
                .map(|e| {
                    let mut actions = vec![ids.action("Copy Emoji", NativeAction::CopyAndClose(e.as_str().into()))];
                    if let Some(code) = e.shortcode() {
                        actions.push(ids.action("Copy Shortcode", NativeAction::CopyAndClose(format!(":{code}:"))));
                    }
                    GridItem {
                        key: e.as_str().into(),
                        content: GridContent::Text(e.as_str().into()),
                        title: Some(e.name().into()),
                        subtitle: None,
                        keywords: e.shortcodes().map(|c| c.replace('_', " ")).collect(),
                        group: None,
                        actions: vec![ActionSection { title: None, actions }],
                    }
                })
                .collect();
            Section { key: format!("{group:?}"), title: Some(emoji_group_title(group).into()), items, ..Default::default() }
        })
        .collect();
    let node = ViewNode::Grid(GridView {
        title: Some("Emojis".into()),
        search_bar_placeholder: Some("Search emojis…".into()),
        size: GridSize::Custom { width: 76., height: 76. },
        title_in_footer: true,
        empty: EmptyView { title: Some("No emojis found".into()), description: Some("Try another word, such as smile or heart".into()), icon: Some(icon("star", "gray")) },
        sections,
        filter: Some(filter),
        pin_scope: Some("builtin:emojis".into()),
        ..Default::default()
    });
    Native { node, actions: ids.map }
}

fn emoji_group_title(group: emojis::Group) -> &'static str {
    use emojis::Group::*;
    match group {
        SmileysAndEmotion => "Smileys & Emotion",
        PeopleAndBody => "People & Body",
        AnimalsAndNature => "Animals & Nature",
        FoodAndDrink => "Food & Drink",
        TravelAndPlaces => "Travel & Places",
        Activities => "Activities",
        Objects => "Objects",
        Symbols => "Symbols",
        Flags => "Flags",
    }
}

/// The Settings home: one row per section.
pub fn settings_list(history_enabled: bool, error_sound: bool, clip_limit: usize, size: crate::LauncherSize, reset_after: std::time::Duration) -> Native {
    let mut ids = Ids::new();
    let open = ids.action("Open", NativeAction::OpenApplications);
    let toggle = ids.action(if history_enabled { "Disable" } else { "Enable" }, NativeAction::SetHistoryEnabled(!history_enabled));
    let sound = ids.action(if error_sound { "Disable" } else { "Enable" }, NativeAction::SetErrorSound(!error_sound));
    let mut reset = ids.action("Reset", NativeAction::ResetHistory);
    reset.style = ActionStyle::Destructive;
    reset.confirm = Some(Confirm { title: "Reset usage history?".into(), message: Some("The ranking of applications and commands starts from scratch. Hidden applications stay hidden.".into()) });
    let open_limit = ids.action("Choose", NativeAction::OpenClipboardLimit);
    let open_size = ids.action("Choose", NativeAction::OpenLauncherSize);
    let open_reset = ids.action("Choose", NativeAction::OpenResetPolicy);
    let items = vec![
        ListItem {
            key: "applications".into(),
            title: "Applications".into(),
            subtitle: Some("Choose which installed applications the launcher shows".into()),
            icon: Some(icon("app", "blue")),
            actions: vec![ActionSection { title: None, actions: vec![open] }],
            ..Default::default()
        },
        ListItem {
            key: "usage-history".into(),
            title: "Usage History".into(),
            subtitle: Some("Remember what you open and search to rank the results; off keeps the list alphabetical".into()),
            icon: Some(icon("clock", "orange")),
            accessories: vec![Accessory { tag: Some(Tag { text: if history_enabled { "On" } else { "Off" }.into(), color: Some(if history_enabled { "green" } else { "gray" }.into()) }), ..Default::default() }],
            actions: vec![ActionSection { title: None, actions: vec![toggle] }],
            ..Default::default()
        },
        ListItem {
            key: "error-sound".into(),
            title: "Error Sound".into(),
            subtitle: Some("Play the system sound when a key has nothing to do, like Backspace on a field with no text".into()),
            icon: Some(icon("bell", "pink")),
            accessories: vec![Accessory { tag: Some(Tag { text: if error_sound { "On" } else { "Off" }.into(), color: Some(if error_sound { "green" } else { "gray" }.into()) }), ..Default::default() }],
            actions: vec![ActionSection { title: None, actions: vec![sound] }],
            ..Default::default()
        },
        ListItem {
            key: "clipboard-limit".into(),
            title: "Clipboard History Limit".into(),
            subtitle: Some("How many copied items Clipboard History keeps; the oldest go first".into()),
            icon: Some(icon("clipboard", "purple")),
            accessories: vec![Accessory { tag: Some(Tag { text: format!("{clip_limit} items"), color: Some("gray".into()) }), ..Default::default() }],
            actions: vec![ActionSection { title: None, actions: vec![open_limit] }],
            ..Default::default()
        },
        ListItem {
            key: "launcher-size".into(),
            title: "Launcher Size".into(),
            subtitle: Some("How big the launcher window is".into()),
            icon: Some(icon("app", "green")),
            accessories: vec![Accessory { tag: Some(Tag { text: size.label().into(), color: Some("gray".into()) }), ..Default::default() }],
            actions: vec![ActionSection { title: None, actions: vec![open_size] }],
            ..Default::default()
        },
        ListItem {
            key: "reset-to-root".into(),
            title: "Reset to Root".into(),
            subtitle: Some("When the launcher forgets the screen and search you left and starts over".into()),
            icon: Some(icon("refresh", "yellow")),
            accessories: vec![Accessory { tag: Some(Tag { text: crate::reset_policy::label_of(reset_after), color: Some("gray".into()) }), ..Default::default() }],
            actions: vec![ActionSection { title: None, actions: vec![open_reset] }],
            ..Default::default()
        },
        ListItem {
            key: "reset-history".into(),
            title: "Reset Usage History".into(),
            subtitle: Some("Forget how often and how recently things were used, and the recent searches".into()),
            icon: Some(icon("history", "red")),
            actions: vec![ActionSection { title: None, actions: vec![reset] }],
            ..Default::default()
        },
    ];
    let node = ViewNode::List(ListView {
        title: Some("Settings".into()),
        search_bar_placeholder: Some("Search settings…".into()),
        sections: vec![Section { key: "all".into(), items, ..Default::default() }],
        ..Default::default()
    });
    Native { node, actions: ids.map }
}

/// Settings > Reset to Root: when to start over, the one matching `current` ticked (none if only `config.toml` sets it).
pub fn reset_policy_list(current: std::time::Duration) -> Native {
    let mut ids = Ids::new();
    let now = crate::ResetPolicy::from_duration(current);
    let items = crate::ResetPolicy::ALL
        .into_iter()
        .map(|policy| {
            let choose = ids.action("Use This", NativeAction::SetResetPolicy(policy));
            ListItem {
                key: format!("reset:{}", policy.as_str()),
                title: policy.label().into(),
                subtitle: Some(policy.description().into()),
                icon: Some(if Some(policy) == now { icon("check", "green") } else { icon("refresh", "gray") }),
                accessories: if Some(policy) == now { vec![Accessory { tag: Some(Tag { text: "Current".into(), color: Some("green".into()) }), ..Default::default() }] } else { vec![] },
                actions: vec![ActionSection { title: None, actions: vec![choose] }],
                ..Default::default()
            }
        })
        .collect();
    let node = ViewNode::List(ListView {
        title: Some("Reset to Root".into()),
        search_bar_placeholder: Some("Search\u{2026}".into()),
        selected_key: now.map(|p| format!("reset:{}", p.as_str())),
        sections: vec![Section { key: "all".into(), items, ..Default::default() }],
        ..Default::default()
    });
    Native { node, actions: ids.map }
}

/// Settings > Launcher Size: the sizes to choose from, `current` ticked.
pub fn launcher_size_list(current: crate::LauncherSize) -> Native {
    let mut ids = Ids::new();
    let items = crate::LauncherSize::ALL
        .into_iter()
        .map(|size| {
            let (w, h) = size.dimensions();
            let choose = ids.action("Use This Size", NativeAction::SetLauncherSize(size));
            ListItem {
                key: format!("size:{}", size.as_str()),
                title: size.label().into(),
                subtitle: Some(format!("{w} \u{d7} {h}")),
                icon: Some(if size == current { icon("check", "green") } else { icon("app", "gray") }),
                accessories: if size == current { vec![Accessory { tag: Some(Tag { text: "Current".into(), color: Some("green".into()) }), ..Default::default() }] } else { vec![] },
                actions: vec![ActionSection { title: None, actions: vec![choose] }],
                ..Default::default()
            }
        })
        .collect();
    let node = ViewNode::List(ListView {
        title: Some("Launcher Size".into()),
        search_bar_placeholder: Some("Search\u{2026}".into()),
        selected_key: Some(format!("size:{}", current.as_str())),
        sections: vec![Section { key: "all".into(), items, ..Default::default() }],
        ..Default::default()
    });
    Native { node, actions: ids.map }
}

/// The dropdown value that means "the number typed below".
pub(crate) const LIMIT_CUSTOM: &str = "custom";

/// Settings > Clipboard History Limit as a form: a dropdown with the usual numbers (the default marked) and
/// "Custom\u{2026}", plus a field for the number when Custom is chosen. The core handles the submit itself.
pub fn clipboard_limit_form(options: &[usize], default: usize, range: &std::ops::RangeInclusive<usize>, current: usize) -> Native {
    let mut choices: Vec<FieldOption> = options
        .iter()
        .map(|n| FieldOption { value: n.to_string(), title: if *n == default { format!("{n} items (default)") } else { format!("{n} items") }, icon: None, section: None })
        .collect();
    choices.push(FieldOption { value: LIMIT_CUSTOM.into(), title: "Custom\u{2026}".into(), icon: None, section: None });
    let custom = !options.contains(&current);
    let mut keep = Field::new("limit", FieldKind::Dropdown { options: choices });
    keep.title = Some("Keep".into());
    keep.info = Some("How many copied items Clipboard History remembers; the oldest go first".into());
    keep.default = Some(FieldValue::Text(if custom { LIMIT_CUSTOM.into() } else { current.to_string() }));
    keep.autofocus = true;
    let mut amount = Field::new("custom", FieldKind::Text);
    amount.title = Some("Custom amount".into());
    amount.placeholder = Some(format!("Between {} and {}", range.start(), range.end()));
    amount.info = Some("Used when Keep is set to Custom".into());
    amount.default = custom.then(|| FieldValue::Text(current.to_string()));
    let node = ViewNode::Form(FormView { title: Some("Clipboard History Limit".into()), submit_title: Some("Save".into()), fields: vec![keep, amount], ..Default::default() });
    Native { node, actions: HashMap::new() }
}

/// Settings > Clipboard History Limit as a list: the numbers to choose from; `current` is ticked (and listed even if it is not
/// one of the usual numbers, e.g. set in the database by hand).
#[allow(dead_code)] // the list version, kept in case the form is not wanted
pub fn clipboard_limit_list(options: &[usize], current: usize) -> Native {
    let mut ids = Ids::new();
    let mut all: Vec<usize> = options.to_vec();
    if !all.contains(&current) {
        all.push(current);
        all.sort_unstable();
    }
    let items = all
        .into_iter()
        .map(|n| {
            let choose = ids.action("Keep This Many", NativeAction::SetClipboardLimit(n));
            ListItem {
                key: format!("limit:{n}"),
                title: format!("{n} items"),
                icon: Some(if n == current { icon("check", "green") } else { icon("clipboard", "gray") }),
                accessories: if n == current { vec![Accessory { tag: Some(Tag { text: "Current".into(), color: Some("green".into()) }), ..Default::default() }] } else { vec![] },
                actions: vec![ActionSection { title: None, actions: vec![choose] }],
                ..Default::default()
            }
        })
        .collect();
    let node = ViewNode::List(ListView {
        title: Some("Clipboard History Limit".into()),
        search_bar_placeholder: Some("Search\u{2026}".into()),
        sections: vec![Section { key: "all".into(), items, ..Default::default() }],
        ..Default::default()
    });
    Native { node, actions: ids.map }
}

/// Settings > Applications: every installed application, with a Hide/Show action.
/// Whether a command shows up in the root search: the user's choice, else the manifest's default.
pub fn command_enabled(c: &CommandInfo, overrides: &HashMap<String, bool>) -> bool {
    overrides.get(&c.id).copied().unwrap_or(!c.disabled_by_default)
}

/// The commands of one extension, each with a switch for the root search.
pub fn commands_list(ext_title: &str, ext: &str, cmds: &[CommandInfo], overrides: &HashMap<String, bool>) -> Native {
    let mut ids = Ids::new();
    let items = cmds
        .iter()
        .map(|c| {
            let on = command_enabled(c, overrides);
            let toggle = ids.action(if on { "Disable" } else { "Enable" }, NativeAction::SetCommandEnabled { ext: ext.to_string(), id: c.id.clone(), enabled: !on });
            let (text, color) = if on { ("Enabled", "green") } else { ("Disabled", "gray") };
            ListItem {
                key: c.id.clone(),
                title: c.title.clone(),
                subtitle: c.subtitle.clone(),
                icon: Some(icon(c.icon.as_deref().unwrap_or("app"), if on { "green" } else { "gray" })),
                accessories: vec![Accessory { tag: Some(Tag { text: text.into(), color: Some(color.into()) }), ..Default::default() }],
                actions: vec![ActionSection { title: None, actions: vec![toggle] }],
                ..Default::default()
            }
        })
        .collect();
    let node = ViewNode::List(ListView {
        title: Some(format!("{ext_title} Commands")),
        search_bar_placeholder: Some("Search commands…".into()),
        empty: EmptyView { title: Some("No commands".into()), description: Some("Enable the extension first".into()), icon: Some(icon("puzzle", "gray")) },
        sections: vec![Section { key: "all".into(), items, ..Default::default() }],
        ..Default::default()
    });
    Native { node, actions: ids.map }
}

pub fn applications_list(apps: &[AppEntry], hidden: &std::collections::HashSet<String>) -> Native {
    let mut ids = Ids::new();
    let items = apps
        .iter()
        .map(|a| {
            let is_hidden = hidden.contains(&a.id);
            let toggle = ids.action(if is_hidden { "Show in Launcher" } else { "Hide from Launcher" }, NativeAction::SetAppHidden { id: a.id.clone(), hidden: !is_hidden });
            let icon = match &a.icon {
                Some(path) => Icon { kind: IconKind::Image(Image { source: ImageSource::Path(path.clone()), mask: ImageMask::None, fallback: Some("app".into()) }), tint: None },
                None => icon("app", "gray"),
            };
            ListItem {
                key: a.id.clone(),
                title: a.name.clone(),
                subtitle: a.comment.clone(),
                icon: Some(icon),
                accessories: if is_hidden { vec![Accessory { tag: Some(Tag { text: "Hidden".into(), color: Some("gray".into()) }), ..Default::default() }] } else { vec![] },
                keywords: a.keywords.clone(),
                group: None,
                actions: vec![ActionSection { title: None, actions: vec![toggle] }],
                detail: None,
            }
        })
        .collect();
    let node = ViewNode::List(ListView {
        title: Some("Applications".into()),
        search_bar_placeholder: Some("Search applications…".into()),
        empty: EmptyView { title: Some("No applications found".into()), description: None, icon: Some(icon("app", "gray")) },
        sections: vec![Section { key: "all".into(), items, ..Default::default() }],
        ..Default::default()
    });
    Native { node, actions: ids.map }
}

fn fence(text: &str) -> String {
    format!("```\n{}\n```", text.replace("```", "'''"))
}

pub fn logs_detail(name: &str, lines: &[LogLine], file_hint: &str) -> Native {
    let body = if lines.is_empty() {
        "_No log lines yet._".to_string()
    } else {
        let tail = &lines[lines.len().saturating_sub(200)..];
        fence(&tail.iter().map(LogLine::render).collect::<Vec<_>>().join("\n"))
    };
    let md = format!("# {name}: logs\n\n{body}\n\nFull log: `{file_hint}`");
    Native { node: ViewNode::Detail(DetailView { title: Some(format!("{name}: logs")), blocks: vec![DetailBlock::Markdown(md)], ..Default::default() }), actions: HashMap::new() }
}

pub fn errors_detail(info: &ExtensionInfo, recent: &[LogLine]) -> Native {
    let mut md = format!("# {}: errors\n", info.title);
    match &info.status {
        ExtensionStatus::Invalid { errors } => {
            md.push_str("\nThe extension did not load:\n\n");
            for e in errors {
                md.push_str(&format!("- {}\n", e.replace('\n', " ")));
            }
        }
        ExtensionStatus::Crashed { message } => md.push_str(&format!("\nThe extension was restarted: {message}\n")),
        ExtensionStatus::Failed { message } => md.push_str(&format!("\nThe extension keeps failing and was stopped: {message}\nReload it to try again.\n")),
        _ => md.push_str("\nNo load problems.\n"),
    }
    if !recent.is_empty() {
        md.push_str("\n## Runtime errors\n\n");
        md.push_str(&fence(&recent.iter().map(LogLine::render).collect::<Vec<_>>().join("\n")));
    }
    Native { node: ViewNode::Detail(DetailView { title: Some(format!("{}: errors", info.title)), blocks: vec![DetailBlock::Markdown(md)], ..Default::default() }), actions: HashMap::new() }
}

pub fn info_detail(info: &ExtensionInfo) -> Native {
    let (label, ..) = status_text(&info.status);
    let mut md = format!("# {}\n", info.title);
    if let Some(d) = &info.description {
        md.push_str(&format!("\n{d}\n"));
    }
    if let ExtensionStatus::Invalid { errors } = &info.status {
        md.push_str("\n## Errors\n\n");
        for e in errors {
            md.push_str(&format!("- {}\n", e.replace('\n', " ")));
        }
    }
    let label_item = |title: &str, text: &str| MetaItem::Label { title: title.into(), text: text.into(), icon: None };
    let mut meta = vec![label_item("Id", &info.name), label_item("Version", if info.version.is_empty() { "—" } else { &info.version }), label_item("Status", label)];
    if let Some(a) = &info.author {
        meta.push(label_item("Author", a));
    }
    if let Some(l) = &info.license {
        meta.push(label_item("License", l));
    }
    meta.push(label_item("Source", if info.source == ExtensionSource::Dev { "development folder" } else { "installed" }));
    meta.push(label_item("Folder", &info.dir));
    if !info.isolation.is_empty() {
        meta.push(label_item("Isolation", &info.isolation));
    }
    meta.push(MetaItem::Separator);
    meta.push(MetaItem::TagList { title: "Permissions".into(), tags: if info.permissions.is_empty() { vec![Tag { text: "none".into(), color: Some("gray".into()) }] } else { tags(&info.permissions) } });
    if !info.revoked_permissions.is_empty() {
        meta.push(MetaItem::TagList { title: "Revoked by you".into(), tags: info.revoked_permissions.iter().map(|t| Tag { text: t.clone(), color: Some("red".into()) }).collect() });
    }
    if !info.allowed_hosts.is_empty() {
        meta.push(MetaItem::TagList { title: "Allowed hosts".into(), tags: tags(&info.allowed_hosts) });
    }
    if !info.commands.is_empty() {
        meta.push(MetaItem::TagList { title: "Commands".into(), tags: tags(&info.commands) });
    }
    // One action per permission: take it away, or give it back.
    let mut ids = Ids::new();
    let mut revoke = Vec::new();
    for cap in info.permissions.iter().filter(|p| !p.starts_with("credentials.")) {
        let mut a = ids.action(&format!("Revoke {cap}"), NativeAction::SetPermission { name: info.name.clone(), cap: cap.clone(), revoke: true });
        a.style = ActionStyle::Destructive;
        a.confirm = Some(Confirm { title: format!("Revoke {cap} from {}?", info.title), message: Some("The extension is reloaded without it. You can restore it here later.".into()) });
        revoke.push(a);
    }
    let manage_commands = ids.action("Manage Commands", NativeAction::ShowCommands(info.name.clone()));
    let restore: Vec<ActionSpec> = info.revoked_permissions.iter().map(|cap| ids.action(&format!("Restore {cap}"), NativeAction::SetPermission { name: info.name.clone(), cap: cap.clone(), revoke: false })).collect();
    // Enter runs the first action: it must be harmless, never a revoke.
    let mut sections = vec![ActionSection {
        title: None,
        actions: vec![ids.action("Reload", NativeAction::Reload(info.name.clone())), ids.action("Show Logs", NativeAction::ShowLogs(info.name.clone())), manage_commands],
    }];
    if !restore.is_empty() {
        sections.push(ActionSection { title: Some("Restore".into()), actions: restore });
    }
    if !revoke.is_empty() {
        sections.push(ActionSection { title: Some("Permissions".into()), actions: revoke });
    }
    Native { node: ViewNode::Detail(DetailView { title: Some(info.title.clone()), blocks: vec![DetailBlock::Markdown(md)], metadata: meta, actions: sections, ..Default::default() }), actions: ids.map }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub fn info(name: &str, status: ExtensionStatus, enabled: bool, source: ExtensionSource) -> ExtensionInfo {
        ExtensionInfo {
            name: name.into(),
            title: name.to_uppercase(),
            version: "1.2.3".into(),
            description: Some("desc".into()),
            author: None,
            license: None,
            dir: format!("/x/{name}"),
            source,
            enabled,
            status,
            permissions: vec!["network".into()],
            allowed_hosts: vec!["api.x.com".into()],
            commands: vec!["go".into()],
            isolation: "process, confined".into(),
            revoked_permissions: vec![],
        }
    }

    #[test]
    fn list_shows_status_toggle_wording_and_only_removable_extensions_get_remove() {
        let infos = vec![
            info("on", ExtensionStatus::Loaded, true, ExtensionSource::Installed),
            info("off", ExtensionStatus::Disabled, false, ExtensionSource::Dev),
            info("bad", ExtensionStatus::Invalid { errors: vec!["manifest.lua: x".into()] }, true, ExtensionSource::Installed),
        ];
        let n = extensions_list(&infos, |i| i.source == ExtensionSource::Installed);
        let ViewNode::List(l) = &n.node else { panic!() };
        assert_eq!(l.sections.iter().map(|s| (s.key.as_str(), s.items.len())).collect::<Vec<_>>(), [("running", 1), ("disabled", 1), ("broken", 1)], "grouped by status, which the header filter picks from");
        assert_eq!(l.filter.as_ref().unwrap().options.iter().map(|o| o.value.as_str()).collect::<Vec<_>>(), ["running", "disabled", "broken"]);
        let items: Vec<&ListItem> = l.sections.iter().flat_map(|s| &s.items).collect();
        let titles = |i: usize| -> Vec<String> { items[i].actions.iter().flat_map(|s| s.actions.iter().map(|a| a.title.clone())).collect() };
        assert!(titles(0).contains(&"Disable".to_string()) && titles(0).contains(&"Remove Extension".to_string()));
        assert!(titles(1).contains(&"Enable".to_string()) && !titles(1).contains(&"Remove Extension".to_string()), "dev extensions are not removable from the UI");
        assert!(titles(2).contains(&"Show Errors".to_string()));
        assert_eq!(items[0].accessories.last().unwrap().tag.as_ref().unwrap().text, "Running");
        assert_eq!(items[2].accessories.last().unwrap().tag.as_ref().unwrap().color.as_deref(), Some("red"));
        let remove = items[0].actions.iter().flat_map(|s| &s.actions).find(|a| a.title == "Remove Extension").unwrap();
        assert!(remove.confirm.is_some() && remove.style == ActionStyle::Destructive);
        // every action id is mapped to something the core can execute
        let all: Vec<u64> = items.iter().flat_map(|i| i.actions.iter().flat_map(|s| s.actions.iter().map(|a| a.id))).collect();
        assert!(all.iter().all(|id| n.actions.contains_key(id)) && all.len() == n.actions.len());
        assert_eq!(n.actions[&items[1].actions[0].actions[1].id], NativeAction::Toggle { name: "off".into(), enable: true });
    }

    fn sample_history() -> crate::shell::History {
        use crate::shell::{Entry, History};
        let e = |c: &str, at| Entry { command: c.into(), at };
        History { shell: "Zsh".into(), entries: vec![e("git status", Some(1000 - 120)), e("cargo test", None), e("git stash", Some(1000 - 3 * 86_400))], utc_offset: -3 * 3600 }
    }

    #[test]
    fn shell_screen_lists_the_matching_history_under_the_shell_name_and_count_with_how_long_ago() {
        let history = sample_history();
        let n = shell_screen(&history, "", 1000, false);
        let ViewNode::List(l) = &n.node else { panic!() };
        assert!(!l.filtering && !l.is_showing_detail);
        assert_eq!(l.sections[0].title.as_deref(), Some("Zsh 3"));
        let items = &l.sections[0].items;
        assert_eq!(items.iter().map(|i| i.title.as_str()).collect::<Vec<_>>(), ["git status", "cargo test", "git stash"], "history as given, no run row");
        let ago = |i: &ListItem| i.accessories.first().and_then(|a| a.text.clone());
        assert_eq!((ago(&items[0]), ago(&items[1]), ago(&items[2])), (Some("2 min ago".into()), None, Some("3 d ago".into())));
        assert!(items.iter().all(|i| i.detail.is_none()), "no detail is built while it is hidden");

        let n = shell_screen(&history, "git st", 1000, false);
        let ViewNode::List(l) = &n.node else { panic!() };
        assert_eq!(l.sections[0].title.as_deref(), Some("Zsh 2"), "the count follows the search");
        assert_eq!(l.sections[0].items.iter().map(|i| i.title.as_str()).collect::<Vec<_>>(), ["git status", "git stash"]);
        let acts = &l.sections[0].items[0].actions[0].actions;
        assert_eq!(acts.iter().map(|a| a.title.as_str()).collect::<Vec<_>>(), ["Run Command", "Run in Background", "Copy Command"]);
        assert_eq!(n.actions[&acts[0].id], NativeAction::ExecShell("git status".into()));
        assert_eq!(n.actions[&acts[1].id], NativeAction::RunShell("git status".into()));
        assert_eq!(n.actions[&acts[2].id], NativeAction::CopyAndClose("git status".into()));

        let ViewNode::List(l) = &shell_screen(&crate::shell::History::default(), "", 1000, false).node else { panic!() };
        assert_eq!(l.sections[0].title, None, "no header before the history is read");
    }

    #[test]
    fn shell_screen_detail_shows_the_command_when_it_ran_its_cli_and_the_shell_and_has_a_toggle() {
        let history = sample_history();
        let n = shell_screen(&history, "", 1_719_664_199 + 120, true);
        let ViewNode::List(l) = &n.node else { panic!() };
        assert!(l.is_showing_detail);
        let toggle = &l.actions[0].actions[0];
        assert_eq!((toggle.title.as_str(), toggle.shortcut.as_ref().map(|s| s.pretty()).as_deref()), ("Hide Detail", Some("Ctrl+D")));
        assert_eq!(n.actions[&toggle.id], NativeAction::ToggleShellDetail);
        let off = shell_screen(&history, "", 0, false);
        let ViewNode::List(l) = &off.node else { panic!() };
        assert_eq!(l.actions[0].actions[0].title, "Show Detail");

        let items = &l.sections[0].items;
        assert!(items[0].detail.is_none());
        let ViewNode::List(l) = &n.node else { panic!() };
        let timed = l.sections[0].items[0].detail.as_ref().unwrap();
        assert_eq!(timed.blocks, [DetailBlock::Markdown("```\ngit status\n```".into())]);
        assert_eq!(
            timed.metadata,
            [
                MetaItem::Label { title: "Time".into(), text: crate::shell::local_time(1000 - 120, -3 * 3600), icon: None },
                MetaItem::TagList { title: "CLI".into(), tags: vec![Tag { text: "git".into(), color: None }] },
                MetaItem::Label { title: "Shell".into(), text: "Zsh".into(), icon: Some(icon("terminal", "gray")) },
            ]
        );
        let untimed = l.sections[0].items[1].detail.as_ref().unwrap();
        assert_eq!(untimed.metadata.len(), 2, "no Time when the shell did not record one");
    }

    #[test]
    fn the_cli_is_the_first_word_past_variable_assignments() {
        assert_eq!(cli_of("git status"), "git");
        assert_eq!(cli_of("FOO=1 BAR=x cargo test"), "cargo");
        assert_eq!(cli_of("sudo pacman -Syu"), "sudo");
        assert_eq!(cli_of("a=b"), "a=b", "only assignments: show it as is");
        assert_eq!(cli_of("./run.sh --x=1"), "./run.sh");
        assert_eq!(cli_of(""), "");
    }

    #[test]
    fn shell_exec_screen_offers_to_execute_what_is_typed() {
        let ViewNode::List(l) = &shell_exec_screen("  ").node else { panic!() };
        assert!(!l.filtering && l.sections[0].items.is_empty(), "nothing typed, nothing to run");
        let n = shell_exec_screen(" ps aux | grep flux ");
        let ViewNode::List(l) = &n.node else { panic!() };
        let item = &l.sections[0].items[0];
        assert_eq!(item.title, "Execute \u{201c}ps aux | grep flux\u{201d}");
        assert_eq!(n.actions[&item.actions[0].actions[0].id], NativeAction::ExecShell("ps aux | grep flux".into()));
        assert_eq!(n.actions[&item.actions[0].actions[1].id], NativeAction::RunShell("ps aux | grep flux".into()), "Ctrl+Enter starts it detached");
        assert_eq!(n.actions[&item.actions[0].actions[2].id], NativeAction::CopyAndClose("ps aux | grep flux".into()));
    }

    #[test]
    fn shell_output_shows_the_command_and_what_it_printed_and_how_it_ended() {
        let out = |text: &str, code, timed_out, truncated| ShellOutput { text: text.into(), code, timed_out, truncated };
        let md = |n: &Native| match &n.node {
            ViewNode::Detail(d) => match &d.blocks[0] {
                DetailBlock::Markdown(m) => m.clone(),
                _ => panic!(),
            },
            _ => panic!(),
        };
        let running = shell_output("sleep 1", None);
        let ViewNode::Detail(d) = &running.node else { panic!() };
        assert!(d.is_loading && d.actions.is_empty());
        assert_eq!(md(&running), "```\n$ sleep 1\n```");

        let done = shell_output("echo hi", Some(&out("hi", Some(0), false, false)));
        let ViewNode::Detail(d) = &done.node else { panic!() };
        assert!(!d.is_loading);
        assert_eq!(md(&done), "```\n$ echo hi\nhi\n```");
        let titles: Vec<_> = d.actions.iter().flat_map(|s| s.actions.iter().map(|a| a.title.as_str())).collect();
        assert_eq!(titles, ["Copy to Clipboard", "Copy Command", "Run Again", "Run in Background"]);
        assert_eq!(done.actions[&d.actions[0].actions[0].id], NativeAction::CopyAndClose("hi".into()));
        assert_eq!(done.actions[&d.actions[1].actions[0].id], NativeAction::RerunShell("echo hi".into()));

        assert!(md(&shell_output("false", Some(&out("", Some(1), false, false)))).ends_with("_Exit code 1_"));
        assert!(md(&shell_output("true", Some(&out("", Some(0), false, false)))).ends_with("_No output._"));
        assert!(md(&shell_output("sleep 99", Some(&out("", None, true, false)))).contains("still running after 30 seconds"));
        assert!(md(&shell_output("yes", Some(&out("y", Some(0), false, true)))).contains("The output was cut"));
        let ViewNode::Detail(d) = &shell_output("x", Some(&out("", Some(0), false, false))).node else { panic!() };
        assert_eq!(d.actions[0].actions[0].title, "Copy Command", "nothing to copy as output when it printed nothing");
    }

    #[test]
    fn emoji_grid_groups_emojis_and_copies_glyph_and_shortcode() {
        let n = emoji_grid();
        let ViewNode::Grid(g) = &n.node else { panic!() };
        assert_eq!(g.sections.len(), 9);
        let smile = g.items().find(|i| i.key == "😄").expect("smile is listed");
        assert_eq!(smile.title.as_deref(), Some("grinning face with smiling eyes"));
        assert_eq!(n.actions[&smile.actions[0].actions[0].id], NativeAction::CopyAndClose("😄".into()));
        assert_eq!(n.actions[&smile.actions[0].actions[1].id], NativeAction::CopyAndClose(":smile:".into()));
        assert!(g.items().all(|i| i.key != "👍🏽"), "skin tone variants are not listed");
        let mut keys: Vec<_> = g.items().map(|i| i.key.clone()).collect();
        keys.sort();
        keys.dedup();
        assert_eq!(keys.len(), g.items().count(), "keys are unique");
    }

    #[test]
    fn detail_screens_describe_the_extension() {
        let i = info("x", ExtensionStatus::Invalid { errors: vec!["manifest.lua: bad".into()] }, true, ExtensionSource::Dev);
        let ViewNode::Detail(d) = info_detail(&i).node else { panic!() };
        assert!(matches!(&d.blocks[0], DetailBlock::Markdown(m) if m.contains("manifest.lua: bad")));
        assert!(d.metadata.iter().any(|m| matches!(m, MetaItem::TagList { title, tags } if title == "Permissions" && tags[0].text == "network")));
        assert!(d.metadata.iter().any(|m| matches!(m, MetaItem::TagList { title, .. } if title == "Allowed hosts")));

        let lines = vec![LogLine { ts_ms: 0, level: flux_api::LogLevel::Error, message: "boom ``` fence".into() }];
        let ViewNode::Detail(l) = logs_detail("x", &lines, "/logs/x.log").node else { panic!() };
        let DetailBlock::Markdown(md) = &l.blocks[0] else { panic!() };
        assert!(md.contains("1970-01-01T00:00:00Z ERROR boom ''' fence") && md.matches("```").count() == 2, "{md}");
        let ViewNode::Detail(e) = errors_detail(&i, &lines).node else { panic!() };
        let DetailBlock::Markdown(md) = &e.blocks[0] else { panic!() };
        assert!(md.contains("did not load") && md.contains("Runtime errors"));
    }

    fn clip(id: i64, kind: ClipKind, content: &str, info: &str) -> ClipEntry {
        ClipEntry { id, kind, content: content.into(), hash: format!("h{id}"), info: info.into(), app: "firefox".into(), times: 2, first_at: 1_000_000_000, used_at: 1_000_000_000 + 120_000_000 }
    }

    #[test]
    fn clipboard_screen_lists_entries_with_their_icons_and_actions() {
        let entries = [clip(1, ClipKind::Text, "hello", ""), clip(2, ClipKind::Link, "https://a.org", ""), clip(3, ClipKind::Color, "#ff6363", ""), clip(4, ClipKind::Image, "/c/1.png", "4\u{d7}4"), clip(5, ClipKind::Email, "me@a.org", "")];
        let n = clipboard_screen(&entries, "", 1_000_000_000 + 300_000_000, 0, false);
        let ViewNode::List(l) = &n.node else { panic!() };
        let f = l.filter.as_ref().expect("clipboard has a type filter");
        let groups: Vec<_> = l.items().filter_map(|i| i.group.as_deref()).collect();
        assert!(groups.iter().all(|g| f.options.iter().any(|o| o.value == *g)), "every entry's kind is a filter option: {groups:?}");
        assert!(!l.filtering && !l.is_showing_detail);
        assert_eq!(l.sections[0].title.as_deref(), Some("Most recent"));
        let items = &l.sections[0].items;
        assert_eq!(items.iter().map(|i| i.title.as_str()).collect::<Vec<_>>(), ["hello", "https://a.org", "#FF6363", "Image (4\u{d7}4)", "me@a.org"]);
        assert_eq!(items[0].accessories[0].text.as_deref(), Some("3 min ago"), "how long ago while there is no detail");
        assert_eq!(items[2].icon.as_ref().unwrap().tint.as_deref(), Some("#FF6363"), "a colour is its own icon");
        assert!(matches!(items[3].icon.as_ref().unwrap().kind, IconKind::Image(_)), "an image is its own thumbnail");
        assert!(items.iter().all(|i| i.detail.is_none()));
        let acts: Vec<_> = items[0].actions.iter().flat_map(|s| s.actions.iter()).collect();
        assert_eq!(acts.iter().map(|a| a.title.as_str()).collect::<Vec<_>>(), ["Copy to Clipboard", "Delete Entry", "Clear History"]);
        assert_eq!(n.actions[&acts[0].id], NativeAction::CopyClip { kind: ClipKind::Text, content: "hello".into() });
        assert_eq!(n.actions[&acts[1].id], NativeAction::DeleteClip(1));
        assert_eq!(n.actions[&acts[2].id], NativeAction::ClearClipboard);
        assert_eq!((acts[2].style, acts[2].confirm.is_some()), (ActionStyle::Destructive, true));
        let link: Vec<_> = items[1].actions.iter().flat_map(|s| s.actions.iter()).collect();
        assert_eq!(link.iter().map(|a| a.title.as_str()).collect::<Vec<_>>(), ["Copy to Clipboard", "Open Link", "Delete Entry", "Clear History"], "only links can be opened");
        assert_eq!(link[1].shortcut.as_ref().map(|s| s.pretty()).as_deref(), Some("Ctrl+O"));
        assert_eq!(n.actions[&link[1].id], NativeAction::OpenLink("https://a.org".into()));
        assert!(matches!(&items[2].icon.as_ref().unwrap().kind, IconKind::Text(t) if t.is_empty()), "a colour is a swatch: no glyph, just the tint");
        let mail: Vec<_> = items[4].actions.iter().flat_map(|s| s.actions.iter()).collect();
        assert_eq!((mail[1].title.as_str(), mail[1].shortcut.as_ref().map(|s| s.pretty()).as_deref()), ("Send Email", Some("Ctrl+O")));
        assert_eq!(n.actions[&mail[1].id], NativeAction::OpenLink("mailto:me@a.org".into()));
        assert_eq!(items[4].icon, Some(icon("at", "orange")));

        let ViewNode::List(l) = &clipboard_screen(&entries, "https", 0, 0, false).node else { panic!() };
        assert_eq!(l.sections[0].items.iter().map(|i| i.key.as_str()).collect::<Vec<_>>(), ["clip:2"]);
    }

    #[test]
    fn clipboard_detail_previews_the_entry_and_says_where_and_when_it_was_copied() {
        let entries = [clip(1, ClipKind::Text, "hello", ""), clip(2, ClipKind::Color, "#fa0", ""), clip(3, ClipKind::Image, "/c/1.png", "4\u{d7}4"), clip(4, ClipKind::Files, "file:///h/a%20b.png", "")];
        let n = clipboard_screen(&entries, "", 0, -3 * 3600, true);
        let ViewNode::List(l) = &n.node else { panic!() };
        assert!(l.is_showing_detail);
        let toggle = &l.actions[0].actions[0];
        assert_eq!((toggle.title.as_str(), n.actions[&toggle.id].clone()), ("Hide Detail", NativeAction::ToggleClipboardDetail));
        let d = |i: usize| l.sections[0].items[i].detail.as_ref().unwrap();
        let label = |i: usize, title: &str| d(i).metadata.iter().find_map(|m| match m { MetaItem::Label { title: t, text, .. } if t == title => Some(text.clone()), _ => None });
        assert_eq!(d(0).blocks, [DetailBlock::Markdown("```\nhello\n```".into())]);
        assert_eq!(d(1).blocks, [DetailBlock::Swatch { color: "#FFAA00".into(), label: Some("#FFAA00".into()) }]);
        assert!(matches!(&d(2).blocks[..], [DetailBlock::Image(Image { source: ImageSource::Path(p), .. })] if p == "/c/1.png"));
        assert_eq!(label(0, "Application").as_deref(), Some("firefox"));
        assert_eq!((label(0, "Content type").as_deref(), label(0, "Times copied").as_deref()), (Some("Text"), Some("2")));
        assert_eq!(label(0, "First copied"), Some(crate::shell::local_time(1000, -3 * 3600)));
        assert_eq!(label(0, "Last copied"), Some(crate::shell::local_time(1120, -3 * 3600)));
        assert_eq!(label(2, "Dimensions").as_deref(), Some("4\u{d7}4"));
        assert_eq!((label(3, "Name").as_deref(), label(3, "Path").as_deref(), label(3, "Type").as_deref()), (Some("a b.png"), Some("/h/a b.png"), Some("PNG image")));
    }
}
