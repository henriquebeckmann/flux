//! Clipboard History and its limit.

use super::*;

#[test]
fn clipboard_history_lists_filters_copies_deletes_and_clears() {
    let mut t = T::new(60);
    assert!(t.core.record_clipboard(copied("text", "hello world", "h1", "")).is_empty());
    t.core.record_clipboard(copied("image", "/c/x.png", "h2", "2\u{d7}2"));
    t.core.record_clipboard(copied("text", "#ff6363", "h3", ""));
    t.core.record_clipboard(copied("files", "file:///home/me/a%20b.txt", "h4", ""));

    t.select("Clipboard History");
    assert_eq!(t.core.activate(), [Effect::LoadClipboard], "opening asks for the time zone");
    assert_eq!(t.titles(), ["a b.txt", "#FF6363", "Image (2\u{d7}2)", "hello world"], "newest first");

    t.core.set_query("hello");
    assert_eq!(t.titles(), ["hello world"]);
    assert_eq!(t.core.activate(), [Effect::CopyText("hello world".into()), Effect::Hide]);
    t.core.set_query("");

    t.core.set_selected(2);
    assert_eq!(t.core.activate(), [Effect::CopyClip { kind: clipboard::ClipKind::Image, content: "/c/x.png".into() }, Effect::Hide]);
    t.core.set_selected(0);
    assert_eq!(t.core.activate(), [Effect::CopyClip { kind: clipboard::ClipKind::Files, content: "file:///home/me/a%20b.txt".into() }, Effect::Hide]);
    t.core.set_selected(1);
    assert_eq!(t.core.activate(), [Effect::CopyText("#ff6363".into()), Effect::Hide], "a colour is copied as the text it is");

    assert!(t.core.shows_item_detail(), "the detail is on by default");
    let detail = t.core.item_detail().unwrap();
    assert_eq!(detail.items, [DetailItem::Swatch { color: "#FF6363".into(), label: Some("#FF6363".into()) }]);

    assert!(t.core.toggle_panel());
    let titles: Vec<_> = t.core.panel().unwrap().visible().iter().map(|e| e.title.clone()).collect();
    assert_eq!(titles, ["Copy to Clipboard", "Delete Entry", "Clear History", "Hide Detail"]);
    t.core.panel_mut().unwrap().select_next();
    t.core.run_panel_selected(); // Delete Entry: the colour
    assert_eq!(t.titles(), ["a b.txt", "Image (2\u{d7}2)", "hello world"]);

    t.core.set_selected(1);
    assert!(t.core.toggle_panel());
    t.core.panel_mut().unwrap().select_next();
    assert_eq!(t.core.run_panel_selected(), [Effect::DeleteFiles(vec!["/c/x.png".into()])], "the saved picture goes with its entry");

    assert!(t.core.toggle_panel());
    t.core.panel_mut().unwrap().select_prev(); // wraps to Hide Detail
    t.core.panel_mut().unwrap().select_prev(); // Clear History
    t.core.run_panel_selected();
    t.core.confirm_accept();
    assert_eq!(t.core.item_count(), 0);
}

#[test]
fn the_clipboard_detail_toggle_is_remembered_and_the_history_respects_the_privacy_setting() {
    let mut t = T::new(60);
    t.core.record_clipboard(copied("text", "x", "h1", ""));
    t.select("Clipboard History");
    t.core.activate();
    assert!(t.core.toggle_panel());
    let n = t.core.panel().unwrap().visible().len();
    t.core.panel_mut().unwrap().select_prev(); // the screen's own action, Hide Detail, is last
    assert_eq!(t.core.panel().unwrap().visible()[n - 1].title, "Hide Detail");
    t.core.run_panel_selected();
    assert!(!t.core.shows_item_detail());
    assert_eq!(t.core.db.setting(SETTING_CLIPBOARD_DETAIL).as_deref(), Some("off"));

    t.core.history_enabled = false;
    assert!(t.core.record_clipboard(copied("text", "secret", "h2", "")).is_empty(), "nothing is kept while the usage history is off");
    assert_eq!(t.core.record_clipboard(copied("image", "/c/s.png", "h3", "")), [Effect::DeleteFiles(vec!["/c/s.png".into()])], "and the picture the watcher saved is dropped");
    assert_eq!(t.core.db.clip_history(10).len(), 1);
}

#[test]
fn a_link_in_the_clipboard_history_opens_in_the_browser_with_ctrl_o() {
    let mut t = T::new(60);
    t.core.record_clipboard(copied("text", "plain", "h1", ""));
    t.core.record_clipboard(copied("text", "https://example.com/x", "h2", ""));
    t.core.record_clipboard(copied("text", "ftp://example.com/x", "h3", ""));
    t.select("Clipboard History");
    t.core.activate();
    let ctrl_o = KeyInput { key: "o".into(), ctrl: true, ..Default::default() };

    t.core.set_selected(0); // ftp: classified as a link but never opened by the launcher
    t.core.trigger_shortcut(&ctrl_o);
    assert!(t.core.take_effects().is_empty());

    t.core.set_selected(2);
    assert!(!t.core.trigger_shortcut(&ctrl_o), "plain text has no such action");

    t.core.set_selected(1);
    assert!(t.core.trigger_shortcut(&ctrl_o));
    assert_eq!(t.core.take_effects(), [Effect::OpenUrl("https://example.com/x".into()), Effect::Hide]);
}

fn limit_form_submit(t: &mut T, limit: &str, custom: &str) {
    let entry = t.core.nav.top_mut();
    let (Screen::View { node: ViewNode::Form(v), .. }, Some(st)) = (&entry.screen, entry.form.as_mut()) else { panic!("not the limit form") };
    st.set(v, "limit", FieldValue::Text(limit.into()));
    st.set(v, "custom", FieldValue::Text(custom.into()));
    t.core.form_submit();
}

#[test]
fn the_clipboard_history_limit_is_picked_or_typed_in_a_form_in_settings() {
    let mut t = T::new(60);
    t.core.record_clipboard(copied("image", "/c/oldest.png", "himg", ""));
    for i in 0..60 {
        t.core.record_clipboard(copied("text", &format!("t{i}"), &format!("h{i}"), ""));
    }
    t.select("Settings");
    t.core.activate();
    t.select("Clipboard History Limit");
    let tag = |t: &T| t.core.item(t.core.selected()).unwrap().accessories[0].tag.as_ref().map(|g| g.text.clone());
    assert_eq!(tag(&t).as_deref(), Some("200 items"), "the default is shown");
    t.core.activate();
    let Some(ViewNode::Form(f)) = t.core.top_node() else { panic!("a form") };
    let FieldKind::Dropdown { options } = &f.fields[0].kind else { panic!() };
    assert_eq!(options.iter().map(|o| o.title.as_str()).collect::<Vec<_>>(), ["50 items", "100 items", "200 items (default)", "500 items", "1000 items", "Custom\u{2026}"]);
    assert_eq!(f.fields[0].default, Some(FieldValue::Text("200".into())));

    limit_form_submit(&mut t, "custom", "abc");
    assert!(t.core.error().is_some_and(|e| e.contains("between 10 and 10000")), "a bad number is refused and the form stays");
    assert!(matches!(t.core.top_node(), Some(ViewNode::Form(_))));
    limit_form_submit(&mut t, "custom", "5");
    assert_eq!(t.core.db.setting(SETTING_CLIPBOARD_LIMIT), None, "out of range is refused too");

    limit_form_submit(&mut t, "custom", " 55 ");
    assert_eq!(t.core.db.setting(SETTING_CLIPBOARD_LIMIT).as_deref(), Some("55"));
    assert_eq!(t.core.take_effects(), [Effect::DeleteFiles(vec!["/c/oldest.png".into()])], "lowering it forgets the oldest at once");
    assert_eq!(t.core.db.clip_history(1000).len(), 55);
    assert_eq!(tag(&t).as_deref(), Some("55 items"), "back in Settings with the new number");

    t.core.activate();
    let Some(ViewNode::Form(f)) = t.core.top_node() else { panic!() };
    assert_eq!(f.fields[0].default, Some(FieldValue::Text("custom".into())), "an odd number opens as Custom");
    assert_eq!(f.fields[1].default, Some(FieldValue::Text("55".into())));
    limit_form_submit(&mut t, "500", "ignored");
    assert_eq!(t.core.db.setting(SETTING_CLIPBOARD_LIMIT).as_deref(), Some("500"), "a dropdown choice ignores the custom field");
}
