use super::*;
use tokio::sync::mpsc::UnboundedReceiver;

struct T {
    core: Core,
    rx: UnboundedReceiver<RuntimeRequest>,
}

impl T {
    fn new(reset_secs: u64) -> T {
        let (rt, rx) = RuntimeHandle::detached();
        let mut core = Core::new(Arc::new(Db::open_in_memory().unwrap()), rt, Duration::from_secs(reset_secs));
        core.on_event(RuntimeEvent::CommandsRegistered(vec![
            cmd("demo:hello", "Hello", CommandMode::View),
            cmd("demo:sync", "Sync", CommandMode::NoView),
            cmd("demo:__preferences", "Configure Demo", CommandMode::View),
        ]));
        T { core, rx }
    }

    fn sent(&mut self) -> Vec<RuntimeRequest> {
        let mut v = vec![];
        while let Ok(r) = self.rx.try_recv() {
            v.push(r);
        }
        v
    }

    fn select(&mut self, title: &str) {
        let i = (0..self.core.item_count()).position(|i| self.core.item(i).unwrap().title == title).unwrap_or_else(|| panic!("no row {title}"));
        self.core.set_selected(i);
    }

    fn titles(&self) -> Vec<String> {
        (0..self.core.item_count()).map(|i| self.core.item(i).unwrap().title).collect()
    }

    fn push(&mut self, view_id: u64, view: ViewNode) {
        self.core.on_event(RuntimeEvent::Nav(NavEvent::Push { view_id, view }));
    }

    fn update(&mut self, view_id: u64, from: &ViewNode, to: &ViewNode) {
        let patch = diff_views(from, to).expect("views differ");
        self.core.on_event(RuntimeEvent::Nav(NavEvent::Update { view_id, patch }));
    }
}

fn cmd(id: &str, title: &str, mode: CommandMode) -> CommandInfo {
    CommandInfo { id: id.into(), title: title.into(), subtitle: None, icon: None, mode, extension: Some("demo".into()), confirm: None, disabled_by_default: false }
}

fn act(id: u64, title: &str, shortcut: Option<&str>) -> ActionSpec {
    ActionSpec { id, title: title.into(), shortcut: shortcut.map(|s| Shortcut::parse(s).unwrap()), ..Default::default() }
}

fn item(key: &str, title: &str, actions: Vec<ActionSection>) -> ListItem {
    ListItem { key: key.into(), title: title.into(), actions, ..Default::default() }
}

fn section(key: &str, title: Option<&str>, items: Vec<ListItem>) -> Section<ListItem> {
    Section { key: key.into(), title: title.map(String::from), items, ..Default::default() }
}

fn list_view() -> ViewNode {
    ViewNode::List(ListView {
        title: Some("Things".into()),
        sections: vec![section(
            "s",
            None,
            vec![
                item("a", "Alpha", vec![ActionSection { title: None, actions: vec![act(1, "Open", None), act(2, "Copy", None), act(3, "Custom", Some("ctrl+d"))] }]),
                item("b", "Beta", vec![]),
            ],
        )],
        actions: vec![ActionSection { title: Some("Global".into()), actions: vec![act(9, "Refresh", None)] }],
        ..Default::default()
    })
}

fn open_list(t: &mut T) {
    t.select("Hello");
    t.core.activate();
    t.push(1, list_view());
    t.sent();
}

#[test]
fn running_a_command_shows_loading_then_the_view_and_records_history() {
    let mut t = T::new(60);
    t.core.set_query("hel");
    assert_eq!(t.core.item(0).unwrap().title, "Hello");
    t.core.activate();
    assert!(matches!(t.core.screen(), Screen::Loading { .. }));
    assert!(t.core.is_loading());
    assert_eq!(t.sent().len(), 1);
    t.push(1, list_view());
    assert!(matches!(t.core.screen(), Screen::View { title, .. } if title == "Things"));
    assert!(!t.core.is_loading());
    assert_eq!(t.core.navigator().depth(), 2);
    assert_eq!(t.core.db.recent_searches(5), ["hel"]);
}

#[test]
fn primary_secondary_and_custom_shortcuts_invoke_the_right_actions() {
    let mut t = T::new(60);
    open_list(&mut t);
    assert_eq!(t.core.primary_action_title().as_deref(), Some("Open"));
    t.core.activate();
    let enter = |k: &str, ctrl: bool| KeyInput { key: k.into(), ctrl, ..Default::default() };
    assert!(t.core.trigger_shortcut(&enter("enter", true)));
    assert!(t.core.trigger_shortcut(&enter("d", true)));
    assert!(!t.core.trigger_shortcut(&enter("x", true)));
    let ids: Vec<_> = t.sent().into_iter().map(|r| match r { RuntimeRequest::InvokeAction { view_id, action_id } => (view_id, action_id), o => panic!("{o:?}") }).collect();
    assert_eq!(ids, [(1, 1), (1, 2), (1, 3)]);
}

#[test]
fn items_without_own_actions_fall_back_to_global_actions() {
    let mut t = T::new(60);
    open_list(&mut t);
    t.core.select_next(); // Beta has no actions of its own
    t.core.activate(); // enter -> first (global) action
    assert!(matches!(t.sent()[0], RuntimeRequest::InvokeAction { view_id: 1, action_id: 9 }));
}

#[test]
fn action_panel_for_list_items_lists_item_then_global_actions_and_runs_the_selection() {
    let mut t = T::new(60);
    open_list(&mut t);
    assert!(t.core.toggle_panel());
    let p = t.core.panel().unwrap();
    let titles: Vec<_> = p.visible().iter().map(|e| e.title.as_str()).collect();
    assert_eq!(titles, ["Open", "Copy", "Custom", "Refresh"]);
    t.core.panel_mut().unwrap().select_prev(); // wraps to the global action
    t.core.run_panel_selected();
    assert!(t.core.panel().is_none());
    assert!(matches!(t.sent()[0], RuntimeRequest::InvokeAction { view_id: 1, action_id: 9 }));
    assert!(t.core.toggle_panel());
    assert!(!t.core.toggle_panel(), "Ctrl+K again closes the panel");
}

#[test]
fn action_panel_on_root_offers_run_configure_manage_reload_quit() {
    let mut t = T::new(60);
    t.select("Hello");
    assert!(t.core.toggle_panel());
    let titles: Vec<_> = t.core.panel().unwrap().visible().iter().map(|e| e.title.clone()).collect();
    assert_eq!(titles, ["Run", "Configure Extension", "Manage Extensions", "Reload Extensions", "Quit Flux"]);
    t.core.panel_mut().unwrap().select_next(); // Configure Extension
    t.core.run_panel_selected();
    assert!(matches!(&t.sent()[0], RuntimeRequest::RunCommand { command_id } if command_id == "demo:__preferences"));
    // builtin commands have no panel entries for configuration
    t.core.back();
    t.select("Quit Flux");
    t.core.toggle_panel();
    assert!(!t.core.panel().unwrap().visible().iter().any(|e| e.title == "Configure Extension"));
}

#[test]
fn escape_order_is_panel_then_screen_then_search_then_hide() {
    let mut t = T::new(60);
    open_list(&mut t);
    t.core.toggle_panel();
    assert!(t.core.back().is_empty() && t.core.panel().is_none() && !t.core.navigator().is_root());
    assert!(t.core.back().is_empty());
    assert!(t.core.navigator().is_root());
    assert!(matches!(t.sent()[0], RuntimeRequest::ViewClosed { view_id: 1 }));
    t.core.set_query("zz");
    assert!(t.core.back().is_empty());
    assert_eq!(t.core.query(), "");
    assert_eq!(t.core.back(), [Effect::Hide]);
}

#[test]
fn leaving_a_loading_screen_cancels_the_command() {
    let mut t = T::new(60);
    t.select("Hello");
    t.core.activate();
    t.sent();
    t.core.back();
    assert!(matches!(&t.sent()[0], RuntimeRequest::CancelCommand { command_id } if command_id == "demo:hello"));
    assert!(t.core.navigator().is_root());
}

#[test]
fn errors_during_a_transition_return_to_root_with_a_message() {
    let mut t = T::new(60);
    t.select("Hello");
    t.core.activate();
    t.core.on_event(RuntimeEvent::ExtensionError { extension: "demo:hello".into(), message: "boom".into() });
    assert!(t.core.navigator().is_root());
    assert_eq!(t.core.error(), Some("demo:hello: boom"));
    assert_eq!(t.core.logs().last_error("demo").unwrap().message, "boom", "errors are kept per extension");
    t.core.on_event(RuntimeEvent::CommandFinished { command_id: "demo:hello".into() }); // no hide after a failure
    open_list(&mut t);
    t.core.on_event(RuntimeEvent::ExtensionError { extension: "demo".into(), message: "x".into() });
    assert_eq!(t.core.navigator().depth(), 2);
}

#[test]
fn no_view_commands_hide_the_launcher_when_they_finish() {
    let mut t = T::new(60);
    t.select("Sync");
    t.core.activate();
    assert!(matches!(t.core.screen(), Screen::Loading { .. }));
    assert_eq!(t.core.on_event(RuntimeEvent::CommandFinished { command_id: "demo:sync".into() }), [Effect::Hide]);
    assert!(t.core.navigator().is_root());
    assert_eq!(t.core.on_event(RuntimeEvent::CloseLauncher), [Effect::Hide]);
}

#[test]
fn builtin_commands() {
    let mut t = T::new(60);
    t.select("Quit Flux");
    assert_eq!(t.core.activate(), [Effect::Quit]);
    t.select("Reload Extensions");
    assert_eq!(t.core.activate(), [Effect::RescanApps, Effect::Hide]);
    assert!(matches!(t.sent()[0], RuntimeRequest::Reload));
}

#[test]
fn input_screens_submit_their_text() {
    let mut t = T::new(60);
    t.select("Hello");
    t.core.activate();
    t.sent();
    t.push(4, ViewNode::Input(InputView { value: Some("init".into()), secure: true, submit_action: 1, ..Default::default() }));
    assert_eq!(t.core.query(), "init");
    assert!(t.core.is_secure_input());
    t.core.set_query("new value");
    t.core.activate();
    assert!(matches!(&t.sent()[0], RuntimeRequest::SubmitInput { view_id: 4, text } if text == "new value"));
}

#[test]
fn search_history_navigation() {
    let mut t = T::new(60);
    for q in ["one", "two", "three"] {
        t.core.db.record_search(q);
    }
    assert!(t.core.history_prev());
    assert_eq!(t.core.query(), "three");
    assert!(t.core.history_prev() && t.core.history_prev() && t.core.history_prev());
    assert_eq!(t.core.query(), "one", "stops at the oldest");
    assert!(t.core.history_next());
    assert_eq!(t.core.query(), "two");
    t.core.history_next();
    t.core.history_next();
    assert_eq!(t.core.query(), "");
    assert!(!t.core.history_next());
    t.core.set_query("typed");
    assert!(t.core.history_prev() && t.core.query() == "three", "typing restarts navigation");
}

#[test]
fn hidden_state_is_preserved_briefly_and_reset_after_the_timeout() {
    let mut t = T::new(60);
    open_list(&mut t);
    t.core.set_query("alp");
    let t0 = Instant::now();
    t.core.on_hide(t0);
    assert!(!t.core.on_show(t0 + Duration::from_secs(5)));
    assert_eq!((t.core.navigator().depth(), t.core.query()), (2, "alp"), "state preserved");

    t.core.on_hide(t0);
    assert!(t.core.on_show(t0 + Duration::from_secs(61)));
    assert!(t.core.navigator().is_root() && t.core.query().is_empty());
    assert!(matches!(t.sent()[0], RuntimeRequest::ViewClosed { view_id: 1 }), "runtime told to drop the views");
}

#[test]
fn epoch_changes_when_the_core_replaces_the_text() {
    let mut t = T::new(60);
    let e0 = t.core.epoch();
    t.core.set_query("hel"); // user typing must not make the UI reload its text
    assert_eq!(t.core.epoch(), e0);
    t.select("Hello");
    t.core.activate();
    assert_ne!(t.core.epoch(), e0);
}

// ----------------------------------------------------- sections and keys

fn sectioned() -> ViewNode {
    ViewNode::List(ListView {
        sections: vec![
            section("fruit", Some("Fruit"), vec![item("apple", "Apple", vec![]), item("banana", "Banana", vec![])]),
            section("veg", Some("Vegetables"), vec![item("carrot", "Carrot", vec![]), item("beet", "Beet", vec![])]),
        ],
        ..Default::default()
    })
}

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

// ------------------------------------------------------------------ grid

fn grid(n: usize) -> ViewNode {
    ViewNode::Grid(GridView {
        columns: Some(3),
        sections: vec![Section {
            key: "g".into(),
            title: Some("Pics".into()),
            items: (0..n).map(|i| GridItem { key: i.to_string(), title: Some(format!("p{i}")), actions: vec![ActionSection { title: None, actions: vec![act(i as u64 + 1, "Open", None)] }], ..Default::default() }).collect(),
            ..Default::default()
        }],
        ..Default::default()
    })
}

#[test]
fn grid_arrows_move_in_two_dimensions_and_actions_follow_the_cell() {
    let mut t = T::new(60);
    open_list(&mut t);
    t.core.on_event(RuntimeEvent::Nav(NavEvent::Replace { old_view_id: 1, view_id: 2, view: grid(8) }));
    let m = t.core.model();
    assert_eq!(m.layout.as_ref().unwrap().cols, 3, "forced columns win over the measured width");
    assert!(matches!(m.rows[0], DisplayRow::Header { .. }) && matches!(m.rows[1], DisplayRow::GridRow { start: 0, len: 3 }));
    t.core.set_grid_columns(5);
    assert_eq!(t.core.model().layout.as_ref().unwrap().cols, 3);
    t.core.select_right();
    t.core.select_down();
    assert_eq!(t.core.selected(), 4);
    t.core.select_down();
    assert_eq!(t.core.selected(), 7, "short last row clamps to its last cell");
    t.core.select_up();
    t.core.select_left();
    assert_eq!(t.core.selected(), 3);
    assert_eq!(t.core.cell(3).unwrap().title.as_deref(), Some("p3"));
    t.sent();
    t.core.activate();
    assert!(matches!(t.sent()[0], RuntimeRequest::InvokeAction { view_id: 2, action_id: 4 }), "enter runs the primary action of the selected cell");
    t.core.select_first();
    t.core.select_last();
    assert_eq!(t.core.selected(), 7);
}

#[test]
fn grid_columns_follow_the_measured_width_when_not_forced() {
    let mut t = T::new(60);
    open_list(&mut t);
    let ViewNode::Grid(mut g) = grid(10) else { panic!() };
    g.columns = None;
    t.core.on_event(RuntimeEvent::Nav(NavEvent::Replace { old_view_id: 1, view_id: 2, view: ViewNode::Grid(g) }));
    t.core.set_grid_columns(4);
    assert_eq!(t.core.model().layout.as_ref().unwrap().cols, 4);
    t.core.set_selected(5);
    t.core.set_grid_columns(2);
    assert_eq!(t.core.selected_key().as_deref(), Some("5"), "the same cell stays selected after a relayout");
}

// ---------------------------------------------------------------- confirm

#[test]
fn destructive_actions_ask_before_running_from_shortcuts_and_the_panel() {
    let mut t = T::new(60);
    open_list(&mut t);
    let mut kill = act(5, "Kill", Some("ctrl+x"));
    kill.style = ActionStyle::Destructive;
    kill.confirm = Some(Confirm { title: "Kill it?".into(), message: Some("This cannot be undone".into()) });
    let v = ViewNode::List(ListView { sections: vec![section("s", None, vec![item("p", "Proc", vec![ActionSection { title: None, actions: vec![act(4, "Open", None), kill] }])])], ..Default::default() });
    t.core.on_event(RuntimeEvent::Nav(NavEvent::Replace { old_view_id: 1, view_id: 2, view: v }));
    t.sent();

    assert!(t.core.trigger_shortcut(&KeyInput { key: "x".into(), ctrl: true, ..Default::default() }));
    assert!(t.sent().is_empty(), "nothing runs before the answer");
    let c = t.core.confirmation().unwrap();
    assert_eq!((c.title.as_str(), c.destructive), ("Kill it?", true));
    t.core.back(); // Esc cancels, and does not navigate
    assert!(t.core.confirmation().is_none() && t.core.navigator().depth() == 2);
    assert!(t.sent().is_empty());

    t.core.toggle_panel();
    t.core.panel_mut().unwrap().select_next(); // Kill
    t.core.run_panel_selected();
    assert!(t.core.confirmation().is_some() && t.sent().is_empty());
    t.core.activate(); // Enter confirms
    assert!(matches!(t.sent()[0], RuntimeRequest::InvokeAction { view_id: 2, action_id: 5 }));
    assert!(t.core.confirmation().is_none());
}

// ------------------------------------------------------------------ forms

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

// ----------------------------------------------------------------- detail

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

// ------------------------------------------------------------- management

fn info(name: &str, status: ExtensionStatus, enabled: bool, source: ExtensionSource) -> ExtensionInfo {
    ExtensionInfo {
        name: name.into(),
        title: name.to_uppercase(),
        version: "1.0.0".into(),
        description: None,
        author: None,
        license: None,
        dir: format!("/ext/{name}"),
        source,
        enabled,
        status,
        permissions: vec![],
        allowed_hosts: vec![],
        commands: vec![],
        isolation: String::new(),
        revoked_permissions: vec![],
    }
}

fn open_manage(t: &mut T, infos: Vec<ExtensionInfo>) {
    t.core.on_event(RuntimeEvent::ExtensionsChanged(infos));
    t.select("Manage Extensions");
    t.core.activate();
    t.sent();
}

fn run_action(t: &mut T, title: &str) -> Vec<Effect> {
    t.core.toggle_panel();
    let p = t.core.panel_mut().unwrap();
    let idx = p.visible().iter().position(|e| e.title == title).unwrap_or_else(|| panic!("no action {title}"));
    for _ in 0..idx {
        p.select_next();
    }
    let e = t.core.run_panel_selected();
    t.core.confirm_accept().into_iter().chain(e).collect()
}

#[test]
fn manage_extensions_lists_toggles_reloads_and_updates_in_place() {
    let mut t = T::new(60);
    open_manage(&mut t, vec![info("a", ExtensionStatus::Loaded, true, ExtensionSource::Dev), info("b", ExtensionStatus::Disabled, false, ExtensionSource::Dev)]);
    assert!(matches!(t.core.screen(), Screen::View { title, .. } if title == "Manage Extensions"));
    assert_eq!(t.titles(), ["A", "B"]);
    t.select("B");
    run_action(&mut t, "Enable");
    assert!(t.core.db.extension_enabled("b"), "persisted");
    assert!(matches!(&t.sent()[..], [RuntimeRequest::SetEnabled { name, enabled: true }] if name == "b"));

    run_action(&mut t, "Reload");
    assert!(matches!(&t.sent()[..], [RuntimeRequest::ReloadExtension { name }] if name == "b"));

    // the runtime reports the new state: the open list is patched, the selection stays on "B"
    t.core.on_event(RuntimeEvent::ExtensionsChanged(vec![
        info("a", ExtensionStatus::Loaded, true, ExtensionSource::Dev),
        info("b", ExtensionStatus::Loaded, true, ExtensionSource::Dev),
        info("c", ExtensionStatus::Invalid { errors: vec!["bad".into()] }, true, ExtensionSource::Dev),
    ]));
    assert_eq!(t.titles(), ["A", "B", "C"]);
    assert_eq!(t.core.selected_key().as_deref(), Some("b"));
    t.select("C");
    assert!(t.core.toggle_panel());
    assert!(t.core.panel().unwrap().visible().iter().any(|e| e.title == "Show Errors"));
    t.core.close_panel();
    t.sent();
    run_action(&mut t, "Disable"); // actions of the *new* tree are the ones wired
    assert!(matches!(&t.sent()[..], [RuntimeRequest::SetEnabled { name, enabled: false }] if name == "c"));
}

#[test]
fn manage_extensions_details_logs_errors_and_file_effects() {
    let mut t = T::new(60);
    t.core.on_event(RuntimeEvent::Log { extension: "a".into(), level: LogLevel::Info, message: "hello from a".into() });
    t.core.on_event(RuntimeEvent::ExtensionError { extension: "a:cmd".into(), message: "boom".into() });
    open_manage(&mut t, vec![info("a", ExtensionStatus::Crashed { message: "restarted".into() }, true, ExtensionSource::Dev)]);

    run_action(&mut t, "Show Logs");
    let Screen::View { node: ViewNode::Detail(d), title, .. } = t.core.screen() else { panic!() };
    assert_eq!(title, "a: logs");
    let DetailBlock::Markdown(md) = &d.blocks[0] else { panic!() };
    assert!(md.contains("hello from a") && md.contains("ERROR boom"), "{md}");
    t.core.back();

    run_action(&mut t, "Show Errors");
    let Screen::View { node: ViewNode::Detail(d), .. } = t.core.screen() else { panic!() };
    let DetailBlock::Markdown(md) = &d.blocks[0] else { panic!() };
    assert!(md.contains("restarted") && md.contains("boom"));
    t.core.back();

    run_action(&mut t, "Show Details");
    assert!(matches!(t.core.screen(), Screen::View { node: ViewNode::Detail(_), .. }));
    t.core.back();

    assert_eq!(run_action(&mut t, "Open Folder"), [Effect::OpenPath("/ext/a".into())]);
    assert_eq!(run_action(&mut t, "Copy Path"), [Effect::CopyText("/ext/a".into())]);
    assert!(t.sent().iter().all(|r| matches!(r, RuntimeRequest::ViewClosed { .. })), "native screens never reach the extension runtime");
}

#[test]
fn removing_an_installed_extension_asks_first_and_reloads() {
    let dir = tempfile::tempdir().unwrap();
    let mut t = T::new(60);
    let installed = dir.path().join("installed");
    std::fs::create_dir_all(installed.join("gone/commands")).unwrap();
    std::fs::write(installed.join("gone/manifest.lua"), "return { name='gone', commands={{name='hi'}} }").unwrap();
    std::fs::write(installed.join("gone/commands/hi.lua"), "function main() end").unwrap();
    t.core.manager = Some(Manager::new(installed.clone(), t.core.db.clone()));
    open_manage(&mut t, vec![info("gone", ExtensionStatus::Loaded, true, ExtensionSource::Installed), info("dev", ExtensionStatus::Loaded, true, ExtensionSource::Dev)]);

    t.select("DEV");
    t.core.toggle_panel();
    assert!(!t.core.panel().unwrap().visible().iter().any(|e| e.title == "Remove Extension"), "development folders are never removed by the launcher");
    t.core.close_panel();

    t.select("GONE");
    t.core.toggle_panel();
    let p = t.core.panel_mut().unwrap();
    while p.current().unwrap().title != "Remove Extension" {
        p.select_next();
    }
    t.core.run_panel_selected();
    assert!(installed.join("gone").exists(), "nothing is deleted before the confirmation");
    assert_eq!(t.core.confirmation().unwrap().title, "Remove GONE?");
    t.core.confirm_accept();
    assert!(!installed.join("gone").exists());
    assert!(t.sent().iter().any(|r| matches!(r, RuntimeRequest::Reload)));
}

#[test]
fn the_extension_can_clear_the_search_text() {
    let mut t = T::new(60);
    open_list(&mut t);
    t.core.set_query("alp");
    assert_eq!(t.titles(), ["Alpha"]);
    let e0 = t.core.epoch();
    t.core.on_event(RuntimeEvent::Nav(NavEvent::SetSearch { view_id: 1, text: String::new() }));
    assert_eq!(t.core.query(), "");
    assert_eq!(t.titles(), ["Alpha", "Beta"], "the new folder shows everything");
    assert_ne!(t.core.epoch(), e0, "the UI reloads its text field");
}

#[test]
fn live_updates_do_not_close_the_action_panel_or_a_confirmation() {
    let mut t = T::new(60);
    open_list(&mut t);
    let v1 = list_view();
    let ViewNode::List(mut l) = v1.clone() else { panic!() };
    l.sections[0].items[1].title = "Beta 2".into();
    let v2 = ViewNode::List(l);
    assert!(t.core.toggle_panel());
    t.update(1, &v1, &v2);
    assert!(t.core.panel().is_some(), "a refresh must not dismiss the panel");
    t.core.run_panel_selected();
    assert!(matches!(t.sent().last(), Some(RuntimeRequest::InvokeAction { view_id: 1, action_id: 1 })), "the action still targets the item it was opened for");
    // real navigation does close it
    t.core.toggle_panel();
    t.core.on_event(RuntimeEvent::Nav(NavEvent::Push { view_id: 2, view: list_view() }));
    assert!(t.core.panel().is_none());
}

// ------------------------------------------------------------ extension lifecycle

#[test]
fn reloading_an_extension_closes_its_open_screens() {
    let mut t = T::new(60);
    t.push(7, sectioned());
    assert!(!t.core.navigator().is_root());
    t.core.on_event(RuntimeEvent::ExtensionReloaded { extension: "demo".into(), generation: 1, views: vec![7] });
    assert!(t.core.navigator().is_root(), "the stale screen is gone");
    assert!(t.core.error().is_some_and(|e| e.contains("demo") && e.contains("reloaded")));
}

#[test]
fn a_crash_closes_screens_and_loading_placeholders_of_that_extension_only() {
    let mut t = T::new(60);
    t.push(7, sectioned()); // another extension's screen (not in the crash list)
    t.core.on_event(RuntimeEvent::ExtensionCrashed { extension: "other".into(), generation: 1, reason: "boom".into(), views: vec![99] });
    assert!(!t.core.navigator().is_root(), "unrelated screens stay");
    t.core.on_event(RuntimeEvent::ExtensionCrashed { extension: "demo".into(), generation: 1, reason: "boom".into(), views: vec![7] });
    assert!(t.core.navigator().is_root());
}

#[test]
fn a_cancelled_command_drops_its_loading_screen() {
    let mut t = T::new(60);
    t.core.run_command("demo:hello");
    assert!(matches!(t.core.screen(), Screen::Loading { .. }));
    t.core.on_event(RuntimeEvent::CommandCancelled { command_id: "demo:hello".into() });
    assert!(t.core.navigator().is_root());
}

// ------------------------------------------------------------ permissions in Manage Extensions

#[test]
fn the_details_screen_offers_to_revoke_and_restore_permissions() {
    let mut i = info("a", ExtensionStatus::Loaded, true, ExtensionSource::Dev);
    i.permissions = vec!["network".into(), "clipboard.write".into(), "credentials.read".into()];
    i.revoked_permissions = vec!["process.execute".into()];
    let n = manage::info_detail(&i);
    let ViewNode::Detail(d) = &n.node else { panic!() };
    let titles: Vec<&str> = d.actions.iter().flat_map(|s| s.actions.iter().map(|a| a.title.as_str())).collect();
    assert!(titles.contains(&"Revoke network") && titles.contains(&"Revoke clipboard.write") && titles.contains(&"Restore process.execute"), "{titles:?}");
    assert!(!titles.iter().any(|t| t.contains("credentials")), "implicit credentials are not offered");
    assert_eq!(d.actions[0].actions[0].title, "Reload", "the primary action (Enter) is harmless");
    let revoke = d.actions.iter().flat_map(|s| &s.actions).find(|a| a.title == "Revoke network").unwrap();
    assert!(revoke.confirm.is_some(), "taking a permission away is confirmed");
}

#[test]
fn revoking_from_the_ui_writes_permissions_toml_and_reloads_the_extension() {
    let mut t = T::new(60);
    let dir = tempfile::tempdir().unwrap();
    t.core.config_dir = dir.path().to_path_buf();
    let mut i = info("demo", ExtensionStatus::Loaded, true, ExtensionSource::Dev);
    i.permissions = vec!["network".into()];
    t.core.on_event(RuntimeEvent::ExtensionsChanged(vec![i.clone()]));
    t.core.push_native_for_test(&i);
    let (view_id, action_id) = t.core.native_action_for_test("Revoke network").expect("the action exists");
    t.core.run_native_for_test(view_id, action_id);
    let text = std::fs::read_to_string(dir.path().join("permissions.toml")).unwrap();
    assert!(text.contains("[extensions.demo]") && text.contains("network"), "{text}");
    assert!(t.sent().iter().any(|r| matches!(r, RuntimeRequest::ReloadExtension { name } if name == "demo")));
}

fn firefox() -> AppEntry {
    AppEntry {
        id: "firefox.desktop".into(),
        name: "Firefox".into(),
        comment: Some("Browse the web".into()),
        icon: None,
        exec: vec!["firefox".into()],
        terminal: false,
        path: "/usr/share/applications/firefox.desktop".into(),
        actions: vec![AppAction { name: "New Private Window".into(), exec: vec!["firefox".into(), "--private-window".into()] }],
        keywords: vec![],
    }
}

#[test]
fn apps_are_listed_on_open_and_found_by_search() {
    let mut t = T::new(60);
    t.core.set_apps(vec![firefox()]);
    assert!(t.core.search("").iter().any(|c| c.id == "app:firefox.desktop"), "apps are listed before anything is typed");
    assert_eq!(t.core.search("fire")[0].id, "app:firefox.desktop");
    t.core.set_query("fire");
    assert_eq!(t.core.item(0).unwrap().title, "Firefox");
    assert_eq!(t.core.primary_action_title().as_deref(), Some("Open"));
}

#[test]
fn enter_on_an_app_launches_it_and_hides_without_touching_the_runtime() {
    let mut t = T::new(60);
    t.core.set_apps(vec![firefox()]);
    t.core.set_query("firefox");
    let effects = t.core.activate();
    assert!(matches!(&effects[0], Effect::LaunchApp { app, action: None } if app.id == "firefox.desktop"));
    assert_eq!(effects[1], Effect::Hide);
    assert!(t.sent().is_empty());
}

#[test]
fn action_panel_for_an_app_offers_open_and_its_desktop_actions() {
    let mut t = T::new(60);
    t.core.set_apps(vec![firefox()]);
    t.core.set_query("firefox");
    assert!(t.core.toggle_panel());
    let titles: Vec<_> = t.core.panel().unwrap().visible().iter().map(|e| e.title.clone()).collect();
    assert_eq!(titles, ["Open", "New Private Window"], "only the app's own actions");
    t.core.panel_mut().unwrap().select_next();
    let effects = t.core.run_panel_selected();
    assert!(matches!(&effects[0], Effect::LaunchApp { action: Some(0), .. }));
}

#[test]
fn reloading_rescans_the_apps() {
    let mut t = T::new(60);
    assert!(t.core.run_command("builtin:reload").contains(&Effect::RescanApps));
}

fn gimp() -> AppEntry {
    AppEntry { id: "gimp.desktop".into(), name: "GIMP".into(), path: "/usr/share/applications/gimp.desktop".into(), exec: vec!["gimp".into()], ..firefox() }
}

fn open_settings_applications(t: &mut T) {
    t.select("Settings");
    t.core.activate();
    t.core.activate(); // Settings > Applications
    assert!(matches!(t.core.screen(), Screen::View { title, .. } if title == "Applications"));
}

#[test]
fn hiding_an_app_in_settings_removes_it_from_the_root_and_showing_restores_it() {
    let mut t = T::new(60);
    t.core.set_apps(vec![firefox(), gimp()]);
    open_settings_applications(&mut t);
    assert_eq!(t.core.item_count(), 2);
    t.core.set_selected(0); // Firefox (alphabetical)
    t.core.activate(); // the only action: Hide
    assert!(t.core.search("").iter().all(|c| c.id != "app:firefox.desktop"));
    assert!(t.core.search("gimp").iter().any(|c| c.id == "app:gimp.desktop"));
    assert_eq!(t.core.item_count(), 2, "hidden apps stay listed in Settings");
    assert_eq!(t.core.item(0).unwrap().accessories.len(), 1, "with a Hidden tag");
    t.core.activate(); // now: Show
    assert!(t.core.search("").iter().any(|c| c.id == "app:firefox.desktop"));
}

#[test]
fn reopening_selects_the_first_result_again() {
    let mut t = T::new(60);
    t.core.set_apps(vec![firefox(), gimp()]);
    t.core.set_selected(2);
    assert_eq!(t.core.selected(), 2);
    let now = Instant::now();
    t.core.on_hide(now);
    t.core.on_show(now);
    assert_eq!(t.core.selected(), 0);
}

#[test]
fn launching_moves_an_app_to_the_top_of_the_empty_search() {
    let mut t = T::new(60);
    t.core.set_apps(vec![firefox(), gimp()]);
    t.core.set_query("gimp");
    t.core.activate();
    t.core.set_query("");
    assert_eq!(t.core.search("")[0].id, "app:gimp.desktop");
}

#[test]
fn reopening_clears_the_root_search_even_within_the_reset_window() {
    let mut t = T::new(60);
    t.core.set_apps(vec![firefox(), gimp()]);
    t.core.set_query("gimp");
    let now = Instant::now();
    t.core.on_hide(now);
    assert!(!t.core.on_show(now), "not a full reset");
    assert_eq!(t.core.query(), "");
    assert_eq!(t.core.selected(), 0);
}

#[test]
fn settings_can_reset_the_usage_history() {
    let mut t = T::new(60);
    t.core.set_apps(vec![firefox(), gimp()]);
    t.core.set_query("gimp");
    t.core.activate(); // gimp now ranks first
    t.core.on_show(Instant::now());
    assert_eq!(t.core.search("")[0].id, "app:gimp.desktop");
    t.select("Settings");
    t.core.activate();
    t.select("Reset Usage History");
    t.core.activate(); // asks for confirmation
    assert!(t.core.confirmation().is_some());
    t.core.confirm_accept();
    let ids: Vec<_> = t.core.search("").into_iter().map(|c| c.id).collect();
    let pos = |id: &str| ids.iter().position(|i| i == id).unwrap();
    assert!(pos("app:firefox.desktop") < pos("app:gimp.desktop"), "alphabetical again");
}

#[test]
fn turning_the_history_off_stops_recording_and_ranking_by_it() {
    let mut t = T::new(60);
    t.core.set_apps(vec![firefox(), gimp()]);
    t.select("Settings");
    t.core.activate();
    t.select("Usage History");
    t.core.activate(); // Disable
    assert_eq!(t.core.item(1).unwrap().accessories[0].tag.as_ref().unwrap().text, "Off");
    t.core.back(); // to the root
    t.core.set_query("gimp");
    t.core.activate();
    t.core.set_query("");
    let ids: Vec<_> = t.core.search("").into_iter().map(|c| c.id).collect();
    let pos = |id: &str| ids.iter().position(|i| i == id).unwrap();
    assert!(pos("app:firefox.desktop") < pos("app:gimp.desktop"), "launches are not remembered while off");
    assert!(t.core.db.history().iter().all(|(id, ..)| id != "app:gimp.desktop"));
}

fn type_slowly(t: &mut T, text: &str) {
    let mut typed = String::new();
    for c in text.chars() {
        typed.push(c);
        t.core.set_query(&typed);
    }
}

#[test]
fn a_calculation_shows_its_result_first_and_enter_copies_it() {
    let mut t = T::new(60);
    t.core.set_apps(vec![firefox()]);
    t.core.set_query("2+2");
    let first = t.core.item(0).unwrap();
    assert_eq!((first.title.as_str(), first.subtitle.as_deref()), ("4", Some("2+2")));
    assert!(first.card);
    assert_eq!(t.core.selected(), 0);
    assert_eq!(t.core.primary_action_title().as_deref(), Some("Copy"));
    let effects = t.core.activate();
    assert_eq!(effects, [Effect::CopyText("4".into()), Effect::Hide]);
    assert!(t.sent().is_empty());
}

#[test]
fn lone_numbers_names_and_incomplete_expressions_show_no_result() {
    let mut t = T::new(60);
    t.core.set_apps(vec![firefox()]);
    for q in ["42", "pi", "e", "2+", "firefox", "1/0"] {
        t.core.set_query(q);
        assert!(!(0..t.core.item_count()).any(|i| t.core.item(i).unwrap().key == "calc:result"), "{q}");
    }
    assert!(t.core.calc_history_is_empty());
}

#[test]
fn calculator_panel_offers_both_copies() {
    let mut t = T::new(60);
    t.core.set_query("2*3");
    assert!(t.core.toggle_panel());
    let titles: Vec<_> = t.core.panel().unwrap().visible().iter().map(|e| e.title.clone()).collect();
    assert_eq!(titles, ["Copy Result", "Copy Expression", "Copy Expression and Result"]);
    t.core.panel_mut().unwrap().select_next();
    assert_eq!(t.core.run_panel_selected(), [Effect::CopyText("2*3".into()), Effect::Hide]);
    assert!(t.core.toggle_panel());
    t.core.panel_mut().unwrap().select_next();
    t.core.panel_mut().unwrap().select_next();
    assert_eq!(t.core.run_panel_selected(), [Effect::CopyText("2*3 = 6".into()), Effect::Hide]);
}

fn saved(t: &T) -> Vec<String> {
    t.core.db.calc_history(10).into_iter().map(|(e, ..)| e).collect()
}

#[test]
fn only_the_final_calculation_is_saved_not_the_steps_on_the_way() {
    let mut t = T::new(60);
    type_slowly(&mut t, "10 * 10");
    assert!(saved(&t).is_empty(), "nothing reaches the history while typing");
    t.core.on_hide(Instant::now());
    assert_eq!(saved(&t), ["10 * 10"], "10 * 1 was only a step");
}

#[test]
fn an_incomplete_continuation_keeps_the_pending_calculation_and_fixing_it_saves_the_final_one() {
    let mut t = T::new(60);
    type_slowly(&mut t, "10 * 10 +");
    assert!(saved(&t).is_empty());
    t.core.set_query("10 * 10");
    t.core.set_query("10 * 1"); // corrected: the final one is what stays
    t.core.on_hide(Instant::now());
    assert_eq!(saved(&t), ["10 * 1"]);
}

#[test]
fn changing_to_another_calculation_or_clearing_saves_the_previous_one() {
    let mut t = T::new(60);
    type_slowly(&mut t, "2+3*4");
    t.core.set_query(""); // moved on
    assert_eq!(saved(&t), ["2+3*4"]);
    type_slowly(&mut t, "9-1");
    type_slowly(&mut t, "");
    t.core.set_query("5*5"); // unrelated to 9-1
    assert_eq!(saved(&t), ["9-1", "2+3*4"]);
    t.core.on_hide(Instant::now());
    assert_eq!(saved(&t), ["5*5", "9-1", "2+3*4"]);
}

#[test]
fn opening_the_calculator_history_shows_the_calculation_still_pending() {
    let mut t = T::new(60);
    type_slowly(&mut t, "6*7");
    assert!(saved(&t).is_empty());
    t.core.run_command("builtin:calculator");
    assert_eq!(t.core.item_count(), 1);
    assert_eq!(t.core.item(0).unwrap().subtitle.as_deref(), Some("6*7"));
}

#[test]
fn history_off_records_no_calculations() {
    let mut t = T::new(60);
    t.core.history_enabled = false;
    type_slowly(&mut t, "2+2");
    assert!(t.core.calc_history_is_empty());
}

#[test]
fn emoji_grid_opens_filters_and_copies() {
    let mut t = T::new(60);
    t.select("Search Emojis");
    t.core.activate();
    assert!(t.core.grid_geometry().is_some(), "the emoji picker is a grid");
    let all = t.core.item_count();
    assert!(all > 1000);
    t.core.set_query("heart eyes");
    assert!(t.core.item_count() < all);
    let cell = t.core.cell(0).expect("a match");
    assert!(cell.title.as_deref().unwrap_or_default().contains("heart"));
    let glyph = match &cell.content {
        GridContent::Text(g) => g.clone(),
        other => panic!("emojis are text cells, got {other:?}"),
    };
    assert_eq!(t.core.activate(), [Effect::CopyText(glyph), Effect::Hide]);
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
    assert_eq!(header(&t), None, "the root says nothing when idle, and never a count");
    t.core.set_query("Docs");
    assert_eq!(header(&t).as_deref(), Some("Results"), "the root heads what it found");
    t.core.set_query("");

    quicklink_row(&mut t, "Docs");
    t.core.set_query("");
    assert_eq!(header(&t).as_deref(), Some("2 entries"));
    t.core.set_query("gh");
    assert_eq!(header(&t).as_deref(), Some("Results"));
}

#[test]
fn nothing_is_pinnable_on_the_root() {
    let mut t = T::new(60);
    assert_eq!(t.core.selected_pinned(), None);
    assert!(!t.core.toggle_pin());
}

fn shell_titles(t: &T) -> Vec<String> {
    (0..t.core.item_count()).filter_map(|i| t.core.item(i)).map(|i| i.title).collect()
}

fn shell_history(commands: &[&str]) -> shell::History {
    shell::History { shell: "Zsh".into(), entries: commands.iter().map(|c| shell::Entry { command: c.to_string(), at: None }).collect(), utc_offset: 0 }
}

#[test]
fn shell_history_loads_filters_runs_and_copies_only_what_is_in_it() {
    let mut t = T::new(60);
    t.select("Search Shell History");
    assert_eq!(t.core.activate(), [Effect::LoadShellHistory], "opening asks for the history to be read");
    assert_eq!(t.core.item_count(), 0);

    t.core.set_shell_history(shell_history(&["git status", "cargo test", "git stash"]));
    assert_eq!(shell_titles(&t), ["git status", "cargo test", "git stash"]);
    assert_eq!(t.core.primary_action_title().as_deref(), Some("Run Command"));

    t.core.set_query("git st");
    assert_eq!(shell_titles(&t), ["git status", "git stash"], "no row to run what was typed");
    t.core.set_query("nothing like this");
    assert_eq!(t.core.item_count(), 0, "a command that is not in the history cannot be run");

    t.core.set_query("git stat");
    let effects = t.core.activate();
    assert!(matches!(effects.as_slice(), [Effect::ExecShell { command, .. }] if command == "git status"), "Enter runs it and shows the output: {effects:?}");
    assert!(matches!(t.core.top_node(), Some(ViewNode::Detail(_))), "on the output screen");
    t.core.back();

    t.core.set_query("git stat");
    assert!(t.core.trigger_shortcut(&KeyInput { key: "enter".into(), ctrl: true, ..Default::default() }));
    assert_eq!(t.core.take_effects(), [Effect::RunShell("git status".into()), Effect::Hide], "Ctrl+Enter starts it detached");

    t.core.set_query("");
    t.core.set_selected(1);
    assert!(t.core.toggle_panel());
    let titles: Vec<_> = t.core.panel().unwrap().visible().iter().map(|e| e.title.clone()).collect();
    assert_eq!(titles, ["Run Command", "Run in Background", "Copy Command", "Show Detail"], "the item's own actions, then the screen's");
    t.core.panel_mut().unwrap().select_next();
    t.core.panel_mut().unwrap().select_next();
    assert_eq!(t.core.run_panel_selected(), [Effect::CopyText("cargo test".into()), Effect::Hide]);
}

fn output_of(text: &str, code: i32) -> ShellOutput {
    ShellOutput { text: text.into(), code: Some(code), timed_out: false, truncated: false }
}

fn detail_markdown(t: &T) -> String {
    match t.core.top_node() {
        Some(ViewNode::Detail(DetailView { blocks, .. })) => match &blocks[0] {
            DetailBlock::Markdown(m) => m.clone(),
            _ => panic!(),
        },
        other => panic!("expected the output screen, got {other:?}"),
    }
}

#[test]
fn execute_shell_command_runs_what_is_typed_and_shows_the_output() {
    let mut t = T::new(60);
    t.select("Execute Shell Command");
    assert!(t.core.activate().is_empty(), "opening runs nothing");
    assert_eq!(t.core.item_count(), 0, "nothing typed, nothing to run");

    t.core.set_query("echo hi");
    assert_eq!(shell_titles(&t), ["Execute \u{201c}echo hi\u{201d}"]);
    assert_eq!(t.core.primary_action_title().as_deref(), Some("Execute"));
    let effects = t.core.activate();
    let [Effect::ExecShell { view, command }] = effects.as_slice() else { panic!("{effects:?}") };
    assert_eq!(command, "echo hi");
    assert_eq!(detail_markdown(&t), "```\n$ echo hi\n```", "the command shows while it runs");
    assert!(matches!(t.core.top_node(), Some(ViewNode::Detail(d)) if d.is_loading), "loading until the output arrives");

    t.core.set_shell_output(*view, "echo hi", output_of("hi", 0));
    assert_eq!(detail_markdown(&t), "```\n$ echo hi\nhi\n```");
    assert_eq!(t.core.primary_action_title().as_deref(), Some("Copy to Clipboard"));
    assert_eq!(t.core.activate(), [Effect::CopyText("hi".into()), Effect::Hide]);

    // Run Again redoes it on the same screen
    assert!(t.core.toggle_panel());
    let titles: Vec<_> = t.core.panel().unwrap().visible().iter().map(|e| e.title.clone()).collect();
    assert_eq!(titles, ["Copy to Clipboard", "Copy Command", "Run Again", "Run in Background"]);
    t.core.panel_mut().unwrap().select_next();
    t.core.panel_mut().unwrap().select_next();
    assert_eq!(t.core.run_panel_selected(), [Effect::ExecShell { view: *view, command: "echo hi".into() }]);
    assert_eq!(detail_markdown(&t), "```\n$ echo hi\n```", "running again");
    t.core.set_shell_output(*view, "echo hi", output_of("hi again", 1));
    assert!(detail_markdown(&t).ends_with("_Exit code 1_"));
}

#[test]
fn an_output_that_arrives_after_leaving_the_screen_is_dropped() {
    let mut t = T::new(60);
    t.select("Execute Shell Command");
    t.core.activate();
    t.core.set_query("sleep 1");
    let effects = t.core.activate();
    let [Effect::ExecShell { view, .. }] = effects.as_slice() else { panic!("{effects:?}") };
    t.core.back();
    t.core.set_shell_output(*view, "sleep 1", output_of("", 0));
    assert_eq!(t.core.query(), "sleep 1", "still on the typing screen, untouched");
    assert_eq!(shell_titles(&t), ["Execute \u{201c}sleep 1\u{201d}"]);
}

#[test]
fn shell_history_detail_is_toggled_by_ctrl_d_and_the_panel_and_remembered() {
    let mut t = T::new(60);
    t.select("Search Shell History");
    t.core.activate();
    let entries = vec![
        shell::Entry { command: "FOO=1 cargo test".into(), at: Some(1_719_664_199) },
        shell::Entry { command: "ls".into(), at: None },
    ];
    t.core.set_shell_history(shell::History { shell: "Zsh".into(), entries, utc_offset: -3 * 3600 });
    assert!(!t.core.shows_item_detail());
    assert!(t.core.item_detail().is_none());

    assert!(t.core.trigger_shortcut(&KeyInput { key: "d".into(), ctrl: true, ..Default::default() }));
    assert!(t.core.shows_item_detail());
    let d = t.core.item_detail().expect("the selected command has a detail");
    assert!(matches!(&d.items[..], [DetailItem::Markdown(_)]));
    assert_eq!(d.metadata[0], MetaItem::Label { title: "Time".into(), text: "2024-06-29 09:29:59".into(), icon: None });
    assert_eq!(d.metadata[1], MetaItem::TagList { title: "CLI".into(), tags: vec![Tag { text: "cargo".into(), color: None }] });

    t.core.set_selected(1);
    assert_eq!(t.core.item_detail().unwrap().metadata.len(), 2, "the detail follows the selection");
    t.core.set_query("zzz");
    assert!(t.core.shows_item_detail() && t.core.item_detail().is_none(), "nothing selected, nothing to show");
    t.core.set_query("");

    assert!(t.core.toggle_panel());
    let titles: Vec<_> = t.core.panel().unwrap().visible().iter().map(|e| e.title.clone()).collect();
    assert_eq!(titles.last().map(String::as_str), Some("Hide Detail"));
    t.core.panel_mut().unwrap().select_prev(); // wraps to the last action
    t.core.run_panel_selected();
    assert!(!t.core.shows_item_detail());

    t.core.trigger_shortcut(&KeyInput { key: "d".into(), ctrl: true, ..Default::default() });
    assert_eq!(t.core.db.setting(SETTING_SHELL_DETAIL).as_deref(), Some("on"), "the choice is stored");
    t.core.back();
    t.select("Search Shell History");
    t.core.activate();
    assert!(t.core.shows_item_detail(), "and used the next time the screen opens");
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
                item("a", vec![DetailBlock::Markdown("# Title".into()), DetailBlock::ProgressBar { value: Some(0.25), label: Some("Copying".into()) }, DetailBlock::LoadingIndicator { label: None }]),
                item("b", vec![]),
            ],
            ..Default::default()
        }],
        ..Default::default()
    });
    t.core.on_event(RuntimeEvent::Nav(NavEvent::Replace { old_view_id: 1, view_id: 2, view }));
    let d = t.core.item_detail().expect("the first item is selected");
    assert!(matches!(&d.items[..], [DetailItem::Markdown(_), DetailItem::ProgressBar { value: Some(v), label: Some(l) }, DetailItem::Loading { label: None }] if *v == 0.25 && l == "Copying"));
    t.core.select_next();
    assert!(t.core.item_detail().unwrap().items.is_empty(), "an item without blocks leaves the panel empty");
}

#[test]
fn the_shell_history_row_on_the_root_has_a_dark_icon_tile() {
    let mut t = T::new(60);
    t.core.set_query("shell");
    let shell = (0..t.core.item_count()).filter_map(|i| t.core.item(i)).find(|i| i.title == "Search Shell History").expect("the command is listed");
    assert_eq!(shell.icon.and_then(|i| i.tint).as_deref(), Some("#2e2e38"));
}

#[test]
fn shell_history_that_arrives_late_keeps_the_search() {
    let mut t = T::new(60);
    t.select("Search Shell History");
    t.core.activate();
    t.core.set_query("ls");
    t.core.set_shell_history(shell_history(&["ls -la", "pwd"]));
    assert_eq!(shell_titles(&t), ["ls -la"]);
}

#[test]
fn calculator_history_lists_copies_deletes_and_clears() {
    let mut t = T::new(60);
    type_slowly(&mut t, "2+2");
    t.core.set_query("");
    type_slowly(&mut t, "3*3");
    t.core.set_query("");
    t.select("Calculator History");
    t.core.activate();
    assert_eq!(t.core.item_count(), 2);
    let first = t.core.item(0).unwrap();
    assert_eq!((first.title.as_str(), first.subtitle.as_deref()), ("9", Some("3*3")), "newest first");
    assert!(!first.card, "history rows stay compact");
    assert_eq!(t.core.calc_preview(), Some(("3*3".into(), "9".into())), "the card shows the selected entry");
    t.core.select_next();
    assert_eq!(t.core.calc_preview(), Some(("2+2".into(), "4".into())));
    t.core.select_prev();
    assert!(t.core.toggle_panel());
    let titles: Vec<_> = t.core.panel().unwrap().visible().iter().map(|e| e.title.clone()).collect();
    assert_eq!(
        titles,
        ["Edit Expression", "Copy Result", "Continue from Result", "Copy Expression", "Copy Expression and Result", "Delete Entry", "Clear History"]
    );
    t.core.panel_mut().unwrap().select_next();
    assert_eq!(t.core.run_panel_selected(), [Effect::CopyText("9".into()), Effect::Hide]);
    assert!(t.core.toggle_panel());
    for _ in 0..5 {
        t.core.panel_mut().unwrap().select_next();
    }
    t.core.run_panel_selected(); // Delete Entry
    assert_eq!(t.core.item_count(), 1);
    assert_eq!(t.core.item(0).unwrap().title, "4");
    assert!(t.core.toggle_panel());
    t.core.panel_mut().unwrap().select_prev(); // wraps to Clear History
    t.core.run_panel_selected();
    t.core.confirm_accept();
    assert_eq!(t.core.item_count(), 0);
    assert!(t.core.calc_history_is_empty());
}

#[test]
fn editing_a_history_entry_puts_it_back_in_the_root_search() {
    let mut t = T::new(60);
    type_slowly(&mut t, "2+3");
    t.core.set_query("");
    t.select("Calculator History");
    t.core.activate();
    // Enter edits the expression
    assert!(t.core.activate().is_empty());
    assert_eq!(t.core.query(), "2+3");
    assert_eq!(t.core.item(0).unwrap().title, "5", "the root shows the result card again");
    // Ctrl+R continues from the result
    t.core.set_query("");
    t.select("Calculator History");
    t.core.activate();
    assert!(t.core.toggle_panel());
    for _ in 0..2 {
        t.core.panel_mut().unwrap().select_next();
    }
    t.core.run_panel_selected();
    assert_eq!(t.core.query(), "5");
}

#[test]
fn settings_and_calculator_history_panels_have_no_launcher_section() {
    let mut t = T::new(60);
    for title in ["Settings", "Calculator History", "Clipboard History"] {
        t.select(title);
        assert!(t.core.toggle_panel());
        let titles: Vec<_> = t.core.panel().unwrap().visible().iter().map(|e| e.title.clone()).collect();
        assert_eq!(titles, ["Run"], "{title}");
        t.core.close_panel();
    }
    t.select("Hello");
    assert!(t.core.toggle_panel());
    assert!(t.core.panel().unwrap().visible().iter().any(|e| e.title == "Quit Flux"), "other commands keep the Launcher section");
}

fn copied(kind: &str, content: &str, hash: &str, info: &str) -> ClipCapture {
    ClipCapture { kind: kind.into(), content: content.into(), hash: hash.into(), info: info.into(), app: "firefox".into() }
}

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

fn quicklink_form_submit(t: &mut T, name: &str, url: &str, keyword: &str) {
    let entry = t.core.nav.top_mut();
    let (Screen::View { node: ViewNode::Form(v), .. }, Some(st)) = (&entry.screen, entry.form.as_mut()) else { panic!("not the quicklink form") };
    st.set(v, "name", FieldValue::Text(name.into()));
    st.set(v, "url", FieldValue::Text(url.into()));
    st.set(v, "keyword", FieldValue::Text(keyword.into()));
    t.core.form_submit();
}

/// Creates a quicklink through the "Create Quicklink" command, as the user would.
fn create_quicklink(t: &mut T, name: &str, url: &str, keyword: &str) {
    t.core.set_query("Create Quicklink");
    t.select("Create Quicklink");
    t.core.activate();
    quicklink_form_submit(t, name, url, keyword);
    assert_eq!(t.core.error(), None);
    t.core.set_query("");
}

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

fn quicklink_row(t: &mut T, title: &str) {
    t.core.set_query("Search Quicklinks");
    t.select("Search Quicklinks");
    t.core.activate();
    t.select(title);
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
    t.core.db.save_quicklink(Some(2), &Quicklink { id: 2, name: "Google".into(), url: "https://google.com/?q={query}".into(), keyword: String::new(), kind: quicklinks::Kind::Search });
    t.core.reload_quicklinks();
    let tag = |t: &T, title: &str| {
        let i = (0..t.core.item_count()).find(|i| t.core.item(*i).unwrap().title == title).unwrap();
        t.core.item(i).unwrap().accessories.first().and_then(|a| a.tag.as_ref().map(|g| g.text.clone()).or_else(|| a.text.clone()))
    };
    assert_eq!(tag(&t, "Docs").as_deref(), Some("Quicklink"));
    assert_eq!(tag(&t, "Google").as_deref(), Some("Search"));
    assert_eq!(tag(&t, "Settings").as_deref(), Some("Command"));
    assert_eq!(tag(&t, "Hello").as_deref(), Some("Command"), "extension commands too");
}

#[test]
fn the_launcher_size_is_chosen_in_settings_and_remembered() {
    let mut t = T::new(60);
    assert_eq!(t.core.launcher_size(), LauncherSize::Medium, "medium is the default");
    t.select("Settings");
    t.core.activate();
    t.select("Launcher Size");
    assert_eq!(t.core.item(t.core.selected()).unwrap().accessories[0].tag.as_ref().map(|g| g.text.as_str()), Some("Medium"));
    t.core.activate();
    assert_eq!(t.titles(), ["Compact", "Medium", "Large"]);
    assert_eq!(t.core.item(t.core.selected()).unwrap().title, "Medium", "the current one is selected");
    t.select("Large");
    assert_eq!(t.core.activate(), [Effect::ResizeLauncher(1040, 700)], "the open window is resized at once");
    assert_eq!(t.core.db.setting(SETTING_LAUNCHER_SIZE).as_deref(), Some("large"));
    assert_eq!(t.core.item(t.core.selected()).unwrap().accessories[0].tag.as_ref().map(|g| g.text.as_str()), Some("Current"));
    t.core.back();
    assert_eq!(t.core.item(t.core.selected()).unwrap().accessories[0].tag.as_ref().map(|g| g.text.as_str()), Some("Large"), "Settings shows it");

    let (rt, _rx) = RuntimeHandle::detached();
    let again = Core::new(t.core.db.clone(), rt, Duration::from_secs(60));
    assert_eq!(again.launcher_size(), LauncherSize::Large, "remembered after a restart");
}

#[test]
fn reset_to_root_is_chosen_in_settings_wins_over_the_config_and_is_remembered() {
    let mut t = T::new(60);
    let tag = |t: &T| t.core.item(t.core.selected()).unwrap().accessories[0].tag.as_ref().map(|g| g.text.clone());
    t.select("Settings");
    t.core.activate();
    t.select("Reset to Root");
    assert_eq!(tag(&t).as_deref(), Some("After 1 minute"), "the config's 60 s is shown as it is");
    t.core.activate();
    assert_eq!(t.titles(), ["Always", "After 10 seconds", "After 1 minute", "Never"]);
    assert_eq!(t.core.item(t.core.selected()).unwrap().title, "After 1 minute", "the current one is selected");

    t.select("Always");
    t.core.activate();
    assert_eq!(tag(&t).as_deref(), Some("Current"));
    t.core.back();
    t.core.back();
    // an immediate return now starts at the root
    t.select("Settings");
    t.core.activate();
    t.core.on_hide(Instant::now());
    assert!(t.core.on_show(Instant::now()), "reset although it was hidden for no time");
    assert!(t.core.navigator().is_root());

    t.select("Settings");
    t.core.activate();
    t.select("Reset to Root");
    assert_eq!(tag(&t).as_deref(), Some("Always"), "Settings shows it");
    t.core.activate();
    t.select("Never");
    t.core.activate();
    t.core.back();
    t.core.on_hide(Instant::now());
    assert!(!t.core.on_show(Instant::now() + Duration::from_secs(86_400)), "never starts over");

    let (rt, _rx) = RuntimeHandle::detached();
    let mut again = Core::new(t.core.db.clone(), rt, Duration::from_secs(60));
    again.on_hide(Instant::now());
    assert!(!again.on_show(Instant::now() + Duration::from_secs(3600)), "remembered after a restart, over the config's 60 s");
}

#[test]
fn a_command_whose_manifest_asks_shows_the_popup_first_and_runs_only_when_confirmed() {
    let mut t = T::new(60);
    let mut off = cmd("demo:poweroff", "Power Off", CommandMode::NoView);
    off.confirm = Some(Confirm { title: "Power off?".into(), message: Some("Open programs are closed.".into()) });
    t.core.on_event(RuntimeEvent::CommandsRegistered(vec![off, cmd("demo:sync", "Sync", CommandMode::NoView)]));
    t.sent();

    t.select("Power Off");
    assert!(t.core.activate().is_empty());
    let c = t.core.confirmation().expect("asks first");
    assert_eq!((c.title.as_str(), c.message.as_deref(), c.destructive), ("Power off?", Some("Open programs are closed."), true));
    assert!(t.sent().is_empty(), "nothing runs before the answer");
    assert!(t.core.navigator().is_root(), "no screen in between");

    t.core.confirm_cancel();
    assert!(t.sent().is_empty());

    t.core.activate();
    t.core.confirm_accept();
    assert!(matches!(t.sent().as_slice(), [RuntimeRequest::RunCommand { command_id }] if command_id == "demo:poweroff"));

    t.core.back();
    t.select("Sync");
    t.core.activate();
    assert!(t.core.confirmation().is_none(), "a command without confirm runs at once");
}

#[test]
fn flux_run_goes_back_to_the_root_and_opens_the_command() {
    let mut t = T::new(60);
    t.core.run_command("demo:hello");
    t.sent();
    t.core.set_query("hel");
    t.core.open_command("builtin:clipboard");
    assert_eq!(t.core.query(), "", "the search is blank");
    assert_eq!(t.core.navigator().depth(), 2, "the old screen was closed and the new one opened");
    // a command of the extensions runs as if Enter was pressed on it
    t.core.open_command("demo:hello");
    assert!(t.sent().iter().any(|r| matches!(r, RuntimeRequest::RunCommand { .. })));
}

#[test]
fn flux_run_asks_for_the_confirmation_of_the_command_and_reports_unknown_ids() {
    let mut t = T::new(60);
    let mut off = cmd("sys:off", "Off", CommandMode::NoView);
    off.confirm = Some(Confirm { title: "Off?".into(), message: None });
    let mut all = vec![cmd("demo:hello", "Hello", CommandMode::View)];
    all.push(off);
    t.core.on_event(RuntimeEvent::CommandsRegistered(all));
    t.core.open_command("sys:off");
    assert_eq!(t.core.confirmation().unwrap().title, "Off?");
    t.core.open_command("nope:x");
    assert_eq!(t.core.error(), Some("unknown command: nope:x"));
}

#[test]
fn flux_run_before_the_extensions_are_loaded_waits_for_them() {
    let (rt, mut rx) = RuntimeHandle::detached();
    let mut core = Core::new(Arc::new(Db::open_in_memory().unwrap()), rt, Duration::from_secs(60));
    assert!(core.open_command("demo:hello").is_empty());
    assert!(rx.try_recv().is_err(), "nothing runs yet");
    core.on_event(RuntimeEvent::CommandsRegistered(vec![cmd("demo:hello", "Hello", CommandMode::View)]));
    assert!(matches!(rx.try_recv(), Ok(RuntimeRequest::RunCommand { .. })));
}

#[test]
fn error_sound_is_on_by_default_toggled_in_settings_and_remembered() {
    let mut t = T::new(60);
    let tag = |t: &T| t.core.item(t.core.selected()).unwrap().accessories[0].tag.as_ref().map(|g| g.text.clone());
    assert!(t.core.error_sound());
    t.select("Settings");
    t.core.activate();
    t.select("Error Sound");
    assert_eq!(tag(&t).as_deref(), Some("On"));
    t.core.activate();
    assert!(!t.core.error_sound());
    assert_eq!(tag(&t).as_deref(), Some("Off"), "Settings shows it");

    let (rt, _rx) = RuntimeHandle::detached();
    let again = Core::new(t.core.db.clone(), rt, Duration::from_secs(60));
    assert!(!again.error_sound(), "remembered after a restart");
}

#[test]
fn going_back_clears_the_root_search_but_submenus_keep_theirs() {
    let mut t = T::new(60);
    t.core.set_query("settings");
    t.select("Settings");
    t.core.activate();
    t.core.set_query("reset");
    t.select("Reset to Root");
    t.core.activate();
    t.core.back();
    assert_eq!(t.core.query(), "reset", "the Settings filter is still there");
    t.core.back();
    assert!(t.core.navigator().is_root());
    assert_eq!(t.core.query(), "", "the root search that led here is gone");
}

#[test]
fn the_settings_row_on_the_root_is_a_gear_on_a_gray_tile() {
    let mut t = T::new(60);
    t.core.set_query("settings");
    let row = (0..t.core.item_count()).filter_map(|i| t.core.item(i)).find(|i| i.title == "Settings").expect("the command is listed");
    let icon = row.icon.expect("has an icon");
    assert_eq!((icon.kind, icon.tint.as_deref()), (flux_api::IconKind::Named("gear".into()), Some("blue")));
}

#[test]
fn emoji_grid_lists_people_emojis_by_their_default_tone() {
    let mut t = T::new(60);
    t.select("Search Emojis");
    t.core.activate();
    t.core.set_query("man technologist");
    assert!(t.core.item_count() > 0, "👨‍💻 is findable");
    assert_eq!(t.core.cell(0).map(|c| c.key), Some("👨‍💻".to_string()));
}

// ------------------------------------------------------- command switches

fn root(t: &T) -> Vec<String> {
    t.core.commands().into_iter().map(|c| c.title).collect()
}

#[test]
fn commands_disabled_by_default_stay_off_the_root_until_enabled_and_the_choice_is_kept() {
    let mut t = T::new(0);
    let off = CommandInfo { disabled_by_default: true, ..cmd("demo:five", "Start 5 Minute Timer", CommandMode::NoView) };
    let on = cmd("demo:custom", "Start Custom Timer", CommandMode::View);
    t.core.on_event(RuntimeEvent::CommandsRegistered(vec![off, on]));
    assert!(root(&t).contains(&"Start Custom Timer".to_string()));
    assert!(!root(&t).contains(&"Start 5 Minute Timer".to_string()), "off by default: {:?}", root(&t));

    t.core.open_commands("demo");
    let (view, map) = t.core.native.iter().next().map(|(v, m)| (*v, m.clone())).unwrap();
    let enable = map.iter().find_map(|(id, a)| matches!(a, manage::NativeAction::SetCommandEnabled { id: c, enabled: true, .. } if c == "demo:five").then_some(*id)).expect("an Enable action");
    t.core.run_native_for_test(view, enable);
    assert!(root(&t).contains(&"Start 5 Minute Timer".to_string()), "turned on: {:?}", root(&t));
    assert_eq!(t.core.db.command_overrides().get("demo:five"), Some(&true), "the choice is stored");

    // a command that is on by default can be turned off too
    let map = t.core.native.get(&view).cloned().unwrap();
    let disable = map.iter().find_map(|(id, a)| matches!(a, manage::NativeAction::SetCommandEnabled { id: c, enabled: false, .. } if c == "demo:custom").then_some(*id)).expect("a Disable action");
    t.core.run_native_for_test(view, disable);
    assert!(!root(&t).contains(&"Start Custom Timer".to_string()));
}
