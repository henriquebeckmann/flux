//! Detail screens and the detail pane of list items.

use super::*;

#[test]
fn detail_pages_expose_parsed_markdown_and_actions() {
    let mut t = T::new(60);
    open_list(&mut t);
    let v = ViewNode::Detail(DetailView {
        blocks: vec![DetailBlock::Markdown("# Title\n\ntext".into()), DetailBlock::ProgressBar { value: Some(0.5), label: None }],
        metadata: vec![MetaItem::Separator],
        actions: vec![ActionSection { title: None, actions: vec![act(3, "Open in browser", None)] }],
        ..Default::default()
    });
    t.core.on_event(RuntimeEvent::Nav(NavEvent::Replace { old_view_id: 1, view_id: 2, view: v }));
    let d = t.core.detail().unwrap();
    assert!(matches!(&d.items[0], DetailItem::Markdown(b) if matches!(b[0], markdown::Block::Heading { level: 1, .. })));
    assert!(matches!(d.items[1], DetailItem::ProgressBar { value: Some(_), .. }));
    assert!(Rc::ptr_eq(&d, &t.core.detail().unwrap()), "parsed once, not on every frame");
    assert_eq!(t.core.primary_action_title().as_deref(), Some("Open in browser"));
    t.sent();
    t.core.activate();
    assert!(matches!(t.sent()[0], RuntimeRequest::InvokeAction { view_id: 2, action_id: 3 }));
    assert!(!t.core.shows_search_field());
}

#[test]
fn links_open_only_web_and_mail_urls() {
    let mut t = T::new(60);
    assert_eq!(t.core.open_url("https://example.com/a"), [Effect::OpenUrl("https://example.com/a".into())]);
    assert_eq!(t.core.open_url("mailto:a@b.c").len(), 1);
    for bad in ["file:///etc/passwd", "javascript:alert(1)", "/usr/bin/x", "ftp://x"] {
        assert!(t.core.open_url(bad).is_empty(), "{bad}");
        assert!(t.core.error().is_some());
    }
}

#[test]
fn a_list_items_detail_blocks_reach_the_panel_model() {
    let mut t = T::new(60);
    open_list(&mut t);
    let item = |key: &str, blocks: Vec<DetailBlock>| ListItem { key: key.into(), title: key.into(), detail: Some(ItemDetail { blocks, metadata: vec![] }), ..Default::default() };
    let view = ViewNode::List(ListView {
        is_showing_detail: true,
        sections: vec![Section {
            key: "s".into(),
            items: vec![
                item(
                    "a",
                    vec![
                        DetailBlock::Markdown("# Title".into()),
                        DetailBlock::ProgressBar { value: Some(0.25), label: Some("Copying".into()) },
                        DetailBlock::LoadingIndicator { label: None },
                    ],
                ),
                item("b", vec![]),
            ],
            ..Default::default()
        }],
        ..Default::default()
    });
    t.core.on_event(RuntimeEvent::Nav(NavEvent::Replace { old_view_id: 1, view_id: 2, view }));
    let d = t.core.item_detail().expect("the first item is selected");
    assert!(
        matches!(&d.items[..], [DetailItem::Markdown(_), DetailItem::ProgressBar { value: Some(v), label: Some(l) }, DetailItem::Loading { label: None }] if *v == 0.25 && l == "Copying")
    );
    t.core.select_next();
    assert!(t.core.item_detail().unwrap().items.is_empty(), "an item without blocks leaves the panel empty");
}
