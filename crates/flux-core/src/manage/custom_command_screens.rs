//! Search Custom Commands, the form that creates or edits one, and the form that asks for its arguments.

use super::*;
use crate::custom_commands::{CustomCommand, MAX_ARGS, Output};

/// The terminal glyph on a custom command's rows (root and screen).
pub(crate) const CUSTOM_ICON: &str = "square-terminal";
pub(crate) const CUSTOM_TINT: &str = SHELL_TILE;

/// Search Custom Commands: every saved command, filtered by its name, with its script in the detail.
pub fn custom_commands_screen(commands: &[CustomCommand]) -> Native {
    let mut ids = Ids::new();
    let items = commands
        .iter()
        .map(|c| {
            let run = ids.action("Run Command", NativeAction::RunCustomCommand(c.id));
            let mut edit = ids.action("Edit Custom Command", NativeAction::EditCustomCommand(c.id));
            edit.shortcut = Some(Shortcut::new("e").ctrl());
            let mut duplicate = ids.action("Duplicate Custom Command", NativeAction::DuplicateCustomCommand(c.id));
            duplicate.shortcut = Some(Shortcut::new("d").ctrl());
            let copy = ids.action("Copy Command", NativeAction::CopyAndClose(c.command.clone()));
            let mut create = ids.action("Create Custom Command", NativeAction::CreateCustomCommand);
            create.shortcut = Some(Shortcut::new("n").ctrl());
            let mut delete = ids.action("Delete Custom Command", NativeAction::DeleteCustomCommand(c.id));
            delete.style = ActionStyle::Destructive;
            delete.confirm = Some(Confirm { title: format!("Delete {}?", c.name), message: Some("The command is removed from the launcher.".into()) });
            let mut metadata =
                vec![MetaItem::Label { title: "Output".into(), text: if c.output == Output::Show { "Shown when it finishes" } else { "In the background" }.into(), icon: None }];
            if !c.args.is_empty() {
                let tags = c.args.iter().enumerate().map(|(i, a)| Tag { text: format!("${} {a}", i + 1), color: None }).collect();
                metadata.push(MetaItem::TagList { title: "Arguments".into(), tags });
            }
            ListItem {
                key: c.command_id(),
                title: c.name.clone(),
                icon: Some(icon(CUSTOM_ICON, CUSTOM_TINT)),
                accessories: (!c.args.is_empty())
                    .then(|| Accessory { text: Some(if c.args.len() == 1 { "1 argument".into() } else { format!("{} arguments", c.args.len()) }), ..Default::default() })
                    .into_iter()
                    .collect(),
                actions: vec![
                    ActionSection { title: None, actions: vec![run, copy] },
                    ActionSection { title: None, actions: vec![create, edit, duplicate] },
                    ActionSection { title: None, actions: vec![delete] },
                ],
                detail: Some(ItemDetail { blocks: vec![DetailBlock::Markdown(fence(&c.command))], metadata }),
                ..Default::default()
            }
        })
        .collect();
    let node = ViewNode::List(ListView {
        title: Some("Custom Commands".into()),
        search_bar_placeholder: Some("Search custom commands\u{2026}".into()),
        is_showing_detail: true,
        empty: EmptyView {
            title: Some("No custom commands yet".into()),
            description: Some("Run \"Create Custom Command\" from the launcher to save a shell command".into()),
            icon: Some(icon(CUSTOM_ICON, "gray")),
        },
        sections: vec![Section { key: "all".into(), items, ..Default::default() }],
        pin_scope: Some("builtin:custom-commands".into()),
        ..Default::default()
    });
    Native { node, actions: ids.map }
}

/// The form to create a custom command, or to change `cmd`.
pub fn custom_command_form(cmd: Option<&CustomCommand>) -> Native {
    let title = if cmd.is_some() { "Edit Custom Command" } else { "Create Custom Command" };
    let mut name = Field::new("name", FieldKind::Text);
    name.title = Some("Name".into());
    name.placeholder = Some("Kill Port".into());
    name.required = true;
    name.autofocus = true;
    name.default = cmd.map(|c| FieldValue::Text(c.name.clone()));
    let mut command = Field::new("command", FieldKind::TextArea { rows: 5 });
    command.title = Some("Command".into());
    command.placeholder = Some("fuser -k \"$1\"/tcp".into());
    command.info = Some("Runs with your shell ($SHELL -c), from your home folder. Arguments arrive as $1, $2, $3 (never pasted into the text), and FLUX=1 is set".into());
    command.required = true;
    command.default = cmd.map(|c| FieldValue::Text(c.command.clone()));
    let mut fields = vec![name, command];
    for i in 0..MAX_ARGS {
        let mut arg = Field::new(&format!("arg{}", i + 1), FieldKind::Text);
        arg.title = Some(format!("Argument ${}", i + 1));
        arg.placeholder = Some(["Port", "Signal", "Host"][i].into());
        if i == 0 {
            arg.info = Some(
                "Optional. A name for each value the command asks for when it runs; the first one can be typed after the command's name in the launcher (\"kill port 8080\")"
                    .into(),
            );
        }
        arg.default = cmd.and_then(|c| c.args.get(i)).map(|a| FieldValue::Text(a.clone()));
        fields.push(arg);
    }
    let mut output = Field::new(
        "output",
        FieldKind::Dropdown {
            options: vec![
                FieldOption { value: Output::Show.as_str().into(), title: "Show the output".into(), icon: None, section: None },
                FieldOption { value: Output::Background.as_str().into(), title: "Run in the background".into(), icon: None, section: None },
            ],
        },
    );
    output.title = Some("When It Runs".into());
    output.default = Some(FieldValue::Text(cmd.map_or(Output::Show, |c| c.output).as_str().into()));
    fields.push(output);
    let node = ViewNode::Form(FormView { title: Some(title.into()), submit_title: Some("Save".into()), fields, ..Default::default() });
    Native { node, actions: HashMap::new() }
}

/// The form that asks for the arguments of `cmd` before it runs; `values` are the ones already known (in order).
pub fn custom_args_form(cmd: &CustomCommand, values: &[String]) -> Native {
    let mut fields = cmd
        .args
        .iter()
        .enumerate()
        .map(|(i, a)| {
            let mut f = Field::new(&format!("arg{}", i + 1), FieldKind::Text);
            f.title = Some(a.clone());
            f.required = true;
            f.default = values.get(i).filter(|v| !v.is_empty()).map(|v| FieldValue::Text(v.clone()));
            f
        })
        .collect::<Vec<_>>();
    // the first field still empty takes the focus
    if let Some(f) = fields.iter_mut().find(|f| f.default.is_none()) {
        f.autofocus = true;
    }
    let node = ViewNode::Form(FormView { title: Some(cmd.name.clone()), submit_title: Some("Run".into()), fields, ..Default::default() });
    Native { node, actions: HashMap::new() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cc(args: &[&str]) -> CustomCommand {
        CustomCommand { id: 4, name: "Kill Port".into(), command: "fuser -k \"$1\"/tcp".into(), args: args.iter().map(|a| a.to_string()).collect(), output: Output::Show }
    }

    #[test]
    fn the_screen_shows_the_script_and_offers_run_edit_and_delete() {
        let n = custom_commands_screen(&[cc(&["Port"])]);
        let ViewNode::List(v) = &n.node else { panic!() };
        let item = &v.sections[0].items[0];
        assert_eq!(item.key, "custom:4");
        assert!(matches!(&item.detail.as_ref().unwrap().blocks[0], DetailBlock::Markdown(md) if md.contains("fuser -k")));
        assert_eq!(n.actions[&item.actions[0].actions[0].id], NativeAction::RunCustomCommand(4));
        assert_eq!(item.actions[2].actions[0].style, ActionStyle::Destructive);
    }

    #[test]
    fn the_arguments_form_fills_what_is_known_and_focuses_the_first_missing_one() {
        let n = custom_args_form(&cc(&["Port", "Signal"]), &["8080".into()]);
        let ViewNode::Form(f) = &n.node else { panic!() };
        assert_eq!(f.fields.iter().map(|f| f.title.clone().unwrap()).collect::<Vec<_>>(), ["Port", "Signal"]);
        assert_eq!(f.fields[0].default, Some(FieldValue::Text("8080".into())));
        assert!(!f.fields[0].autofocus && f.fields[1].autofocus);
    }
}
