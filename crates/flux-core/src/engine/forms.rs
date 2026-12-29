//! Forms: editing fields, moving focus and submitting.

use crate::*;

impl Core {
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
            match self.native_forms.get(&view_id).cloned() {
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
                Some(NativeForm::CustomCommand(id)) => {
                    self.submit_custom_command(id, &values);
                    self.dirty();
                    return vec![];
                }
                Some(NativeForm::CustomArgs(id)) => {
                    let effects = self.submit_custom_args(id, &values);
                    self.dirty();
                    return self.finish(effects);
                }
                Some(NativeForm::Snippet(file)) => {
                    self.submit_snippet(file.as_deref(), &values);
                    self.dirty();
                    return vec![];
                }
                Some(NativeForm::SnippetArgs { file, paste }) => {
                    let effects = self.submit_snippet_args(&file, paste, &values);
                    self.dirty();
                    return self.finish(effects);
                }
                Some(NativeForm::Alias(command_id)) => {
                    self.submit_alias(&command_id, &values);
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
}
