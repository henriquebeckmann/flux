use std::cell::RefCell;
use std::collections::HashMap;

use nucleo_matcher::pattern::{CaseMatching, Normalization, Pattern};
use nucleo_matcher::{Config, Matcher, Utf32Str};

use flux_api::CommandInfo;

/// Fuzzy score (nucleo: best alignment, case- and accent-insensitive). `None` if it does not match.
/// Space-separated words must all match; `'exact`, `^prefix`, `suffix$` and `!negated` are fzf-style operators.
pub fn fuzzy_score(query: &str, text: &str) -> Option<i32> {
    if query.trim().is_empty() {
        return Some(0);
    }
    thread_local! {
        static MATCHER: RefCell<Matcher> = RefCell::new(Matcher::new(Config::DEFAULT));
    }
    let pattern = Pattern::parse(query, CaseMatching::Ignore, Normalization::Smart);
    let mut buf = Vec::new();
    MATCHER.with_borrow_mut(|m| pattern.score(Utf32Str::new(text, &mut buf), m)).map(|s| s as i32)
}

/// zoxide's "frecency": the use count weighted by how long ago the item was last used.
pub fn frecency(count: f64, last_used: i64, now: i64) -> f64 {
    let age = now.saturating_sub(last_used);
    match age {
        a if a < 3600 => count * 4.0,
        a if a < 86_400 => count * 2.0,
        a if a < 604_800 => count / 2.0,
        _ => count / 4.0,
    }
}

/// Filters (fuzzy) and ranks commands. `history`: `(id, count, last_used)`, `now` in seconds.
/// The most frecent come first, then the better fuzzy match, then the title; so with an empty
/// query the order is pure frecency and never-used commands follow alphabetically.
/// `aliases` maps a command id to a keyword that also finds it; a keyword typed in full beats the frecency.
pub fn search(commands: &[CommandInfo], query: &str, history: &[(String, f64, i64)], aliases: &HashMap<&str, &str>, now: i64) -> Vec<CommandInfo> {
    let query_word = query.trim();
    let usage: HashMap<&str, f64> = history.iter().map(|(id, count, last)| (id.as_str(), frecency(*count, *last, now))).collect();
    let mut scored: Vec<(bool, f64, i32, &CommandInfo)> = commands
        .iter()
        .filter_map(|c| {
            let alias = aliases.get(c.id.as_str()).copied();
            let exact = !query_word.is_empty() && alias.is_some_and(|a| a.eq_ignore_ascii_case(query_word));
            let by_alias = alias.and_then(|a| fuzzy_score(query, a));
            let title = fuzzy_score(query, &c.title).max(by_alias);
            let sub = c.subtitle.as_deref().and_then(|s| fuzzy_score(query, s)).map(|s| s / 3);
            let base = title.or(sub)?;
            Some((exact, *usage.get(c.id.as_str()).unwrap_or(&0.0), base, c))
        })
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.total_cmp(&a.1)).then_with(|| b.2.cmp(&a.2)).then_with(|| a.3.title.cmp(&b.3.title)));
    scored.into_iter().map(|(_, _, _, c)| c.clone()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use flux_api::CommandMode;

    fn cmd(id: &str, title: &str) -> CommandInfo {
        CommandInfo { id: id.into(), title: title.into(), subtitle: None, icon: None, mode: CommandMode::View, extension: None, confirm: None, disabled_by_default: false }
    }

    #[test]
    fn matches_subsequence_and_prefers_prefix() {
        assert!(fuzzy_score("hl", "Hello").is_some());
        assert!(fuzzy_score("xyz", "Hello").is_none());
        assert!(fuzzy_score("he", "Hello").unwrap() > fuzzy_score("he", "The end").unwrap());
    }

    #[test]
    fn ignores_accents_and_case() {
        assert!(fuzzy_score("acao", "Ação").is_some());
        assert!(fuzzy_score("cafe", "Café").is_some());
        assert!(fuzzy_score("CODE", "visual studio code").is_some());
        assert!(fuzzy_score("code", "Visual Studio Code").is_some());
    }

    #[test]
    fn prefers_word_boundaries_and_the_best_alignment() {
        assert!(fuzzy_score("fb", "Firefox Browser").unwrap() > fuzzy_score("fb", "fabric").unwrap_or(0));
        assert!(fuzzy_score("vsc", "Visual Studio Code").is_some());
        assert!(fuzzy_score("code", "Visual Studio Code").unwrap() > fuzzy_score("code", "Cooler Detector").unwrap_or(0));
    }

    #[test]
    fn every_word_must_match() {
        assert!(fuzzy_score("vis code", "Visual Studio Code").is_some());
        assert!(fuzzy_score("vis xyz", "Visual Studio Code").is_none());
    }

    #[test]
    fn frecency_orders_the_empty_query_and_the_rest_is_alphabetical() {
        let cmds = [cmd("a", "Alpha"), cmd("b", "Beta"), cmd("c", "Charlie")];
        let hist = [("b".to_string(), 5.0, 0)];
        let r = search(&cmds, "", &hist, &HashMap::new(), 0);
        assert_eq!(r.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["b", "a", "c"]);
        assert_eq!(search(&cmds, "alp", &hist, &HashMap::new(), 0).len(), 1, "fuzzy still filters");
    }

    #[test]
    fn frecency_uses_zoxides_time_buckets() {
        let now = 1_000_000;
        assert_eq!(frecency(8.0, now - 60, now), 32.0);
        assert_eq!(frecency(8.0, now - 7200, now), 16.0);
        assert_eq!(frecency(8.0, now - 3 * 86_400, now), 4.0);
        assert_eq!(frecency(8.0, now - 30 * 86_400, now), 2.0);
    }

    #[test]
    fn recent_use_beats_old_heavy_use_and_ties_go_to_the_better_match() {
        let now = 10_000_000;
        let cmds = [cmd("old", "Old Heavy"), cmd("new", "New Light"), cmd("x", "Xylophone"), cmd("y", "Yo Xy")];
        let hist = [("old".to_string(), 10.0, now - 30 * 86_400), ("new".to_string(), 5.0, now - 60)];
        let ids: Vec<_> = search(&cmds, "", &hist, &HashMap::new(), now).into_iter().map(|c| c.id).collect();
        assert_eq!(&ids[..2], ["new", "old"]);
        let ids: Vec<_> = search(&cmds, "xy", &[], &HashMap::new(), now).into_iter().map(|c| c.id).collect();
        assert_eq!(ids, ["x", "y"], "prefix match first when frecency ties");
    }

    #[test]
    fn a_keyword_finds_its_command_and_typed_in_full_beats_frecency() {
        let now = 10_000_000;
        let cmds = [cmd("g", "Graphite"), cmd("gh", "GitHub"), cmd("o", "Other")];
        let aliases = HashMap::from([("gh", "gh"), ("o", "zz")]);
        let hist = [("g".to_string(), 50.0, now)];
        let ids = |q: &str| search(&cmds, q, &hist, &aliases, now).into_iter().map(|c| c.id).collect::<Vec<_>>();
        assert_eq!(ids("gh"), ["gh", "g"], "the exact keyword wins over a more used command");
        assert_eq!(ids("GH"), ["gh", "g"], "case does not matter");
        assert_eq!(ids("zz"), ["o"], "the keyword alone finds a command whose title does not match");
        assert_eq!(ids("gub"), ["gh"]);
        assert_eq!(ids(""), ["g", "gh", "o"], "an empty search is still pure frecency");
    }
}
