//! Events from the extension runtime and the launcher's show/hide life cycle.

use crate::*;

impl Core {
    /// Applies a runtime event to the state. Effects are for the application shell.
    pub fn on_event(&mut self, event: RuntimeEvent) -> Vec<Effect> {
        match event {
            RuntimeEvent::CommandsRegistered(cmds) => {
                self.extension_commands = cmds;
                self.extensions_ready = true;
                self.refresh_root();
                if let Some((id, text)) = self.pending_run.take() {
                    return self.open_command(&id, text.as_deref());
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
                let was_loading = matches!(self.screen(), Screen::Loading { .. });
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
                // the first screen of a `flux run --text` command (it replaced the loading one): its search gets the text
                if !matches!(self.screen(), Screen::Loading { .. })
                    && let Some(text) = self.pending_query.take()
                    && was_loading
                    && matches!(self.screen(), Screen::View { .. })
                {
                    self.set_query(&text);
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
        self.load_snippets(); // the files may have been edited while the launcher was hidden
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
        if let Some(s) = &self.singles
            && let Ok(mut v) = s.lock()
            && !v.contains(&path)
        {
            v.push(path.clone());
        }
        self.runtime.send(RuntimeRequest::AddExtensionDir { path });
    }

    pub fn detach_dir(&mut self, path: PathBuf) {
        if let Some(s) = &self.singles
            && let Ok(mut v) = s.lock()
        {
            v.retain(|p| p != &path);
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
}
