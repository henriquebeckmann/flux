//! The Settings screen and what it remembers.

use super::*;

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
    assert_eq!(t.core.item(t.core.selected()).unwrap().accessories[0].tag.as_ref().unwrap().text, "Off");
    t.core.back(); // to the root
    t.core.set_query("gimp");
    t.core.activate();
    t.core.set_query("");
    let ids: Vec<_> = t.core.search("").into_iter().map(|c| c.id).collect();
    let pos = |id: &str| ids.iter().position(|i| i == id).unwrap();
    assert!(pos("app:firefox.desktop") < pos("app:gimp.desktop"), "launches are not remembered while off");
    assert!(t.core.db.history().iter().all(|(id, ..)| id != "app:gimp.desktop"));
}

#[test]
fn settings_and_calculator_history_panels_have_no_launcher_section() {
    let mut t = T::new(60);
    for title in ["Settings", "Calculator History", "Clipboard History"] {
        t.select(title);
        assert!(t.core.toggle_panel());
        let titles: Vec<_> = t.core.panel().unwrap().visible().iter().map(|e| e.title.clone()).collect();
        assert_eq!(titles, ["Run", "Add to Favorites", "Set Alias", "Copy Deeplink"], "{title}");
        t.core.close_panel();
    }
    t.select("Hello");
    assert!(t.core.toggle_panel());
    assert!(t.core.panel().unwrap().visible().iter().any(|e| e.title == "Quit Flux"), "other commands keep the Launcher section");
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
fn the_settings_row_on_the_root_is_a_gear_on_a_gray_tile() {
    let mut t = T::new(60);
    t.core.set_query("settings");
    let row = (0..t.core.item_count()).filter_map(|i| t.core.item(i)).find(|i| i.title == "Settings").expect("the command is listed");
    let icon = row.icon.expect("has an icon");
    assert_eq!((icon.kind, icon.tint.as_deref()), (flux_api::IconKind::Named("gear".into()), Some("blue")));
}

#[test]
fn root_descriptions_are_hidden_by_default_still_searched_and_shown_when_turned_on() {
    let mut t = T::new(60);
    t.core.set_apps(vec![firefox()]);
    let firefox_row = |t: &T| (0..t.core.item_count()).filter_map(|i| t.core.item(i)).find(|i| i.title == "Firefox").expect("listed");
    assert!(!t.core.root_subtitles());
    t.core.set_query("browse the web");
    assert_eq!(firefox_row(&t).subtitle, None, "one line per result");
    t.core.set_query("");
    t.select("Settings");
    t.core.activate();
    t.select("Root Descriptions");
    t.core.activate(); // Enable
    assert!(t.core.root_subtitles());
    t.core.back();
    assert_eq!(firefox_row(&t).subtitle.as_deref(), Some("Browse the web"), "the comment comes back as it was");

    let (rt, _rx) = RuntimeHandle::detached();
    let again = Core::new(t.core.db.clone(), rt, Duration::from_secs(60));
    assert!(again.root_subtitles(), "remembered after a restart");
}
