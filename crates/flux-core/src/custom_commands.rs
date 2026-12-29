//! Custom commands: a name and a shell script the user saved, found in the launcher and run with Enter.
//! A command may ask for up to three arguments; their values reach the script as positional parameters (`$1`…), never
//! pasted into its text, so a value carrying `;` or `$(…)` is data, not a second command.

use std::collections::HashMap;

/// Prefix of the command ids of custom commands (`custom:7`).
pub const ID_PREFIX: &str = "custom:";
/// How many arguments a command may ask for.
pub const MAX_ARGS: usize = 3;

/// What running the command does with what it prints.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Output {
    /// The output screen, with the exit code and Run Again.
    #[default]
    Show,
    /// Detached; the launcher closes.
    Background,
}

impl Output {
    pub fn as_str(self) -> &'static str {
        match self {
            Output::Show => "show",
            Output::Background => "background",
        }
    }

    pub fn parse(s: &str) -> Self {
        if s == "background" { Output::Background } else { Output::Show }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CustomCommand {
    pub id: i64,
    pub name: String,
    pub command: String,
    /// The names of the arguments it asks for, in `$1`, `$2`… order.
    pub args: Vec<String>,
    pub output: Output,
}

impl CustomCommand {
    pub fn command_id(&self) -> String {
        format!("{ID_PREFIX}{}", self.id)
    }
}

pub fn id_of(command_id: &str) -> Option<i64> {
    command_id.strip_prefix(ID_PREFIX)?.parse().ok()
}

/// Checks what the user typed in the form. `args` are the argument names, blanks dropped.
pub fn validate(name: &str, command: &str, args: &[&str], output: Output, id: Option<i64>, others: &[CustomCommand]) -> Result<CustomCommand, String> {
    let (name, command) = (name.trim(), command.trim());
    if name.is_empty() {
        return Err("Name is required".into());
    }
    if command.is_empty() {
        return Err("Command is required".into());
    }
    if others.iter().any(|c| Some(c.id) != id && c.name.eq_ignore_ascii_case(name)) {
        return Err(format!("There is already a custom command named \"{name}\""));
    }
    let args: Vec<String> = args.iter().map(|a| a.trim()).filter(|a| !a.is_empty()).map(String::from).collect();
    if args.len() > MAX_ARGS {
        return Err(format!("A command takes at most {MAX_ARGS} arguments"));
    }
    Ok(CustomCommand { id: id.unwrap_or(0), name: name.into(), command: command.into(), args, output })
}

/// `alias rest` or `name rest` → the command (that takes arguments) and `rest`, the value of its first argument.
/// The alias wins over a name; a name may have several words. `aliases` maps command ids to aliases.
pub fn split_query<'a>(query: &'a str, commands: &'a [CustomCommand], aliases: &HashMap<String, String>) -> Option<(&'a CustomCommand, &'a str)> {
    let query = query.trim_start();
    let takes = commands.iter().filter(|c| !c.args.is_empty());
    if let Some((word, rest)) = query.split_once(char::is_whitespace)
        && let Some(c) = takes.clone().find(|c| aliases.get(&c.command_id()).is_some_and(|a| a.eq_ignore_ascii_case(word)))
    {
        return Some((c, rest.trim()));
    }
    takes
        .filter_map(|c| {
            let head = query.get(..c.name.len())?;
            let rest = query[c.name.len()..].strip_prefix(char::is_whitespace)?;
            head.eq_ignore_ascii_case(&c.name).then_some((c, rest.trim()))
        })
        .max_by_key(|(c, _)| c.name.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cc(id: i64, name: &str, args: &[&str]) -> CustomCommand {
        CustomCommand { id, name: name.into(), command: "echo".into(), args: args.iter().map(|a| a.to_string()).collect(), output: Output::Show }
    }

    #[test]
    fn validation_trims_drops_blank_arguments_and_refuses_bad_input() {
        let others = [cc(1, "Deploy", &[])];
        let ok = validate(" Greet ", " echo \"$1\" ", &["Who", " ", ""], Output::Background, None, &others).unwrap();
        assert_eq!((ok.name.as_str(), ok.command.as_str(), ok.args.clone(), ok.output), ("Greet", "echo \"$1\"", vec!["Who".to_string()], Output::Background));
        assert!(validate("", "x", &[], Output::Show, None, &others).is_err());
        assert!(validate("A", "  ", &[], Output::Show, None, &others).is_err());
        assert!(validate("deploy", "x", &[], Output::Show, None, &others).is_err(), "names are unique, any case");
        assert!(validate("Deploy", "x", &[], Output::Show, Some(1), &others).is_ok(), "an edit keeps its own name");
        assert!(validate("A", "x", &["a", "b", "c", "d"], Output::Show, None, &others).is_err());
    }

    #[test]
    fn text_after_the_name_or_alias_is_the_first_argument() {
        let cmds = [cc(1, "Kill Port", &["port"]), cc(2, "Kill", &[]), cc(3, "Greet", &["who"])];
        let aliases: HashMap<String, String> = [("custom:3".to_string(), "hi".to_string())].into();
        let found = |q| split_query(q, &cmds, &aliases).map(|(c, rest)| (c.id, rest.to_string()));
        assert_eq!(found("kill port 8080"), Some((1, "8080".into())));
        assert_eq!(found("hi  Ana Maria "), Some((3, "Ana Maria".into())));
        assert_eq!(found("greet"), None, "nothing after the name");
        assert_eq!(found("kill x"), None, "Kill takes no argument");
        assert_eq!(id_of(&cmds[0].command_id()), Some(1));
        assert_eq!(Output::parse(Output::Background.as_str()), Output::Background);
    }
}
