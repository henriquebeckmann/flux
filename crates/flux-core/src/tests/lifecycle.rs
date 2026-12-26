//! What happens to open screens when an extension reloads, crashes or cancels.

use super::*;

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
