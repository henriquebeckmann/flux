//! Running commands and actions, going back, the search history and `flux run`.

use super::*;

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
    let ids: Vec<_> = t
        .sent()
        .into_iter()
        .map(|r| match r {
            RuntimeRequest::InvokeAction { view_id, action_id } => (view_id, action_id),
            o => panic!("{o:?}"),
        })
        .collect();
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
    assert_eq!(titles, ["Run", "Configure Extension", "Add to Favorites", "Set Alias", "Copy Deeplink", "Manage Extensions", "Reload Extensions", "Quit Flux"]);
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

#[test]
fn flux_run_goes_back_to_the_root_and_opens_the_command() {
    let mut t = T::new(60);
    t.core.run_command("demo:hello");
    t.sent();
    t.core.set_query("hel");
    t.core.open_command("builtin:clipboard", None);
    assert_eq!(t.core.query(), "", "the search is blank");
    assert_eq!(t.core.navigator().depth(), 2, "the old screen was closed and the new one opened");
    // a command of the extensions runs as if Enter was pressed on it
    t.core.open_command("demo:hello", None);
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
    t.core.open_command("sys:off", None);
    assert_eq!(t.core.confirmation().unwrap().title, "Off?");
    t.core.open_command("nope:x", None);
    assert_eq!(t.core.error(), Some("unknown command: nope:x"));
}

#[test]
fn flux_run_before_the_extensions_are_loaded_waits_for_them() {
    let (rt, mut rx) = RuntimeHandle::detached();
    let mut core = Core::new(Arc::new(Db::open_in_memory().unwrap()), rt, Duration::from_secs(60));
    assert!(core.open_command("demo:hello", None).is_empty());
    assert!(rx.try_recv().is_err(), "nothing runs yet");
    core.on_event(RuntimeEvent::CommandsRegistered(vec![cmd("demo:hello", "Hello", CommandMode::View)]));
    assert!(matches!(rx.try_recv(), Ok(RuntimeRequest::RunCommand { .. })));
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
fn flux_run_with_text_fills_the_search_of_the_screen_it_opens() {
    let mut t = T::new(60);
    // a built-in screen is there at once
    t.core.open_command("builtin:clipboard", Some("invoice"));
    assert_eq!(t.core.query(), "invoice");

    // an extension's screen gets it when it arrives, and the extension hears about it
    t.core.open_command("demo:hello", Some("alp"));
    t.sent();
    let ViewNode::List(mut v) = list_view() else { unreachable!() };
    v.events.search_change = true;
    t.push(5, ViewNode::List(v));
    assert_eq!(t.core.query(), "alp");
    assert!(t.sent().iter().any(|r| matches!(r, RuntimeRequest::SearchChanged { view_id: 5, text } if text == "alp")));

    // a screen that comes later (pushed by that one) starts blank
    t.push(6, list_view());
    assert_eq!(t.core.query(), "");
}

#[test]
fn flux_run_text_is_dropped_when_the_command_fails_to_open() {
    let mut t = T::new(60);
    t.core.open_command("demo:hello", Some("lost"));
    t.core.on_event(RuntimeEvent::ExtensionError { extension: "demo:hello".into(), message: "boom".into() });
    t.core.run_command("demo:hello");
    t.push(5, list_view());
    assert_eq!(t.core.query(), "", "another run of the command does not inherit it");
}

#[test]
fn flux_run_with_text_fills_a_quicklink_query() {
    let mut t = T::new(60);
    create_quicklink(&mut t, "GitHub", "https://github.com/search?q={query}", "gh");
    let effects = t.core.open_command("quicklink:1", Some("rust lang"));
    assert!(matches!(&effects[..], [Effect::OpenUrl(u), Effect::Hide] if u == "https://github.com/search?q=rust%20lang"), "{effects:?}");
}

#[test]
fn flux_run_with_text_waits_with_the_command_for_the_extensions() {
    let (rt, mut rx) = RuntimeHandle::detached();
    let mut core = Core::new(Arc::new(Db::open_in_memory().unwrap()), rt, Duration::from_secs(60));
    core.open_command("demo:hello", Some("later"));
    core.on_event(RuntimeEvent::CommandsRegistered(vec![cmd("demo:hello", "Hello", CommandMode::View)]));
    assert!(matches!(rx.try_recv(), Ok(RuntimeRequest::RunCommand { .. })));
    core.on_event(RuntimeEvent::Nav(NavEvent::Push { view_id: 5, view: list_view() }));
    assert_eq!(core.query(), "later");
}
