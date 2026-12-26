//! The calculator on the root search and its history.

use super::*;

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
