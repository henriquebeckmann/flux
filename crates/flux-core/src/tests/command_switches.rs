//! Commands an extension ships disabled by default.

use super::*;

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
    let enable = map
        .iter()
        .find_map(|(id, a)| matches!(a, manage::NativeAction::SetCommandEnabled { id: c, enabled: true, .. } if c == "demo:five").then_some(*id))
        .expect("an Enable action");
    t.core.run_native_for_test(view, enable);
    assert!(root(&t).contains(&"Start 5 Minute Timer".to_string()), "turned on: {:?}", root(&t));
    assert_eq!(t.core.db.command_overrides().get("demo:five"), Some(&true), "the choice is stored");

    // a command that is on by default can be turned off too
    let map = t.core.native.get(&view).cloned().unwrap();
    let disable = map
        .iter()
        .find_map(|(id, a)| matches!(a, manage::NativeAction::SetCommandEnabled { id: c, enabled: false, .. } if c == "demo:custom").then_some(*id))
        .expect("a Disable action");
    t.core.run_native_for_test(view, disable);
    assert!(!root(&t).contains(&"Start Custom Timer".to_string()));
}
