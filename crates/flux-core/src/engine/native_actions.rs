//! What each action of a native screen does.

use crate::*;

impl Core {
    pub(crate) fn run_native(&mut self, view_id: u64, action_id: u64) -> Vec<Effect> {
        let Some(action) = self.native.get(&view_id).and_then(|m| m.get(&action_id)).cloned() else { return vec![] };
        match action {
            NativeAction::ShowInfo(name) => {
                if let Some(i) = self.info_of(&name) {
                    self.push_native(&i.title.clone(), manage::info_detail(&i));
                }
            }
            NativeAction::OpenApplications => self.open_applications(),
            NativeAction::OpenFallbacks => self.open_fallbacks(),
            NativeAction::RunCustomCommand(id) => {
                if let Some(cmd) = self.custom_command(id) {
                    self.record_use(&cmd.command_id());
                    let effects = self.run_custom(&cmd, vec![]);
                    self.pending.extend(effects);
                }
            }
            NativeAction::CreateCustomCommand => self.open_custom_form(None),
            NativeAction::PasteSnippet(file) => self.use_snippet_file(&file, true),
            NativeAction::CopySnippet(file) => self.use_snippet_file(&file, false),
            NativeAction::CreateSnippet => self.open_snippet_form(None),
            NativeAction::EditSnippet(file) => {
                if let Some(s) = self.snippet(&file) {
                    self.open_snippet_form(Some(&s));
                }
            }
            NativeAction::DuplicateSnippet(file) => self.duplicate_snippet(&file),
            NativeAction::DeleteSnippet(file) => self.delete_snippet(&file),
            NativeAction::OpenSnippetsFolder => {
                if let Some(dir) = &self.snippets_dir {
                    self.pending.push(Effect::OpenPath(dir.display().to_string()));
                    self.pending.push(Effect::Hide);
                }
            }
            NativeAction::EditCustomCommand(id) => {
                if let Some(cmd) = self.custom_command(id) {
                    self.open_custom_form(Some(&cmd));
                }
            }
            NativeAction::DuplicateCustomCommand(id) => {
                if let Some(cmd) = self.custom_command(id) {
                    let mut n = 2;
                    while self.custom_commands.iter().any(|c| c.name.eq_ignore_ascii_case(&format!("{} {n}", cmd.name))) {
                        n += 1;
                    }
                    self.db.save_custom_command(None, &custom_commands::CustomCommand { name: format!("{} {n}", cmd.name), ..cmd });
                    self.reload_custom_commands();
                }
            }
            NativeAction::DeleteCustomCommand(id) => {
                self.db.delete_custom_command(id);
                let command_id = format!("{}{id}", custom_commands::ID_PREFIX);
                self.db.set_alias(&command_id, "");
                self.db.set_pinned(ROOT_FAVORITES, &command_id, false);
                self.aliases = self.db.aliases();
                self.reload_custom_commands();
            }
            NativeAction::SetFallbackEnabled { id, enabled } => self.save_fallbacks(fallbacks::set_enabled(self.fallbacks(), &id, enabled)),
            NativeAction::MoveFallback { id, delta } => self.save_fallbacks(fallbacks::moved(self.fallbacks(), &id, delta)),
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
                let view = self.push_native("Output", manage::shell_output(&command, &[], None));
                self.pending.push(Effect::ExecShell { view, command, args: vec![] });
            }
            NativeAction::RerunShell { command, args } => {
                self.replace_native(view_id, manage::shell_output(&command, &args, None));
                self.pending.push(Effect::ExecShell { view: view_id, command, args });
            }
            NativeAction::RunScript { command, args } => {
                self.pending.push(Effect::RunScript { command, args });
                self.pending.push(Effect::Hide);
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
            NativeAction::SetRootSubtitles(on) => {
                self.root_subtitles = on;
                self.db.set_setting(SETTING_ROOT_SUBTITLES, if on { "on" } else { "off" });
                self.refresh_settings();
                self.refresh_root();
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
