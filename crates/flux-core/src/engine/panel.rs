//! The action panel (Ctrl+K) and the header filter menu (Ctrl+F).

use crate::*;

/// The command line that opens a launcher item from outside (a compositor key binding, a script).
pub(crate) fn deeplink(command_id: &str) -> String {
    format!("flux run {command_id}")
}

impl Core {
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
    pub(crate) fn drop_stale_filter(&mut self) {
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
        std::iter::once((f.all_label.clone(), cur.is_none())).chain(f.options.iter().map(|o| (o.title.clone(), cur == Some(o.value.as_str())))).collect()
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
        if let Screen::View { view_id, node, .. } = self.screen()
            && node.events().is_some_and(|e| e.filter_change)
        {
            let view_id = *view_id;
            self.runtime.send(RuntimeRequest::FilterChanged { view_id, value });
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
            Screen::Root => self.root_panel(),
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
                    icon: Some(Icon::from_str("check")),
                    target: PanelTarget::SubmitForm,
                });
                Some(m)
            }
            Screen::View { .. } => {
                let pinned = self.selected_pinned();
                self.selected_sections()
                    .map(|(view_id, s)| ActionPanelModel::from_sections(view_id, &s))
                    .map(|mut m| {
                        if let Some(pinned) = pinned {
                            m.push(PanelEntry {
                                section: None,
                                title: if pinned { "Unpin" } else { "Pin" }.into(),
                                description: None,
                                shortcut: Shortcut::parse("ctrl+shift+p").ok(),
                                style: ActionStyle::Default,
                                confirm: None,
                                icon: Some(Icon::from_str(if pinned { "pin-off" } else { "pin" })),
                                target: PanelTarget::TogglePin,
                            });
                        }
                        m
                    })
                    .filter(|m| !m.is_empty())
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

    /// The Action Panel of the selected root row.
    pub(crate) fn root_panel(&self) -> Option<ActionPanelModel> {
        let cmd = self.root_results.get(self.selected())?;
        let entry = |section: Option<&str>, title: &str, d: Option<&str>, sc: Option<Shortcut>, icon: Option<&str>, target| PanelEntry {
            section: section.map(String::from),
            title: title.into(),
            description: d.map(String::from),
            shortcut: sc,
            style: ActionStyle::Default,
            confirm: None,
            icon: icon.map(Icon::from_str),
            target,
        };
        if let (CALC_RESULT, Some((expr, result))) = (cmd.id.as_str(), &self.calc_row) {
            return Some(ActionPanelModel::new(vec![
                entry(None, "Copy Result", None, Some(Shortcut::new("enter")), None, PanelTarget::CopyAndClose(result.clone())),
                entry(None, "Copy Expression", None, None, None, PanelTarget::CopyAndClose(expr.clone())),
                entry(None, "Copy Expression and Result", None, None, None, PanelTarget::CopyAndClose(format!("{expr} = {result}"))),
            ]));
        }
        if let (SHELL_RUN, Some(command)) = (cmd.id.as_str(), self.typed_shell_command()) {
            return Some(ActionPanelModel::new(vec![
                entry(None, "Run and Show Output", None, Some(Shortcut::new("enter")), None, PanelTarget::RunCommand(SHELL_RUN.into())),
                entry(None, "Run in Background", None, Some(Shortcut::new("enter").ctrl()), None, PanelTarget::RunShell(command.clone())),
                entry(None, "Copy Command", None, None, None, PanelTarget::CopyAndClose(command)),
            ]));
        }
        if self.is_fallback_row(self.selected()) {
            // not a result: nothing about it is a favorite, an alias or a deeplink
            return Some(ActionPanelModel::new(vec![
                entry(None, "Run", Some(&cmd.title), Some(Shortcut::new("enter")), None, PanelTarget::RunCommand(cmd.id.clone())),
                entry(None, "Manage Fallback Commands", None, None, Some("list-ordered"), PanelTarget::ManageFallbacks),
            ]));
        }
        let app = self.app(&cmd.id);
        let mut entries = vec![match app {
            Some(a) => entry(None, "Open", Some(&cmd.title), Some(Shortcut::new("enter")), None, PanelTarget::LaunchApp { app_id: a.id.clone(), action: None }),
            None => entry(None, "Run", Some(&cmd.title), Some(Shortcut::new("enter")), None, PanelTarget::RunCommand(cmd.id.clone())),
        }];
        if let Some(a) = app {
            for (i, act) in a.actions.iter().enumerate() {
                entries.push(entry(None, &act.name, None, None, None, PanelTarget::LaunchApp { app_id: a.id.clone(), action: Some(i) }));
            }
        }
        if let Some(file) = snippets::file_of(&cmd.id) {
            // Enter pastes (the first entry, "Run"); these say what else there is
            entries[0].title = "Paste".into();
            entries.push(entry(None, "Copy to Clipboard", None, Some(Shortcut::new("enter").ctrl()), Some("copy"), PanelTarget::CopySnippet(file.into())));
            entries.push(entry(None, "Edit Snippet", None, Shortcut::parse("ctrl+e").ok(), Some("pencil"), PanelTarget::EditSnippet(file.into())));
        }
        if let Some(id) = custom_commands::id_of(&cmd.id) {
            entries.push(entry(None, "Edit Custom Command", None, Shortcut::parse("ctrl+e").ok(), Some("pencil"), PanelTarget::EditCustomCommand(id)));
        }
        if let Some(ext) = &cmd.extension {
            let prefs = format!("{ext}:__preferences");
            if cmd.id != prefs && self.extension_commands.iter().any(|c| c.id == prefs) {
                entries.push(entry(None, "Configure Extension", Some(ext), None, None, PanelTarget::RunCommand(prefs)));
            }
        }
        // Favorites, alias and deeplink: anything the root lists for good (not a row made from what is typed)
        let favorites = self.db.pins(ROOT_FAVORITES);
        let section = Some("Launcher Item");
        match favorites.iter().position(|id| id == &cmd.id) {
            Some(at) => {
                entries.push(entry(section, "Remove from Favorites", None, Shortcut::parse("ctrl+shift+p").ok(), Some("star-off"), PanelTarget::ToggleFavorite(cmd.id.clone())));
                if at > 0 {
                    entries.push(entry(
                        section,
                        "Move Up in Favorites",
                        None,
                        Shortcut::parse("ctrl+shift+up").ok(),
                        Some("arrow-up"),
                        PanelTarget::MoveFavorite(cmd.id.clone(), -1),
                    ));
                }
                if at + 1 < favorites.len() {
                    entries.push(entry(
                        section,
                        "Move Down in Favorites",
                        None,
                        Shortcut::parse("ctrl+shift+down").ok(),
                        Some("arrow-down"),
                        PanelTarget::MoveFavorite(cmd.id.clone(), 1),
                    ));
                }
            }
            None => entries.push(entry(section, "Add to Favorites", None, Shortcut::parse("ctrl+shift+p").ok(), Some("star"), PanelTarget::ToggleFavorite(cmd.id.clone()))),
        }
        // a quicklink has its keyword instead, edited in its own form
        if quicklinks::id_of(&cmd.id).is_none() {
            match self.aliases.get(&cmd.id) {
                Some(alias) => {
                    entries.push(entry(section, "Edit Alias", Some(alias), None, Some("pencil"), PanelTarget::EditAlias(cmd.id.clone())));
                    entries.push(entry(section, "Remove Alias", Some(alias), None, Some("x"), PanelTarget::RemoveAlias(cmd.id.clone())));
                }
                None => entries.push(entry(section, "Set Alias", None, None, Some("tag"), PanelTarget::EditAlias(cmd.id.clone()))),
            }
        }
        entries.push(entry(section, "Copy Deeplink", Some("flux run \u{2026}"), None, Some("link"), PanelTarget::CopyAndClose(deeplink(&cmd.id))));
        // Applications and the Settings / Calculator History screens only list their own actions.
        if app.is_none()
            && cmd.id != BUILTIN_SETTINGS
            && cmd.id != BUILTIN_CALCULATOR
            && cmd.id != BUILTIN_EMOJIS
            && cmd.id != BUILTIN_SHELL
            && cmd.id != BUILTIN_SHELL_EXEC
            && cmd.id != BUILTIN_CLIPBOARD
        {
            entries.push(entry(Some("Launcher"), "Manage Extensions", None, None, None, PanelTarget::ManageExtensions));
            entries.push(entry(Some("Launcher"), "Reload Extensions", None, None, None, PanelTarget::Reload));
            entries.push(entry(Some("Launcher"), "Quit Flux", None, None, None, PanelTarget::Quit));
        }
        Some(ActionPanelModel::new(entries))
    }

    /// Executes the panel's selected entry and closes the panel.
    pub fn run_panel_selected(&mut self) -> Vec<Effect> {
        let Some(entry) = self.panel.as_ref().and_then(|p| p.current()).cloned() else { return vec![] };
        let effects = self.run_panel_entry(entry);
        self.finish(effects)
    }

    /// Runs one Action Panel entry (picked in the panel or by its shortcut) and closes the panel.
    pub(crate) fn run_panel_entry(&mut self, entry: PanelEntry) -> Vec<Effect> {
        self.panel = None;
        self.filter_menu = None;
        match entry.target {
            PanelTarget::Runtime { view_id, action_id } => match entry.confirm {
                Some(c) => {
                    self.confirm =
                        Some(Confirmation { title: c.title, message: c.message, destructive: entry.style == ActionStyle::Destructive, view_id, action_id, command: None });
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
            PanelTarget::RunShell(command) => vec![Effect::RunShell(command), Effect::Hide],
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
            PanelTarget::ToggleFavorite(id) => {
                let favorite = self.db.pins(ROOT_FAVORITES).contains(&id);
                self.db.set_pinned(ROOT_FAVORITES, &id, !favorite);
                self.refresh_root_keeping(&id);
                vec![]
            }
            PanelTarget::MoveFavorite(id, delta) => {
                self.db.move_pin(ROOT_FAVORITES, &id, delta);
                self.refresh_root_keeping(&id);
                vec![]
            }
            PanelTarget::EditAlias(id) => {
                self.open_alias_form(&id);
                vec![]
            }
            PanelTarget::CopySnippet(file) => match self.snippet(&file) {
                Some(s) => {
                    self.record_use(&s.command_id());
                    self.use_snippet(&s, false)
                }
                None => vec![],
            },
            PanelTarget::EditSnippet(file) => {
                if let Some(s) = self.snippet(&file) {
                    self.open_snippet_form(Some(&s));
                }
                vec![]
            }
            PanelTarget::EditCustomCommand(id) => {
                if let Some(cmd) = self.custom_command(id) {
                    self.open_custom_form(Some(&cmd));
                }
                vec![]
            }
            PanelTarget::ManageFallbacks => {
                self.open_fallbacks();
                vec![]
            }
            PanelTarget::RemoveAlias(id) => {
                self.set_alias(&id, "");
                vec![]
            }
        }
    }

    /// Rebuilds the root and keeps `id` selected (a favorite that moved, or left the Favorites section).
    fn refresh_root_keeping(&mut self, id: &str) {
        self.nav_mut().top_mut().selected_key = Some(id.to_string());
        self.refresh_root();
        self.bump();
    }

    // --------------------------------------------------------------- forms
}
