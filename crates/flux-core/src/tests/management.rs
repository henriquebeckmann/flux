//! The Manage Extensions screen.

use super::*;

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
