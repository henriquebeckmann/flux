//! Custom commands: their screens, forms and running one.

use crate::custom_commands::{CustomCommand, Output};
use crate::*;

impl Core {
    pub(crate) fn custom_command(&self, id: i64) -> Option<CustomCommand> {
        self.custom_commands.iter().find(|c| c.id == id).cloned()
    }

    pub(crate) fn open_custom_commands(&mut self) {
        let id = self.push_native("Custom Commands", manage::custom_commands_screen(&self.custom_commands));
        self.custom_view = Some(id);
    }

    pub(crate) fn open_custom_form(&mut self, cmd: Option<&CustomCommand>) {
        let title = if cmd.is_some() { "Edit Custom Command" } else { "Create Custom Command" };
        let id = self.push_native(title, manage::custom_command_form(cmd));
        self.native_forms.insert(id, NativeForm::CustomCommand(cmd.map(|c| c.id)));
    }

    /// The custom commands changed: read them again and patch the open screen and the root search.
    pub(crate) fn reload_custom_commands(&mut self) {
        self.custom_commands = self.db.custom_commands();
        if let Some(id) = self.custom_view {
            self.replace_native(id, manage::custom_commands_screen(&self.custom_commands));
        }
        self.refresh_root();
    }

    /// The Create/Edit Custom Command form was submitted: save it and go back, or say what is wrong.
    pub(crate) fn submit_custom_command(&mut self, id: Option<i64>, values: &[(String, FieldValue)]) {
        let text = |key: &str| values.iter().find(|(k, _)| k == key).and_then(|(_, v)| v.as_text()).unwrap_or("").to_string();
        let args = [text("arg1"), text("arg2"), text("arg3")];
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        match custom_commands::validate(&text("name"), &text("command"), &args, Output::parse(&text("output")), id, &self.custom_commands) {
            Ok(cmd) => {
                self.db.save_custom_command(id, &cmd);
                self.reload_custom_commands();
                self.back();
            }
            Err(message) => self.error = Some(message),
        }
    }

    /// Runs `cmd` with `values` for its arguments (in order). One still missing opens the form that asks for them.
    pub(crate) fn run_custom(&mut self, cmd: &CustomCommand, values: Vec<String>) -> Vec<Effect> {
        self.panel = None;
        self.filter_menu = None;
        if values.len() < cmd.args.len() || values.iter().any(|v| v.trim().is_empty()) {
            let id = self.push_native(&cmd.name, manage::custom_args_form(cmd, &values));
            self.native_forms.insert(id, NativeForm::CustomArgs(cmd.id));
            return vec![];
        }
        let args: Vec<String> = values.into_iter().take(cmd.args.len()).collect();
        match cmd.output {
            Output::Show => {
                let view = self.push_native("Output", manage::shell_output(&cmd.command, &args, None));
                vec![Effect::ExecShell { view, command: cmd.command.clone(), args }]
            }
            Output::Background => vec![Effect::RunScript { command: cmd.command.clone(), args }, Effect::Hide],
        }
    }

    /// The arguments form was submitted: run the command in its place (Back returns to where it was started).
    pub(crate) fn submit_custom_args(&mut self, id: i64, values: &[(String, FieldValue)]) -> Vec<Effect> {
        let Some(cmd) = self.custom_command(id) else { return vec![] };
        let values: Vec<String> =
            (1..=cmd.args.len()).map(|i| values.iter().find(|(k, _)| *k == format!("arg{i}")).and_then(|(_, v)| v.as_text()).unwrap_or("").to_string()).collect();
        self.back();
        self.run_custom(&cmd, values)
    }

    /// The first argument typed after a custom command's name or alias on the root (`kill port 8080`).
    pub(crate) fn typed_custom_argument(&self, cmd: &CustomCommand) -> Option<String> {
        if !self.nav.is_root() {
            return None;
        }
        custom_commands::split_query(self.query(), &self.custom_commands, &self.aliases).filter(|(c, rest)| c.id == cmd.id && !rest.is_empty()).map(|(_, rest)| rest.to_string())
    }
}
