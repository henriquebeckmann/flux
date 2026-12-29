//! Desktop applications on the root and in Settings > Applications.

use super::*;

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
    assert_eq!(titles, ["Open", "New Private Window", "Add to Favorites", "Set Alias", "Copy Deeplink"], "the app's own actions and the launcher item's");
    t.core.panel_mut().unwrap().select_next();
    let effects = t.core.run_panel_selected();
    assert!(matches!(&effects[0], Effect::LaunchApp { action: Some(0), .. }));
}

#[test]
fn reloading_rescans_the_apps() {
    let mut t = T::new(60);
    assert!(t.core.run_command("builtin:reload").contains(&Effect::RescanApps));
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
