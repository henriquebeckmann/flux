//! The fallback commands under `Use "…" with…` and Settings > Fallback Commands.

use super::*;

fn headers(t: &T) -> Vec<String> {
    t.core.model().rows.iter().filter_map(|r| if let DisplayRow::Header { title, .. } = r { title.clone() } else { None }).collect()
}

fn open_fallback_settings(t: &mut T) {
    t.core.set_query("");
    t.select("Settings");
    t.core.activate();
    t.select("Fallback Commands");
    t.core.activate();
}

/// Enter on a row of Settings > Fallback Commands: turns it on or off.
fn toggle(t: &mut T, name: &str) {
    t.select(name);
    t.core.activate();
}

fn add_search_quicklink(t: &mut T) {
    t.core
        .db
        .save_quicklink(None, &Quicklink { id: 0, name: "Google".into(), url: "https://google.com/?q={query}".into(), keyword: String::new(), kind: quicklinks::Kind::Search });
    t.core.reload_quicklinks();
}

#[test]
fn fallbacks_close_the_search_under_their_own_header_and_only_while_typing() {
    let mut t = T::new(60);
    add_search_quicklink(&mut t);
    t.core.set_query("hello");
    let titles = t.titles();
    assert_eq!(headers(&t), [format!("Results ({})", titles.len() - 1), "Use \u{201c}hello\u{201d} with\u{2026}".to_string()]);
    assert_eq!((titles[0].as_str(), titles.last().unwrap().as_str()), ("Hello", "Search Google for \"hello\""), "the fallback comes last");
    t.core.set_query("zzz");
    assert_eq!(headers(&t), ["Use \u{201c}zzz\u{201d} with\u{2026}"], "no Results header when nothing matched");
    t.core.set_query("");
    assert!(!t.titles().iter().any(|s| s.starts_with("Search Google for")));
}

#[test]
fn fallbacks_are_switched_and_ordered_in_settings_and_remembered() {
    let mut t = T::new(60);
    add_search_quicklink(&mut t);
    open_fallback_settings(&mut t);
    assert_eq!(t.titles(), ["Search Google", "Run in the Shell", "Search Clipboard History", "Search Emojis", "Search Shell History"]);
    toggle(&mut t, "Search Clipboard History");
    toggle(&mut t, "Search Google");
    assert_eq!(t.core.item(t.core.selected()).unwrap().accessories[0].tag.as_ref().unwrap().text, "Off", "the list follows in place");
    t.select("Search Clipboard History");
    assert!(t.core.trigger_shortcut(&KeyInput { key: "up".into(), ctrl: true, shift: true, ..Default::default() }));
    assert!(t.core.trigger_shortcut(&KeyInput { key: "up".into(), ctrl: true, shift: true, ..Default::default() }));
    assert_eq!(t.titles()[0], "Search Clipboard History");

    t.core.open_command("builtin:settings", None);
    t.core.back();
    t.core.set_query("qzqz");
    assert_eq!(t.titles(), ["Search Clipboard History for \"qzqz\""], "Google is off now");
    assert!(t.core.db.setting(SETTING_FALLBACKS).is_some_and(|s| s.starts_with("fallback:builtin:clipboard=on")));
}

#[test]
fn a_builtin_fallback_opens_its_screen_on_the_text_and_has_its_own_actions() {
    let mut t = T::new(60);
    t.core.db.set_setting(SETTING_FALLBACKS, "fallback:builtin:clipboard=on");
    t.core.refresh_root();
    t.core.set_query("invoice");
    assert!(t.core.toggle_panel());
    let titles: Vec<_> = t.core.panel().unwrap().visible().iter().map(|e| e.title.clone()).collect();
    assert_eq!(titles, ["Run", "Manage Fallback Commands"], "no favorites or alias for a fallback");
    t.core.close_panel();
    t.core.activate();
    assert_eq!(t.core.navigator().depth(), 2);
    assert_eq!(t.core.query(), "invoice", "Clipboard History opens filtered");
}

#[test]
fn the_shell_fallback_runs_the_text_unless_the_shell_row_already_offers_it() {
    let mut t = T::new(60);
    t.core.db.set_setting(SETTING_FALLBACKS, "fallback:shell=on");
    t.core.set_path_commands(["echo".to_string()].into());
    t.core.set_query("echo hi");
    assert_eq!(t.titles().iter().filter(|s| s.contains("echo hi")).count(), 1, "one row runs it: {:?}", t.titles());
    t.core.set_query("frobnicate now");
    assert_eq!(t.titles(), ["Run \u{201c}frobnicate now\u{201d} in the Shell"]);
    let effects = t.core.activate();
    assert!(matches!(&effects[..], [Effect::ExecShell { command, .. }] if command == "frobnicate now"), "{effects:?}");
}
