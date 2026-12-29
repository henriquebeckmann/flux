//! Snippets: the folder, their screens and forms, and expanding one into the window behind the launcher.

use crate::snippets::{self as files, Snippet};
use crate::*;

impl Core {
    /// Where the snippet files live; reads them.
    pub fn set_snippets_dir(&mut self, dir: std::path::PathBuf) {
        self.snippets_dir = Some(dir);
        self.reload_snippets();
    }

    /// Reads the folder again (the files may have been edited outside). No-op without a folder.
    pub(crate) fn load_snippets(&mut self) {
        let Some(dir) = &self.snippets_dir else { return };
        let (ok, errors) = files::load(dir);
        for e in &errors {
            log::warn!("snippet {e}");
        }
        self.snippets = ok;
        self.snippet_errors = errors;
    }

    /// [`Core::load_snippets`], then patches the open screen and the root search.
    pub(crate) fn reload_snippets(&mut self) {
        self.load_snippets();
        if let Some(id) = self.snippets_view {
            self.replace_native(id, manage::snippets_screen(&self.snippets, &self.snippet_errors));
        }
        self.refresh_root();
    }

    pub(crate) fn snippet(&self, file: &str) -> Option<Snippet> {
        self.snippets.iter().find(|s| s.file == file).cloned()
    }

    pub(crate) fn open_snippets(&mut self) {
        self.load_snippets();
        let id = self.push_native("Snippets", manage::snippets_screen(&self.snippets, &self.snippet_errors));
        self.snippets_view = Some(id);
    }

    pub(crate) fn open_snippet_form(&mut self, snippet: Option<&Snippet>) {
        let title = if snippet.is_some() { "Edit Snippet" } else { "Create Snippet" };
        let id = self.push_native(title, manage::snippet_form(snippet));
        self.native_forms.insert(id, NativeForm::Snippet(snippet.map(|s| s.file.clone())));
    }

    /// The Create/Edit Snippet form was submitted: write the file and go back, or say what is wrong.
    pub(crate) fn submit_snippet(&mut self, file: Option<&str>, values: &[(String, FieldValue)]) {
        let text = |key: &str| values.iter().find(|(k, _)| k == key).and_then(|(_, v)| v.as_text()).unwrap_or("").to_string();
        let Some(dir) = self.snippets_dir.clone() else {
            self.error = Some("There is no snippets folder".into());
            return;
        };
        match files::validate(&text("name"), &text("keyword"), &text("text"), file, &self.snippets).and_then(|s| files::save(&dir, &s)) {
            Ok(()) => {
                self.reload_snippets();
                self.back();
            }
            Err(message) => self.error = Some(message),
        }
    }

    pub(crate) fn duplicate_snippet(&mut self, file: &str) {
        let (Some(s), Some(dir)) = (self.snippet(file), self.snippets_dir.clone()) else { return };
        let taken: Vec<String> = self.snippets.iter().map(|s| s.file.clone()).collect();
        let name = format!("{} Copy", s.name);
        let copy = Snippet { file: files::new_file_name(&name, &taken), name, keyword: String::new(), text: s.text };
        if let Err(e) = files::save(&dir, &copy) {
            self.error = Some(e);
        }
        self.reload_snippets();
    }

    pub(crate) fn delete_snippet(&mut self, file: &str) {
        let Some(dir) = self.snippets_dir.clone() else { return };
        if let Err(e) = files::delete(&dir, file) {
            self.error = Some(e);
        }
        let command_id = format!("{}{file}", files::ID_PREFIX);
        self.db.set_alias(&command_id, "");
        self.db.set_pinned(ROOT_FAVORITES, &command_id, false);
        self.aliases = self.db.aliases();
        self.reload_snippets();
    }

    /// Pastes (or, `paste` off, copies) the snippet; one with `{argument}`s first asks for them in a form.
    pub(crate) fn use_snippet(&mut self, s: &Snippet, paste: bool) -> Vec<Effect> {
        self.panel = None;
        self.filter_menu = None;
        let names = template::arguments(&s.text);
        if !names.is_empty() {
            let id = self.push_native(&s.name, manage::snippet_args_form(s, &names, paste));
            self.native_forms.insert(id, NativeForm::SnippetArgs { file: s.file.clone(), paste });
            return vec![];
        }
        self.deliver_snippet(s, &[], paste)
    }

    /// [`Core::use_snippet`] from a screen's action: counts as a use, effects go to `pending`.
    pub(crate) fn use_snippet_file(&mut self, file: &str, paste: bool) {
        let Some(s) = self.snippet(file) else { return };
        self.record_use(&s.command_id());
        let effects = self.use_snippet(&s, paste);
        self.pending.extend(effects);
    }

    /// The arguments form was submitted: expand with what was typed and paste (or copy).
    pub(crate) fn submit_snippet_args(&mut self, file: &str, paste: bool, values: &[(String, FieldValue)]) -> Vec<Effect> {
        let Some(s) = self.snippet(file) else { return vec![] };
        let names = template::arguments(&s.text);
        let filled: Vec<(String, String)> = names
            .iter()
            .enumerate()
            .map(|(i, n)| (n.clone(), values.iter().find(|(k, _)| *k == format!("arg{}", i + 1)).and_then(|(_, v)| v.as_text()).unwrap_or("").to_string()))
            .collect();
        self.back();
        self.deliver_snippet(&s, &filled, paste)
    }

    fn deliver_snippet(&mut self, s: &Snippet, args: &[(String, String)], paste: bool) -> Vec<Effect> {
        let text = self.expand_snippet(&s.text, args);
        vec![if paste { Effect::PasteText(text) } else { Effect::CopyText(text) }, Effect::Hide]
    }

    /// The text with its placeholders filled in: `args` are (name, value), `""` naming the unnamed argument.
    pub(crate) fn expand_snippet(&self, text: &str, args: &[(String, String)]) -> String {
        let needs_clipboard = template::tokens(text).any(|t| t == template::Token::Clipboard);
        let clipboard = if needs_clipboard && self.history_enabled {
            self.db.clip_history(20).into_iter().find(|e| e.kind.is_text()).map(|e| e.content).unwrap_or_default()
        } else {
            String::new()
        };
        let now = shell::local_time(now_secs(), self.utc_offset);
        let query = args.iter().find(|(n, _)| n.is_empty()).map(|(_, v)| v.as_str()).unwrap_or("");
        let named: Vec<(&str, &str)> = args.iter().filter(|(n, _)| !n.is_empty()).map(|(n, v)| (n.as_str(), v.as_str())).collect();
        template::expand(text, &template::Context { query, arguments: &named, clipboard: &clipboard, now: &now }, false)
    }
}
