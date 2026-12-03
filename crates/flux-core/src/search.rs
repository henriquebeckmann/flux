use std::collections::HashMap;

use flux_api::CommandInfo;

/// Fuzzy score (subsequence, case-insensitive). `None` if it does not match.
pub fn fuzzy_score(query: &str, text: &str) -> Option<i32> {
    let q: Vec<char> = query.to_lowercase().chars().filter(|c| !c.is_whitespace()).collect();
    if q.is_empty() {
        return Some(0);
    }
    let t: Vec<char> = text.to_lowercase().chars().collect();
    let (mut qi, mut score, mut prev_match) = (0, 0, false);
    for (i, &c) in t.iter().enumerate() {
        if qi < q.len() && c == q[qi] {
            score += 10;
            if prev_match { score += 15 }
            if i == 0 || !t[i - 1].is_alphanumeric() { score += 20 } // start of word
            if i == qi { score += 10 } // prefixo
            qi += 1;
            prev_match = true;
        } else {
            prev_match = false;
        }
    }
    (qi == q.len()).then(|| score - (t.len() as i32 / 4))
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
pub fn search(commands: &[CommandInfo], query: &str, history: &[(String, f64, i64)], now: i64) -> Vec<CommandInfo> {
    let usage: HashMap<&str, f64> = history.iter().map(|(id, count, last)| (id.as_str(), frecency(*count, *last, now))).collect();
    let mut scored: Vec<(f64, i32, &CommandInfo)> = commands
        .iter()
        .filter_map(|c| {
            let title = fuzzy_score(query, &c.title);
            let sub = c.subtitle.as_deref().and_then(|s| fuzzy_score(query, s)).map(|s| s / 3);
            let base = title.or(sub)?;
            Some((*usage.get(c.id.as_str()).unwrap_or(&0.0), base, c))
        })
        .collect();
    scored.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| b.1.cmp(&a.1)).then_with(|| a.2.title.cmp(&b.2.title)));
    scored.into_iter().map(|(_, _, c)| c.clone()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use flux_api::CommandMode;

    fn cmd(id: &str, title: &str) -> CommandInfo {
        CommandInfo { id: id.into(), title: title.into(), subtitle: None, icon: None, mode: CommandMode::View, extension: None }
    }

    #[test]
    fn matches_subsequence_and_prefers_prefix() {
        assert!(fuzzy_score("hl", "Hello").is_some());
        assert!(fuzzy_score("xyz", "Hello").is_none());
        assert!(fuzzy_score("he", "Hello").unwrap() > fuzzy_score("he", "The end").unwrap());
    }

    #[test]
    fn frecency_orders_the_empty_query_and_the_rest_is_alphabetical() {
        let cmds = [cmd("a", "Alpha"), cmd("b", "Beta"), cmd("c", "Charlie")];
        let hist = [("b".to_string(), 5.0, 0)];
        let r = search(&cmds, "", &hist, 0);
        assert_eq!(r.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["b", "a", "c"]);
        assert_eq!(search(&cmds, "alp", &hist, 0).len(), 1, "fuzzy still filters");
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
        let ids: Vec<_> = search(&cmds, "", &hist, now).into_iter().map(|c| c.id).collect();
        assert_eq!(&ids[..2], ["new", "old"]);
        let ids: Vec<_> = search(&cmds, "xy", &[], now).into_iter().map(|c| c.id).collect();
        assert_eq!(ids, ["x", "y"], "prefix match first when frecency ties");
    }
}
