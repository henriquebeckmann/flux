//! What the user sets on a root item: aliases, Favorites and the deeplink.

use super::*;

fn panel_titles(t: &T) -> Vec<String> {
    t.core.panel().unwrap().visible().iter().map(|e| e.title.clone()).collect()
}

/// Runs the entry of the open Action Panel titled `title`.
fn run_entry(t: &mut T, title: &str) -> Vec<Effect> {
    let at = panel_titles(t).iter().position(|s| s == title).unwrap_or_else(|| panic!("no entry {title}: {:?}", panel_titles(t)));
    let panel = t.core.panel_mut().unwrap();
    for _ in 0..at {
        panel.select_next();
    }
    t.core.run_panel_selected()
}

fn set_alias(t: &mut T, query: &str, row: &str, alias: &str) {
    t.core.set_query(query);
    t.select(row);
    assert!(t.core.toggle_panel());
    let entry = if t.core.panel().unwrap().visible().iter().any(|e| e.title == "Edit Alias") { "Edit Alias" } else { "Set Alias" };
    run_entry(t, entry);
    let entry = t.core.nav.top_mut();
    let (Screen::View { node: ViewNode::Form(v), .. }, Some(st)) = (&entry.screen, entry.form.as_mut()) else { panic!("not the alias form") };
    st.set(v, "alias", FieldValue::Text(alias.into()));
    t.core.form_submit();
}

fn root_headers(t: &T) -> Vec<String> {
    t.core.model().rows.iter().filter_map(|r| if let DisplayRow::Header { title, .. } = r { title.clone() } else { None }).collect()
}

fn favorite(t: &mut T, title: &str) {
    t.core.set_query("");
    t.select(title);
    assert!(t.core.toggle_pin(), "Ctrl+Shift+P on the root adds to the Favorites");
}

#[test]
fn an_alias_finds_an_app_or_a_command_first_and_shows_as_a_tag() {
    let mut t = T::new(60);
    t.core.set_apps(vec![firefox()]);
    // usage makes "Hello" outrank Firefox for "h"
    for _ in 0..5 {
        t.core.record_use("demo:hello");
    }
    set_alias(&mut t, "firefox", "Firefox", "h");
    assert_eq!(t.core.error(), None);
    assert!(matches!(t.core.screen(), Screen::Root), "saving goes back to the root");
    t.core.set_query("h");
    assert_eq!(t.core.item(0).unwrap().title, "Firefox", "the alias typed in full beats the usage");
    let tags: Vec<_> = t.core.item(0).unwrap().accessories.iter().filter_map(|a| a.tag.as_ref().map(|g| g.text.clone())).collect();
    assert_eq!(tags, ["h"]);

    set_alias(&mut t, "Hello", "Hello", "hl");
    t.core.set_query("hl");
    assert_eq!(t.core.item(0).unwrap().title, "Hello", "commands take aliases too");

    // the same word cannot name two things, nor a quicklink's keyword
    set_alias(&mut t, "Sync", "Sync", "H");
    assert!(t.core.error().is_some_and(|e| e.contains("already used")), "{:?}", t.core.error());
    t.core.back();
    create_quicklink(&mut t, "GitHub", "https://github.com", "gh");
    set_alias(&mut t, "Sync", "Sync", "gh");
    assert!(t.core.error().is_some_and(|e| e.contains("keyword")));
    t.core.back();
    t.core.set_query("Create Quicklink");
    t.select("Create Quicklink");
    t.core.activate();
    quicklink_form_submit(&mut t, "Docs", "https://docs.rs", "hl");
    assert!(t.core.error().is_some_and(|e| e.contains("alias")), "a quicklink keyword cannot reuse an alias");
    t.core.back();

    // Remove Alias, and the alias survives a restart (it is in the database)
    t.core.set_query("Firefox");
    t.select("Firefox");
    assert!(t.core.toggle_panel());
    run_entry(&mut t, "Remove Alias");
    assert!(!t.core.aliases.contains_key("app:firefox.desktop"));
    assert_eq!(t.core.db.aliases().get("demo:hello").map(String::as_str), Some("hl"));
}

#[test]
fn a_quicklink_offers_no_alias_since_it_has_a_keyword() {
    let mut t = T::new(60);
    create_quicklink(&mut t, "GitHub", "https://github.com", "gh");
    t.core.set_query("GitHub");
    t.select("GitHub");
    assert!(t.core.toggle_panel());
    assert!(!panel_titles(&t).iter().any(|s| s.contains("Alias")), "{:?}", panel_titles(&t));
    t.core.close_panel();
    t.core.set_query("");
    t.select("GitHub");
    let tag = t.core.item(t.core.selected()).unwrap().accessories.iter().find_map(|a| a.tag.as_ref().map(|g| g.text.clone()));
    assert_eq!(tag.as_deref(), Some("gh"), "its keyword is shown like an alias");
}

#[test]
fn favorites_head_the_idle_root_in_their_own_order_and_leave_the_other_groups() {
    let mut t = T::new(60);
    t.core.set_apps(vec![firefox()]);
    t.core.record_use("demo:sync");
    favorite(&mut t, "Firefox");
    favorite(&mut t, "Sync");
    t.core.set_query("");
    assert_eq!(root_headers(&t)[0], "Favorites");
    assert_eq!(t.titles()[..2], ["Firefox", "Sync"]);
    assert_eq!(t.titles().iter().filter(|s| *s == "Sync").count(), 1, "a favorite is not also a suggestion");
    assert!(!root_headers(&t).contains(&"Applications".to_string()), "Firefox was the only app");

    // Ctrl+Shift+Up moves the selected favorite without opening the panel
    t.select("Sync");
    assert!(t.core.trigger_shortcut(&KeyInput { key: "up".into(), ctrl: true, shift: true, ..Default::default() }));
    assert_eq!(t.titles()[..2], ["Sync", "Firefox"]);
    assert_eq!(t.core.item(t.core.selected()).unwrap().title, "Sync", "the selection follows it");

    assert!(t.core.toggle_panel());
    let titles = panel_titles(&t);
    assert!(titles.contains(&"Remove from Favorites".into()) && titles.contains(&"Move Down in Favorites".into()));
    assert!(!titles.contains(&"Move Up in Favorites".into()), "already first: {titles:?}");
    run_entry(&mut t, "Remove from Favorites");
    assert_eq!(t.titles()[0], "Firefox");

    // searching ranks favorites like anything else: one list
    t.core.set_query("sync");
    assert_eq!(root_headers(&t), [format!("Results ({})", t.core.item_count())]);
}

#[test]
fn copy_deeplink_gives_the_command_line_that_opens_the_item() {
    let mut t = T::new(60);
    t.core.set_query("Hello");
    t.select("Hello");
    assert!(t.core.toggle_panel());
    assert_eq!(run_entry(&mut t, "Copy Deeplink"), [Effect::CopyText("flux run demo:hello".into()), Effect::Hide]);
}
