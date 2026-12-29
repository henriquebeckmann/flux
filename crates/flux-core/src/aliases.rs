//! Aliases: a short word the user gives a command or an application so the root search finds it first
//! ("ff" for Firefox). Quicklinks have their own keyword, which shares the same namespace.

use std::collections::HashMap;

use crate::quicklinks::Quicklink;

/// Checks the alias typed for `command_id` and returns it trimmed (empty = remove the alias).
/// It must be one word and not already be another command's alias or a quicklink's keyword.
pub fn validate(alias: &str, command_id: &str, aliases: &HashMap<String, String>, quicklinks: &[Quicklink]) -> Result<String, String> {
    let alias = alias.trim();
    if alias.contains(char::is_whitespace) {
        return Err("Alias cannot contain spaces".into());
    }
    if alias.is_empty() {
        return Ok(String::new());
    }
    if aliases.iter().any(|(id, a)| id != command_id && a.eq_ignore_ascii_case(alias)) {
        return Err(format!("Alias \"{alias}\" is already used by another command"));
    }
    if quicklinks.iter().any(|l| l.keyword.eq_ignore_ascii_case(alias)) {
        return Err(format!("\"{alias}\" is already the keyword of a quicklink"));
    }
    Ok(alias.to_string())
}

/// Whether `keyword` is already the alias of a command (quicklink keywords cannot reuse one).
pub fn taken(keyword: &str, aliases: &HashMap<String, String>) -> bool {
    !keyword.is_empty() && aliases.values().any(|a| a.eq_ignore_ascii_case(keyword))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::quicklinks::Kind;

    #[test]
    fn an_alias_is_one_word_unique_across_commands_and_quicklink_keywords() {
        let aliases: HashMap<String, String> = [("app:firefox".to_string(), "ff".to_string())].into();
        let links = [Quicklink { id: 1, name: "GitHub".into(), url: "https://github.com".into(), keyword: "gh".into(), kind: Kind::Link }];
        assert_eq!(validate("  cb ", "builtin:clipboard", &aliases, &links), Ok("cb".into()));
        assert_eq!(validate("", "app:firefox", &aliases, &links), Ok(String::new()), "empty removes it");
        assert!(validate("c b", "builtin:clipboard", &aliases, &links).is_err());
        assert!(validate("FF", "builtin:clipboard", &aliases, &links).is_err(), "taken by another command, any case");
        assert_eq!(validate("ff", "app:firefox", &aliases, &links), Ok("ff".into()), "its own alias may be saved again");
        assert!(validate("gh", "builtin:clipboard", &aliases, &links).is_err(), "a quicklink's keyword");
        assert!(taken("FF", &aliases) && !taken("gh", &aliases) && !taken("", &aliases));
    }
}
