//! Fallback commands: what the root offers to do with the typed text, under `Use "…" with…`, below every result.
//! A row that recognised the query (an alias, a calculation, a program in the `PATH`) leads; a fallback trails.
//!
//! The user turns each one on or off and orders them in Settings > Fallback Commands. The choice is stored as one
//! setting, `id=on|off` pairs in order; fallbacks it has never seen follow in their default order and state, and a
//! stored id with nothing behind it (a deleted quicklink) is skipped.

use crate::quicklinks::{Kind, Quicklink};

/// Prefix of the ids of the built-in fallbacks (`fallback:shell`); a quicklink's fallback id is its command id.
pub const PREFIX: &str = "fallback:";
/// Runs the typed line with the shell and shows its output.
pub const SHELL: &str = "fallback:shell";
pub const CLIPBOARD: &str = "fallback:builtin:clipboard";
pub const EMOJIS: &str = "fallback:builtin:emojis";
pub const SHELL_HISTORY: &str = "fallback:builtin:shell";

/// One fallback as offered: its id, whether it is on, and how it reads.
#[derive(Debug, Clone, PartialEq)]
pub struct Fallback {
    pub id: String,
    pub enabled: bool,
    /// What it is, in Settings ("Search Google").
    pub name: String,
    pub icon: &'static str,
}

impl Fallback {
    /// The row's title for `typed`: `Search Google for "rust"`.
    pub fn title(&self, typed: &str) -> String {
        match self.id.as_str() {
            SHELL => format!("Run \u{201c}{typed}\u{201d} in the Shell"),
            _ => format!("{} for \"{typed}\"", self.name),
        }
    }

    /// The built-in screen this fallback opens on the typed text (`builtin:clipboard`), if it is one.
    pub fn screen(&self) -> Option<&str> {
        self.id.strip_prefix(PREFIX).filter(|rest| rest.starts_with("builtin:"))
    }
}

/// The built-in fallbacks, in their default order: (id, name, icon, on by default).
const BUILTINS: [(&str, &str, &str, bool); 4] = [
    // off: with it on, Enter on a search that found nothing would run the text (a typo) in the shell
    (SHELL, "Run in the Shell", "terminal", false),
    (CLIPBOARD, "Search Clipboard History", "clipboard-list", false),
    (EMOJIS, "Search Emojis", "smile", false),
    (SHELL_HISTORY, "Search Shell History", "square-terminal", false),
];

/// Every fallback there is, in the user's order: Search quicklinks (on by default, ahead of the built-ins) then the
/// built-ins, rearranged and switched by `stored` (the setting, see [`encode`]).
pub fn ordered(quicklinks: &[Quicklink], stored: &str) -> Vec<Fallback> {
    let mut available: Vec<Fallback> = quicklinks
        .iter()
        .filter(|l| l.kind == Kind::Search)
        .map(|l| Fallback { id: l.command_id(), enabled: true, name: format!("Search {}", l.name), icon: "search" })
        .chain(BUILTINS.iter().map(|&(id, name, icon, on)| Fallback { id: id.into(), enabled: on, name: name.into(), icon }))
        .collect();
    let mut out = Vec::with_capacity(available.len());
    for (id, on) in decode(stored) {
        if let Some(at) = available.iter().position(|f| f.id == id) {
            let mut f = available.remove(at);
            f.enabled = on;
            out.push(f);
        }
    }
    out.extend(available);
    out
}

/// The setting for these fallbacks, in this order: `quicklink:2=on;fallback:shell=off`.
pub fn encode(fallbacks: &[Fallback]) -> String {
    fallbacks.iter().map(|f| format!("{}={}", f.id, if f.enabled { "on" } else { "off" })).collect::<Vec<_>>().join(";")
}

fn decode(stored: &str) -> impl Iterator<Item = (&str, bool)> {
    stored.split(';').filter_map(|pair| pair.rsplit_once('=')).map(|(id, state)| (id, state == "on"))
}

/// `fallbacks` with `id` switched on or off.
pub fn set_enabled(mut fallbacks: Vec<Fallback>, id: &str, enabled: bool) -> Vec<Fallback> {
    if let Some(f) = fallbacks.iter_mut().find(|f| f.id == id) {
        f.enabled = enabled;
    }
    fallbacks
}

/// `fallbacks` with `id` moved `delta` places (negative = up), stopping at either end.
pub fn moved(mut fallbacks: Vec<Fallback>, id: &str, delta: isize) -> Vec<Fallback> {
    if let Some(from) = fallbacks.iter().position(|f| f.id == id) {
        let to = from.saturating_add_signed(delta).min(fallbacks.len() - 1);
        let f = fallbacks.remove(from);
        fallbacks.insert(to, f);
    }
    fallbacks
}

#[cfg(test)]
mod tests {
    use super::*;

    fn search(id: i64, name: &str) -> Quicklink {
        Quicklink { id, name: name.into(), url: format!("https://{name}.com/?q={{query}}"), keyword: String::new(), kind: Kind::Search }
    }

    fn ids(f: &[Fallback]) -> Vec<(&str, bool)> {
        f.iter().map(|f| (f.id.as_str(), f.enabled)).collect()
    }

    #[test]
    fn by_default_search_quicklinks_lead_and_are_the_only_ones_on() {
        let links = [search(2, "google"), Quicklink { kind: Kind::Link, ..search(3, "plain") }];
        assert_eq!(ids(&ordered(&links, "")), [("quicklink:2", true), (SHELL, false), (CLIPBOARD, false), (EMOJIS, false), (SHELL_HISTORY, false)], "a plain link is no fallback");
    }

    #[test]
    fn the_stored_order_and_switches_win_new_ones_follow_and_gone_ones_are_skipped() {
        let links = [search(2, "google"), search(5, "ddg")];
        let stored = "fallback:builtin:emojis=on;quicklink:9=on;quicklink:2=off;fallback:shell=on";
        let f = ordered(&links, stored);
        assert_eq!(ids(&f)[..3], [(EMOJIS, true), ("quicklink:2", false), (SHELL, true)]);
        assert_eq!(ids(&f)[3], ("quicklink:5", true), "never stored: after, in its default state");
        assert!(!f.iter().any(|f| f.id == "quicklink:9"), "a deleted quicklink is not resurrected");
        assert_eq!(ordered(&links, &encode(&f)), f, "encode round-trips");
    }

    #[test]
    fn switching_and_moving() {
        let f = ordered(&[], "");
        let f = set_enabled(f, CLIPBOARD, true);
        assert!(f.iter().find(|f| f.id == CLIPBOARD).unwrap().enabled);
        let f = moved(f, CLIPBOARD, -1);
        assert_eq!(f[0].id, CLIPBOARD);
        let f = moved(f, CLIPBOARD, -1);
        assert_eq!(f[0].id, CLIPBOARD, "stays first");
        let f = moved(f, SHELL_HISTORY, 3);
        assert_eq!(f.last().unwrap().id, SHELL_HISTORY);
    }

    #[test]
    fn titles_and_screens() {
        let f = ordered(&[search(2, "Google")], "");
        assert_eq!(f[0].title("rust"), "Search Google for \"rust\"");
        assert_eq!(f[1].title("ls -la"), "Run \u{201c}ls -la\u{201d} in the Shell");
        assert_eq!(f[2].title("pix"), "Search Clipboard History for \"pix\"");
        assert_eq!((f[0].screen(), f[1].screen(), f[2].screen()), (None, None, Some("builtin:clipboard")));
    }
}
