//! Forms: validation, the action panel and patches from the extension.

use super::*;

fn form_view() -> ViewNode {
    let mut name = Field::new("name", FieldKind::Text);
    name.required = true;
    name.change_events = true;
    ViewNode::Form(FormView {
        fields: vec![name, Field::new("sep", FieldKind::Separator), Field::new("bio", FieldKind::TextArea { rows: 3 })],
        actions: vec![ActionSection { title: None, actions: vec![act(8, "Reset", Some("ctrl+r"))] }],
        ..Default::default()
    })
}

#[test]
fn forms_validate_before_submitting_and_report_changes() {
    let mut t = T::new(60);
    open_list(&mut t);
    t.core.on_event(RuntimeEvent::Nav(NavEvent::Replace { old_view_id: 1, view_id: 2, view: form_view() }));
    assert!(!t.core.shows_search_field());
    assert_eq!(t.core.form().unwrap().1.focused_id(t.core.form().unwrap().0), Some("name"));

    t.core.activate(); // Enter on a form submits; "name" is required
    assert!(t.sent().is_empty());
    assert_eq!(t.core.form().unwrap().1.error("name"), Some("This field is required"));
    assert!(t.core.error().is_some());

    t.core.form_set("name", FieldValue::Text("Ann".into()));
    assert!(matches!(&t.sent()[..], [RuntimeRequest::FormChanged { view_id: 2, field, value: FieldValue::Text(v) }] if field == "name" && v == "Ann"));
    t.core.form_set("bio", FieldValue::Text("hi".into()));
    assert!(t.sent().is_empty(), "no event for fields without on_change");

    assert!(t.core.trigger_shortcut(&KeyInput { key: "enter".into(), ctrl: true, ..Default::default() }), "Ctrl+Enter submits");
    let sent = t.sent();
    let [RuntimeRequest::FormSubmit { view_id: 2, values }] = &sent[..] else { panic!("{sent:?}") };
    assert_eq!(values, &[("name".to_string(), FieldValue::Text("Ann".into())), ("bio".to_string(), FieldValue::Text("hi".into()))]);

    t.core.form_focus_next();
    assert_eq!(t.core.form().unwrap().1.focused_id(t.core.form().unwrap().0), Some("bio"), "separators are skipped");
}

#[test]
fn form_panel_offers_submit_and_view_actions_without_implicit_shortcuts() {
    let mut t = T::new(60);
    open_list(&mut t);
    t.core.on_event(RuntimeEvent::Nav(NavEvent::Replace { old_view_id: 1, view_id: 2, view: form_view() }));
    assert!(t.core.toggle_panel());
    let entries: Vec<_> = t.core.panel().unwrap().visible().iter().map(|e| (e.title.clone(), e.shortcut.as_ref().map(|s| s.to_string()))).collect();
    assert_eq!(entries, [("Submit Form".to_string(), Some("ctrl+enter".to_string())), ("Reset".to_string(), Some("ctrl+r".to_string()))]);
    t.core.run_panel_selected(); // Submit Form -> invalid
    assert!(t.sent().is_empty());
}

#[test]
fn extension_form_errors_and_patches_do_not_clobber_user_input() {
    let mut t = T::new(60);
    open_list(&mut t);
    let v1 = form_view();
    t.core.on_event(RuntimeEvent::Nav(NavEvent::Replace { old_view_id: 1, view_id: 2, view: v1.clone() }));
    t.core.form_set("name", FieldValue::Text("typed".into()));
    let ViewNode::Form(mut f) = v1.clone() else { panic!() };
    f.is_loading = true;
    f.fields[2].placeholder = Some("new placeholder".into());
    t.update(2, &v1, &ViewNode::Form(f));
    assert_eq!(t.core.form().unwrap().1.text("name"), "typed");
    assert!(t.core.is_loading());
    t.core.on_event(RuntimeEvent::Nav(NavEvent::FormErrors { view_id: 2, errors: vec![("name".into(), "taken".into())] }));
    assert_eq!(t.core.form().unwrap().1.error("name"), Some("taken"));
}
