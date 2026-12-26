//! Revoking and restoring permissions from Manage Extensions.

use super::*;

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
