//! Screens built by the core itself (Manage Extensions, Settings, histories, Quicklinks…): opening and refreshing them.

use crate::*;

impl Core {
    pub(crate) fn push_native(&mut self, title: &str, native: manage::Native) -> u64 {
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

    pub(crate) fn can_remove(&self, i: &ExtensionInfo) -> bool {
        self.manager.is_some() && i.source == ExtensionSource::Installed
    }

    pub(crate) fn open_manage_extensions(&mut self) {
        let n = manage::extensions_list(&self.infos, |i| self.can_remove(i));
        let id = self.push_native("Manage Extensions", n);
        self.manage_view = Some(id);
    }

    /// The list of extensions changed while "Manage Extensions" is open: patch it in place.
    pub(crate) fn refresh_manage_extensions(&mut self) {
        let Some(id) = self.manage_view else { return };
        let fresh = manage::extensions_list(&self.infos, |i| self.can_remove(i));
        self.replace_native(id, fresh);
    }

    pub(crate) fn open_calc_history(&mut self) {
        self.flush_calc();
        let n = self.calc_history_screen();
        let id = self.push_native("Calculator History", n);
        self.calc_view = Some(id);
    }

    fn calc_history_screen(&self) -> manage::Native {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_micros() as i64).unwrap_or(0);
        manage::calculator_history(&self.db.calc_history(db::CALC_HISTORY_LIMIT), now)
    }

    pub(crate) fn refresh_calc_history(&mut self) {
        let Some(id) = self.calc_view else { return };
        let fresh = self.calc_history_screen();
        self.replace_native(id, fresh);
    }

    /// Swaps the content of the open native screen `id` for `fresh`, patching the view in place.
    pub(crate) fn replace_native(&mut self, id: u64, fresh: manage::Native) {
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

    pub(crate) fn refresh_settings(&mut self) {
        let Some(id) = self.settings_view else { return };
        let fresh = manage::settings_list(self.history_enabled, self.error_sound, self.root_subtitles, self.clip_limit, self.launcher_size, self.reset_after);
        self.replace_native(id, fresh);
    }

    pub(crate) fn open_commands(&mut self, ext: &str) {
        let n = self.commands_screen(ext);
        let id = self.push_native("Commands", n);
        self.commands_view = Some((id, ext.to_string()));
    }

    pub(crate) fn commands_screen(&self, ext: &str) -> manage::Native {
        let cmds: Vec<CommandInfo> = self.extension_commands.iter().filter(|c| c.extension.as_deref() == Some(ext)).cloned().collect();
        let title = self.infos.iter().find(|i| i.name == ext).map(|i| i.title.clone()).unwrap_or_else(|| ext.to_string());
        manage::commands_list(&title, ext, &cmds, &self.command_overrides)
    }

    pub(crate) fn open_applications(&mut self) {
        let n = manage::applications_list(&self.apps, &self.hidden_apps);
        let id = self.push_native("Applications", n);
        self.apps_view = Some(id);
    }

    pub(crate) fn open_fallbacks(&mut self) {
        let id = self.push_native("Fallback Commands", manage::fallbacks_list(&self.fallbacks()));
        self.fallbacks_view = Some(id);
    }

    /// Stores the fallbacks' new order or switches and shows them.
    pub(crate) fn save_fallbacks(&mut self, list: Vec<fallbacks::Fallback>) {
        self.db.set_setting(SETTING_FALLBACKS, &fallbacks::encode(&list));
        if let Some(id) = self.fallbacks_view {
            self.replace_native(id, manage::fallbacks_list(&list));
        }
        self.refresh_root();
    }

    /// The applications or the hidden set changed while Settings > Applications is open: patch it in place.
    pub(crate) fn refresh_applications(&mut self) {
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
    pub(crate) fn refresh_shell_view(&mut self) {
        let Some(id) = self.shell_view else { return };
        let Some(query) = self.nav.entry_for_view(id).map(|e| e.query.clone()) else { return };
        let fresh = manage::shell_screen(&self.shell_history, &query, now_secs(), self.shell_detail);
        self.replace_native(id, fresh);
    }

    pub(crate) fn clipboard_screen(&self, query: &str) -> manage::Native {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_micros() as i64).unwrap_or(0);
        manage::clipboard_screen(&self.db.clip_history(self.clip_limit), query, now, self.utc_offset, self.clip_detail)
    }

    /// Rebuild the Clipboard History screen for the current search and patch it in place.
    pub(crate) fn refresh_clip_view(&mut self) {
        let Some(id) = self.clip_view else { return };
        let Some(query) = self.nav.entry_for_view(id).map(|e| e.query.clone()) else { return };
        let fresh = self.clipboard_screen(&query);
        self.replace_native(id, fresh);
    }

    /// Keep `n` clipboard entries from now on: remembered, and the oldest past it go at once.
    pub(crate) fn apply_clip_limit(&mut self, n: usize) {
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
    pub(crate) fn submit_clipboard_limit(&mut self, values: &[(String, FieldValue)]) {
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

    pub(crate) fn open_quicklinks(&mut self) {
        let id = self.push_native("Quicklinks", manage::quicklinks_screen(&self.quicklinks));
        self.quicklinks_view = Some(id);
    }

    pub(crate) fn open_quicklink_form(&mut self, link: Option<&Quicklink>) {
        let title = if link.is_some() { "Edit Quicklink" } else { "Create Quicklink" };
        let id = self.push_native(title, manage::quicklink_form(link));
        self.native_forms.insert(id, NativeForm::Quicklink(link.map(|l| l.id)));
    }

    /// The quicklinks changed: read them again and patch the open screen and the root search.
    pub(crate) fn reload_quicklinks(&mut self) {
        self.quicklinks = self.db.quicklinks();
        if let Some(id) = self.quicklinks_view {
            self.replace_native(id, manage::quicklinks_screen(&self.quicklinks));
        }
        self.refresh_root();
    }

    /// Opens the form that sets the alias of a root command or application.
    pub(crate) fn open_alias_form(&mut self, command_id: &str) {
        let Some(cmd) = self.commands().into_iter().find(|c| c.id == command_id) else { return };
        let id = self.push_native("Set Alias", manage::alias_form(&cmd.title, self.aliases.get(command_id).map(String::as_str)));
        self.native_forms.insert(id, NativeForm::Alias(command_id.to_string()));
    }

    /// Saves (or, empty, removes) the alias of a command and refreshes the root search.
    pub(crate) fn set_alias(&mut self, command_id: &str, alias: &str) {
        self.db.set_alias(command_id, alias);
        self.aliases = self.db.aliases();
        self.refresh_root();
    }

    /// The Set Alias form was submitted: save it and go back, or say what is wrong.
    pub(crate) fn submit_alias(&mut self, command_id: &str, values: &[(String, FieldValue)]) {
        let typed = values.iter().find(|(k, _)| k == "alias").and_then(|(_, v)| v.as_text()).unwrap_or("");
        match aliases::validate(typed, command_id, &self.aliases, &self.quicklinks) {
            Ok(alias) => {
                self.set_alias(command_id, &alias);
                self.back();
            }
            Err(message) => self.error = Some(message),
        }
    }

    /// The Create/Edit Quicklink form was submitted: save it and go back, or say what is wrong.
    pub(crate) fn submit_quicklink(&mut self, id: Option<i64>, values: &[(String, FieldValue)]) {
        let text = |key: &str| values.iter().find(|(k, _)| k == key).and_then(|(_, v)| v.as_text()).unwrap_or("").to_string();
        let kind = quicklinks::Kind::parse(&text("kind"));
        match quicklinks::validate(&text("name"), &text("url"), &text("keyword"), kind, id, &self.quicklinks) {
            Ok(link) if aliases::taken(&link.keyword, &self.aliases) => self.error = Some(format!("Keyword \"{}\" is already the alias of a command", link.keyword)),
            Ok(link) => {
                self.db.save_quicklink(id, &link);
                self.reload_quicklinks();
                self.back();
            }
            Err(message) => self.error = Some(message),
        }
    }

    /// Opens a quicklink in the browser with `typed` (what followed its keyword) in its `{query}`.
    pub(crate) fn open_quicklink(&mut self, link: &Quicklink, typed: &str) -> Vec<Effect> {
        self.panel = None;
        self.filter_menu = None;
        let clipboard = if link.needs_clipboard() && self.history_enabled {
            self.db.clip_history(20).into_iter().find(|e| e.kind.is_text()).map(|e| e.content).unwrap_or_default()
        } else {
            String::new()
        };
        let date = shell::local_time(now_secs(), self.utc_offset);
        let url = quicklinks::expand(&link.url, &quicklinks::Context { query: typed, clipboard: &clipboard, now: &date, ..Default::default() });
        let mut effects = self.open_url(&url);
        if !effects.is_empty() {
            effects.push(Effect::Hide);
        }
        effects
    }

    /// Rebuild the Execute Shell Command screen for what is typed so far.
    pub(crate) fn refresh_exec_view(&mut self) {
        let Some(id) = self.exec_view else { return };
        let Some(query) = self.nav.entry_for_view(id).map(|e| e.query.clone()) else { return };
        self.replace_native(id, manage::shell_exec_screen(&query));
    }

    /// A command started by [`Effect::ExecShell`] finished: show its output, if that screen is still open.
    pub fn set_shell_output(&mut self, view: u64, command: &str, args: &[String], output: ShellOutput) {
        self.replace_native(view, manage::shell_output(command, args, Some(&output)));
    }

    pub(crate) fn info_of(&self, name: &str) -> Option<ExtensionInfo> {
        self.infos.iter().find(|i| i.name == name).cloned()
    }
}
