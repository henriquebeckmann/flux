//! Extension list views: sections, patches, events sent back, key bindings, header filter and pins.

use super::*;

#[test]
fn sections_render_as_headers_and_filter_across_them() {
    let mut t = T::new(60);
    open_list(&mut t);
    t.core.on_event(RuntimeEvent::Nav(NavEvent::Replace { old_view_id: 1, view_id: 2, view: sectioned() }));
    let m = t.core.model();
    assert_eq!(m.rows.len(), 6, "2 headers + 4 items");
    assert!(matches!(&m.rows[0], DisplayRow::Header { title: Some(t), .. } if t == "Fruit"));
    assert!(matches!(&m.rows[3], DisplayRow::Header { title: Some(t), .. } if t == "Vegetables"));
    t.core.set_query("be");
    assert_eq!(t.titles(), ["Beet"], "only items that match; the empty section disappears");
}

#[test]
fn a_patch_keeps_the_same_item_selected_even_when_it_moves() {
    let mut t = T::new(60);
    open_list(&mut t);
    let v1 = sectioned();
    t.core.on_event(RuntimeEvent::Nav(NavEvent::Replace { old_view_id: 1, view_id: 2, view: v1.clone() }));
    t.select("Carrot");
    assert_eq!(t.core.selected_key().as_deref(), Some("carrot"));
    // a new item is inserted before it and another removed
    let ViewNode::List(mut l) = v1.clone() else { panic!() };
    l.sections[0].items.insert(0, item("avocado", "Avocado", vec![]));
    l.sections[0].items.retain(|i| i.key != "banana");
    let v2 = ViewNode::List(l);
    t.update(2, &v1, &v2);
    assert_eq!(t.core.selected_key().as_deref(), Some("carrot"), "selection follows the item, not the index");
    assert_eq!(t.core.item(t.core.selected()).unwrap().title, "Carrot");
    // the selected item disappears: stay near the old position
    let ViewNode::List(mut l) = v2.clone() else { panic!() };
    l.sections[1].items.retain(|i| i.key != "carrot");
    let v3 = ViewNode::List(l);
    t.update(2, &v2, &v3);
    assert!(t.core.selected_key().is_some());
    assert!(t.core.selected() < t.core.item_count());
}

#[test]
fn filtering_false_shows_what_the_extension_sent() {
    let mut t = T::new(60);
    open_list(&mut t);
    let v = ViewNode::List(ListView { filtering: false, sections: vec![section("s", None, vec![item("1", "Remote result", vec![])])], ..Default::default() });
    t.core.on_event(RuntimeEvent::Nav(NavEvent::Replace { old_view_id: 1, view_id: 2, view: v }));
    t.core.set_query("something unrelated");
    assert_eq!(t.titles(), ["Remote result"]);
}

#[test]
fn search_and_selection_events_are_sent_only_to_views_that_listen() {
    let mut t = T::new(60);
    open_list(&mut t); // plain view: no events
    t.core.set_query("a");
    t.core.select_next();
    assert!(t.sent().is_empty());
    t.core.set_query("");

    let v = ViewNode::List(ListView {
        events: Events { search_change: true, selection_change: true, ..Default::default() },
        sections: vec![section("s", None, vec![item("x", "X", vec![]), item("y", "Y", vec![])])],
        ..Default::default()
    });
    t.core.on_event(RuntimeEvent::Nav(NavEvent::Replace { old_view_id: 1, view_id: 2, view: v }));
    let first = t.sent();
    assert!(matches!(&first[..], [RuntimeRequest::SelectionChanged { view_id: 2, key: Some(k) }] if k == "x"), "{first:?}");
    t.core.select_next();
    assert!(matches!(&t.sent()[..], [RuntimeRequest::SelectionChanged { key: Some(k), .. }] if k == "y"));
    t.core.set_query("z");
    let sent = t.sent();
    assert!(sent.iter().any(|r| matches!(r, RuntimeRequest::SearchChanged { view_id: 2, text } if text == "z")), "{sent:?}");
    assert!(sent.iter().any(|r| matches!(r, RuntimeRequest::SelectionChanged { key: None, .. })), "nothing matches: selection cleared");
    t.core.select_next();
    assert!(t.sent().is_empty(), "no spurious events on an empty list");
}

#[test]
fn view_key_bindings_trigger_before_item_actions() {
    let mut t = T::new(60);
    open_list(&mut t);
    let v = ViewNode::List(ListView {
        events: Events { key_bindings: vec![KeyBinding { shortcut: Shortcut::parse("ctrl+d").unwrap(), action: 77 }], ..Default::default() },
        sections: vec![section("s", None, vec![item("x", "X", vec![ActionSection { title: None, actions: vec![act(1, "Open", Some("ctrl+d"))] }])])],
        ..Default::default()
    });
    t.core.on_event(RuntimeEvent::Nav(NavEvent::Replace { old_view_id: 1, view_id: 2, view: v }));
    t.sent();
    assert!(t.core.trigger_shortcut(&KeyInput { key: "d".into(), ctrl: true, ..Default::default() }));
    assert!(matches!(t.sent()[0], RuntimeRequest::InvokeAction { view_id: 2, action_id: 77 }));
}

#[test]
fn emoji_header_filter_narrows_to_a_category_and_keeps_the_query() {
    let mut t = T::new(60);
    t.select("Search Emojis");
    t.core.activate();
    let all = t.core.item_count();
    assert_eq!(t.core.filter_label().as_deref(), Some("All Categories"));
    assert_eq!(t.core.filter_rows().len(), 10, "all + the nine groups");

    assert!(t.core.toggle_filter_menu());
    t.core.filter_menu_move(1); // Smileys & Emotion
    t.core.filter_menu_select();
    assert!(t.core.filter_menu().is_none(), "choosing closes the menu");
    assert_eq!(t.core.filter_label().as_deref(), Some("Smileys & Emotion"));
    let smileys = t.core.item_count();
    assert!(smileys > 0 && smileys < all);

    t.core.set_query("heart");
    let hearts = t.core.item_count();
    t.core.set_filter(None);
    assert!(t.core.item_count() > hearts, "query kept; the other categories are back");
    assert_eq!(t.core.query(), "heart");

    assert!(t.core.toggle_filter_menu());
    t.core.back();
    assert!(t.core.filter_menu().is_none(), "Esc closes only the menu");
    assert!(!t.core.navigator().is_root());
}

#[test]
fn filter_choice_is_dropped_when_it_leaves_the_view() {
    let mut t = T::new(60);
    t.select("Search Emojis");
    t.core.activate();
    let all = t.core.item_count();
    t.core.set_filter(Some("Gone".into())); // an option no view offers (as after an update removed it)
    t.core.set_grid_columns(7); // any update resyncs
    assert_eq!(t.core.item_count(), all, "the hidden choice no longer narrows the list");
    assert!(t.core.filter_rows()[0].1, "all is chosen again");
}

#[test]
fn pinning_moves_the_item_to_a_pinned_section_and_the_selection_follows_it() {
    let mut t = T::new(60);
    t.select("Search Emojis");
    t.core.activate();
    t.core.set_query("heart");
    let first = t.core.selected_key().expect("a match");
    t.core.set_query("");
    t.core.set_query("heart");
    assert_eq!(t.core.selected_pinned(), Some(false), "emojis are pinnable");

    assert!(t.core.toggle_pin());
    assert_eq!(t.core.selected_pinned(), Some(true));
    assert_eq!(t.core.selected_key().as_deref(), Some(first.as_str()), "the selection follows the item");
    assert_eq!(t.core.selected(), 0, "pinned items come first");
    let rows = t.core.model().rows.clone();
    assert!(matches!(&rows[0], DisplayRow::Header { title: Some(t), .. } if t == "Pinned"), "{rows:?}");

    assert!(t.core.toggle_pin());
    assert_eq!(t.core.selected_pinned(), Some(false), "pinning again unpins");
}

#[test]
fn headers_say_results_while_searching_and_count_entries_otherwise() {
    let header = |t: &T| match &t.core.model().rows[0] {
        DisplayRow::Header { title, .. } => title.clone(),
        _ => None,
    };
    let mut t = T::new(60);
    create_quicklink(&mut t, "GitHub", "https://github.com", "gh");
    create_quicklink(&mut t, "Docs", "https://docs.rs", "");
    assert!(matches!(header(&t).as_deref(), Some("Suggestions" | "Applications" | "Commands")), "the root heads its groups when idle, never a count");
    t.core.set_query("Docs");
    assert_eq!(header(&t), Some(format!("Results ({})", t.core.item_count())), "the root heads what it found, with how many");
    t.core.set_query("");

    quicklink_row(&mut t, "Docs");
    t.core.set_query("");
    assert_eq!(header(&t).as_deref(), Some("2 entries"));
    t.core.set_query("gh");
    assert_eq!(header(&t).as_deref(), Some("Results (1)"));
}

#[test]
fn pinning_on_the_root_means_the_favorites() {
    let mut t = T::new(60);
    assert_eq!(t.core.selected_pinned(), None, "the root has no Pinned section of its own");
    assert!(t.core.toggle_pin());
    assert_eq!(t.core.db.pins(ROOT_FAVORITES).len(), 1);
}

#[test]
fn the_idle_root_is_grouped_into_suggestions_applications_commands_and_quicklinks() {
    let headers = |t: &T| -> Vec<String> { t.core.model().rows.iter().filter_map(|r| if let DisplayRow::Header { title, .. } = r { title.clone() } else { None }).collect() };
    let titles_under = |t: &T, section: &str| -> Vec<String> {
        let rows = &t.core.model().rows;
        let at = rows.iter().position(|r| matches!(r, DisplayRow::Header { title: Some(h), .. } if h == section)).expect("section shown");
        rows[at + 1..].iter().map_while(|r| if let DisplayRow::Item(i) = r { Some(t.core.item(*i).unwrap().title) } else { None }).collect()
    };
    let mut t = T::new(60);
    t.core.set_apps(vec![firefox(), gimp()]);
    assert_eq!(headers(&t), ["Applications", "Commands"], "nothing used yet: no Suggestions");
    assert_eq!(titles_under(&t, "Applications"), ["Firefox", "GIMP"]);

    create_quicklink(&mut t, "Docs", "https://docs.rs", "");
    t.core.set_query("gimp");
    t.core.activate();
    t.core.on_show(Instant::now());
    t.core.set_query("");
    assert_eq!(headers(&t), ["Suggestions", "Applications", "Commands", "Quicklinks"]);
    let suggested = titles_under(&t, "Suggestions");
    assert!(suggested.contains(&"GIMP".to_string()) && suggested.len() <= 3, "{suggested:?}");
    assert_eq!(titles_under(&t, "Applications"), ["Firefox"], "a suggestion is not listed twice");
    assert_eq!(titles_under(&t, "Quicklinks"), ["Docs"]);
    assert_eq!(t.core.selected(), 0);
    assert!(matches!(t.core.model().rows[1], DisplayRow::Item(0)), "the selection starts on the first item, under its header");

    t.core.set_query("fire");
    assert_eq!(headers(&t), [format!("Results ({})", t.core.item_count())], "searching shows one ranked list");

    t.core.history_enabled = false;
    t.core.set_query("");
    assert!(!headers(&t).contains(&"Suggestions".to_string()), "no Suggestions while the usage history is off");
}
