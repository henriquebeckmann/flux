//! Confirmations before destructive actions and commands that ask first.

use super::*;

#[test]
fn destructive_actions_ask_before_running_from_shortcuts_and_the_panel() {
    let mut t = T::new(60);
    open_list(&mut t);
    let mut kill = act(5, "Kill", Some("ctrl+x"));
    kill.style = ActionStyle::Destructive;
    kill.confirm = Some(Confirm { title: "Kill it?".into(), message: Some("This cannot be undone".into()) });
    let v = ViewNode::List(ListView {
        sections: vec![section("s", None, vec![item("p", "Proc", vec![ActionSection { title: None, actions: vec![act(4, "Open", None), kill] }])])],
        ..Default::default()
    });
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
