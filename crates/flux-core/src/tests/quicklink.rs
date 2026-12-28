//! Quicklinks: creating, opening, editing and their placeholders.

use super::*;

#[test]
fn a_quicklink_is_created_in_a_form_found_by_name_or_keyword_and_opens_in_the_browser() {
    let mut t = T::new(60);
    t.core.set_query("Create Quicklink");
    t.select("Create Quicklink");
    t.core.activate();
    let Some(ViewNode::Form(f)) = t.core.top_node() else { panic!("a form") };
    assert_eq!(f.fields.iter().map(|f| f.id.as_str()).collect::<Vec<_>>(), ["name", "kind", "url", "keyword"]);
    assert!(f.fields[0].required && f.fields[2].required && !f.fields[3].required);

    quicklink_form_submit(&mut t, "GitHub", "github.com", "gh");
    assert!(t.core.error().is_some_and(|e| e.contains("Link must be")), "a bad link is refused and the form stays");
    assert!(matches!(t.core.top_node(), Some(ViewNode::Form(_))));
    quicklink_form_submit(&mut t, "GitHub", "https://github.com", "gh");
    assert_eq!(t.core.error(), None);
    assert!(t.core.navigator().is_root(), "saved, back to the search");
    assert_eq!(t.core.db.quicklinks().len(), 1);

    t.core.root_subtitles = true; // the row's second line shows the link
    t.core.set_query("gh");
    assert_eq!(t.core.item(0).unwrap().title, "GitHub", "the keyword finds it first");
    assert_eq!(t.core.item(0).unwrap().subtitle.as_deref(), Some("https://github.com"));
    t.core.set_query("github");
    assert_eq!(t.core.item(0).unwrap().title, "GitHub", "so does the name");
    assert_eq!(t.core.activate(), [Effect::OpenUrl("https://github.com".into()), Effect::Hide]);

    t.core.set_query("Create Quicklink");
    t.select("Create Quicklink");
    t.core.activate();
    quicklink_form_submit(&mut t, "GitLab", "https://gitlab.com", "GH");
    assert!(t.core.error().is_some_and(|e| e.contains("already used")), "a keyword belongs to one quicklink");
    assert_eq!(t.core.db.quicklinks().len(), 1);
}

#[test]
fn text_after_the_keyword_fills_the_query_placeholder() {
    let mut t = T::new(60);
    create_quicklink(&mut t, "GitHub Search", "https://github.com/search?q={query}&d={date}", "gs");
    create_quicklink(&mut t, "Plain", "https://plain.dev", "pl");
    t.core.root_subtitles = true; // the row's second line shows the filled link

    t.core.set_query("gs rust & lua");
    assert_eq!(t.core.item(0).unwrap().title, "GitHub Search: rust & lua");
    assert!(t.core.item(0).unwrap().subtitle.unwrap().starts_with("https://github.com/search?q=rust%20%26%20lua&d="));
    let effects = t.core.activate();
    let Effect::OpenUrl(url) = &effects[0] else { panic!("{effects:?}") };
    assert!(url.starts_with("https://github.com/search?q=rust%20%26%20lua&d=20"), "{url}");
    assert_eq!(effects[1], Effect::Hide);

    t.core.set_query("gs");
    let Effect::OpenUrl(url) = &t.core.activate()[0] else { panic!() };
    assert!(url.starts_with("https://github.com/search?q=&d="), "the keyword alone opens it with an empty query: {url}");

    t.core.set_query("pl whatever");
    assert!(!t.titles().iter().any(|t| t == "Plain"), "a link without {{query}} ignores the rest");
    assert_eq!(t.core.item_count(), 0);
}

#[test]
fn the_clipboard_placeholder_uses_the_last_copied_text_unless_history_is_off() {
    let mut t = T::new(60);
    create_quicklink(&mut t, "Translate", "https://t.dev/?text={clipboard}", "tr");
    t.core.record_clipboard(copied("text", "olá mundo", "h1", ""));
    t.core.record_clipboard(copied("image", "/c/x.png", "h2", ""));
    t.core.set_query("tr");
    assert_eq!(t.core.activate(), [Effect::OpenUrl("https://t.dev/?text=ol%C3%A1%20mundo".into()), Effect::Hide], "the image is skipped");
    t.core.set_history_enabled_for_test(false);
    t.core.set_query("tr");
    assert_eq!(t.core.activate(), [Effect::OpenUrl("https://t.dev/?text=".into()), Effect::Hide]);
}

#[test]
fn the_quicklinks_screen_opens_edits_duplicates_and_deletes_and_the_root_follows() {
    let mut t = T::new(60);
    create_quicklink(&mut t, "GitHub", "https://github.com", "gh");
    create_quicklink(&mut t, "Docs", "https://docs.rs", "");

    quicklink_row(&mut t, "Docs");
    assert_eq!(t.titles(), ["GitHub", "Docs"]);
    assert_eq!(t.core.item(0).unwrap().accessories[0].tag.as_ref().map(|g| g.text.as_str()), Some("gh"));
    t.core.set_query("gh");
    assert_eq!(t.titles(), ["GitHub"], "the screen filters on the keyword too");
    t.core.set_query("");

    t.select("GitHub");
    assert_eq!(t.core.activate(), [Effect::OpenUrl("https://github.com".into()), Effect::Hide], "Enter opens the selected link");
    t.core.on_show(Instant::now());

    // edit: the form opens filled in and keeps its own keyword
    t.core.set_query("");
    t.select("GitHub");
    assert!(t.core.trigger_shortcut(&KeyInput { key: "e".into(), ctrl: true, ..Default::default() }));
    let Some(ViewNode::Form(f)) = t.core.top_node() else { panic!("a form") };
    assert_eq!(f.fields[0].default, Some(FieldValue::Text("GitHub".into())));
    assert_eq!(f.fields[3].default, Some(FieldValue::Text("gh".into())));
    quicklink_form_submit(&mut t, "GitHub Home", "https://github.com/home", "gh");
    assert_eq!(t.core.error(), None);
    assert_eq!(t.titles(), ["GitHub Home", "Docs"], "back on the screen, patched in place");
    t.core.back();
    t.core.set_query("gh");
    assert_eq!(t.core.item(0).unwrap().title, "GitHub Home", "the root search sees the change");
    t.core.set_query("");

    // duplicate: a copy without the keyword
    quicklink_row(&mut t, "GitHub Home");
    assert!(t.core.trigger_shortcut(&KeyInput { key: "d".into(), ctrl: true, ..Default::default() }));
    assert_eq!(t.titles(), ["GitHub Home", "Docs", "GitHub Home Copy"]);
    assert_eq!(t.core.db.quicklinks()[2].keyword, "");

    // delete: asks first
    t.select("Docs");
    t.core.toggle_panel();
    let p = t.core.panel_mut().unwrap();
    while p.current().unwrap().title != "Delete Quicklink" {
        p.select_next();
    }
    t.core.run_panel_selected();
    assert_eq!(t.core.confirmation().unwrap().title, "Delete Docs?");
    assert_eq!(t.core.db.quicklinks().len(), 3, "nothing is deleted before the confirmation");
    t.core.confirm_accept();
    assert_eq!(t.titles(), ["GitHub Home", "GitHub Home Copy"]);
    t.core.back();
    assert!(!t.core.search("").iter().any(|c| c.title == "Docs"));
}

#[test]
fn quicklinks_survive_a_restart() {
    let mut t = T::new(60);
    create_quicklink(&mut t, "GitHub", "https://github.com", "gh");
    let (rt, _rx) = RuntimeHandle::detached();
    let mut again = Core::new(t.core.db.clone(), rt, Duration::from_secs(60));
    again.set_query("gh");
    assert_eq!(again.item(0).unwrap().title, "GitHub");
}

#[test]
fn a_search_quicklink_is_offered_for_anything_typed_and_searches_for_it() {
    let mut t = T::new(60);
    t.core.set_query("Create Quicklink");
    t.select("Create Quicklink");
    t.core.activate();
    {
        let entry = t.core.nav.top_mut();
        let (Screen::View { node: ViewNode::Form(v), .. }, Some(st)) = (&entry.screen, entry.form.as_mut()) else { panic!() };
        st.set(v, "kind", FieldValue::Text("search".into()));
    }
    quicklink_form_submit_keep_kind(&mut t, "Google", "https://www.google.com", "");
    assert!(t.core.error().is_some_and(|e| e.contains("{query}")), "a search needs somewhere to put the text");
    quicklink_form_submit_keep_kind(&mut t, "Google", "https://www.google.com/search?q={query}", "");
    assert_eq!(t.core.error(), None);
    create_quicklink(&mut t, "Plain", "https://plain.dev", "");

    t.core.set_query("Arch Linux");
    assert_eq!(t.titles(), ["Search Google for \"Arch Linux\""], "offered although nothing else matches");
    assert_eq!(t.core.activate(), [Effect::OpenUrl("https://www.google.com/search?q=Arch%20Linux".into()), Effect::Hide]);
    t.core.on_show(Instant::now());

    t.core.set_query("pla");
    let titles = t.titles();
    assert!(titles.contains(&"Plain".to_string()));
    assert_eq!(titles.last().map(String::as_str), Some("Search Google for \"pla\""), "after the real matches");
    t.core.set_query("");
    assert!(t.titles().iter().all(|t| !t.starts_with("Search Google")), "nothing typed, nothing offered");

    t.core.set_query("google rust");
    assert_eq!(t.titles(), ["Google: rust"], "addressed by name it is the one row");
    assert_eq!(t.core.activate(), [Effect::OpenUrl("https://www.google.com/search?q=rust".into()), Effect::Hide]);
}

fn quicklink_form_submit_keep_kind(t: &mut T, name: &str, url: &str, keyword: &str) {
    let entry = t.core.nav.top_mut();
    let (Screen::View { node: ViewNode::Form(v), .. }, Some(st)) = (&entry.screen, entry.form.as_mut()) else { panic!() };
    st.set(v, "name", FieldValue::Text(name.into()));
    st.set(v, "url", FieldValue::Text(url.into()));
    st.set(v, "keyword", FieldValue::Text(keyword.into()));
    t.core.form_submit();
}

#[test]
fn quicklinks_are_tagged_on_the_root_so_they_stand_out() {
    let mut t = T::new(60);
    create_quicklink(&mut t, "Docs", "https://docs.rs", "");
    create_quicklink(&mut t, "Google", "https://google.com/?q={query}", "");
    t.core
        .db
        .save_quicklink(Some(2), &Quicklink { id: 2, name: "Google".into(), url: "https://google.com/?q={query}".into(), keyword: String::new(), kind: quicklinks::Kind::Search });
    t.core.reload_quicklinks();
    let tag = |t: &T, title: &str| {
        let i = (0..t.core.item_count()).find(|i| t.core.item(*i).unwrap().title == title).unwrap();
        t.core.item(i).unwrap().accessories.first().and_then(|a| a.tag.as_ref().map(|g| g.text.clone()).or_else(|| a.text.clone()))
    };
    assert_eq!(tag(&t, "Docs").as_deref(), Some("Quicklink"));
    assert_eq!(tag(&t, "Google").as_deref(), Some("Search"));
    assert_eq!(tag(&t, "Settings").as_deref(), Some("Command"));
    assert_eq!(tag(&t, "Hello").as_deref(), Some("Command"), "extension commands too");
    t.core.set_apps(vec![firefox()]);
    assert_eq!(tag(&t, "Firefox").as_deref(), Some("Application"));
}
