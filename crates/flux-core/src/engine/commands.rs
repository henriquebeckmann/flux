//! Running commands and actions: launching, activating the selection, shortcuts, confirmations and going back.

use crate::*;

impl Core {
    pub(crate) fn notify_closed(&mut self, closed: Closed) {
        match closed {
            Closed::View(view_id) => {
                self.native.remove(&view_id);
                if self.manage_view == Some(view_id) {
                    self.manage_view = None;
                }
                if self.fallbacks_view == Some(view_id) {
                    self.fallbacks_view = None;
                }
                if self.custom_view == Some(view_id) {
                    self.custom_view = None;
                }
                if self.snippets_view == Some(view_id) {
                    self.snippets_view = None;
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
    /// `flux run <id> [--text …]`: goes back to a clean root and runs the command. `text` goes into the search of the
    /// screen it opens (once the screen is there), or into a quicklink's `{query}`; a command with no screen ignores it.
    pub fn open_command(&mut self, id: &str, text: Option<&str>) -> Vec<Effect> {
        if !self.extensions_ready && !self.commands().iter().any(|c| c.id == id) {
            self.pending_run = Some((id.to_string(), text.map(String::from)));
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
        self.pending_query = None;
        let text = text.filter(|t| !t.is_empty());
        if let Some((link, text)) = quicklinks::id_of(id).and_then(|q| self.quicklinks.iter().find(|l| l.id == q).cloned()).zip(text) {
            self.record_use(id);
            let effects = self.open_quicklink(&link, text);
            return self.finish(effects);
        }
        if let Some((cmd, text)) = custom_commands::id_of(id).and_then(|c| self.custom_command(c)).zip(text) {
            // the text is the first argument
            self.record_use(id);
            let effects = self.run_custom(&cmd, vec![text.to_string()]);
            return self.finish(effects);
        }
        let effects = self.run_command(id);
        if let Some(text) = text {
            match self.screen() {
                Screen::Loading { .. } => self.pending_query = Some(text.to_string()),
                Screen::View { .. } => self.set_query(text),
                Screen::Root => {}
            }
        }
        effects
    }

    pub fn run_command(&mut self, id: &str) -> Vec<Effect> {
        self.start_command(id, true)
    }

    /// Runs a command; `ask` lets its manifest's `confirm` stop it first (the popup runs it again with `ask` off).
    fn start_command(&mut self, id: &str, ask: bool) -> Vec<Effect> {
        self.pending_query = None; // meant for the command `flux run` started, not this one
        if id == CALC_RESULT {
            let Some((_, result)) = self.calc_row.clone() else { return vec![] };
            self.panel = None;
            self.filter_menu = None;
            return self.finish(vec![Effect::CopyText(result), Effect::Hide]);
        }
        if let Some(fallback) = self.fallbacks().into_iter().find(|f| f.id == id && f.id.starts_with(fallbacks::PREFIX)) {
            // a built-in fallback: the typed text goes into the screen it opens, or to the shell
            let typed = self.query().trim().to_string();
            if typed.is_empty() {
                return vec![];
            }
            self.record_search(&typed);
            if let Some(screen) = fallback.screen() {
                return self.open_command(screen, Some(&typed));
            }
            self.panel = None;
            self.filter_menu = None;
            let view = self.push_native("Output", manage::shell_output(&typed, &[], None));
            return self.finish(vec![Effect::ExecShell { view, command: typed, args: vec![] }]);
        }
        if id == SHELL_RUN {
            // what is typed, run like Execute Shell Command does: the output on its own screen
            let Some(command) = self.typed_shell_command() else { return vec![] };
            self.panel = None;
            self.filter_menu = None;
            let view = self.push_native("Output", manage::shell_output(&command, &[], None));
            return self.finish(vec![Effect::ExecShell { view, command, args: vec![] }]);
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
        if let Some(s) = snippets::file_of(id).and_then(|f| self.snippet(f)) {
            let effects = self.use_snippet(&s, true);
            return self.finish(effects);
        }
        if let Some(cmd) = custom_commands::id_of(id).and_then(|i| self.custom_command(i)) {
            let values = self.typed_custom_argument(&cmd).into_iter().collect();
            let effects = self.run_custom(&cmd, values);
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
            BUILTIN_SNIPPETS => {
                self.open_snippets();
                vec![]
            }
            BUILTIN_SNIPPET_CREATE => {
                self.open_snippet_form(None);
                vec![]
            }
            BUILTIN_CUSTOM_COMMANDS => {
                self.open_custom_commands();
                vec![]
            }
            BUILTIN_CUSTOM_COMMAND_CREATE => {
                self.open_custom_form(None);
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
                let id = self.push_native(
                    "Settings",
                    manage::settings_list(self.history_enabled, self.error_sound, self.root_subtitles, self.clip_limit, self.launcher_size, self.reset_after),
                );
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
        if matches!(self.screen(), Screen::Root) {
            // Ctrl+Enter on the shell row: run it detached and close, without waiting for the output
            let on_shell_row = self.root_results.get(self.selected()).is_some_and(|c| c.id == SHELL_RUN);
            if let Some(command) = self.typed_shell_command().filter(|_| on_shell_row && input.ctrl && input.key == "enter") {
                self.record_search(&command);
                self.pending.extend([Effect::RunShell(command), Effect::Hide]);
                return true;
            }
            // the other shortcuts of the selected row's Action Panel (favorites…) work without opening it
            let Some(entry) = self.root_panel().and_then(|p| p.entries().iter().find(|e| e.shortcut.as_ref().is_some_and(|s| s.matches(input))).cloned()) else { return false };
            let effects = self.run_panel_entry(entry);
            self.pending.extend(effects);
            return true;
        }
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

    pub(crate) fn invoke(&mut self, view_id: u64, action_id: u64) -> Vec<Effect> {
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
}
