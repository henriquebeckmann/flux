//! Custom commands: created in a form, found on the root, run with their arguments as positional parameters.

use super::*;

/// Fills the form on screen and submits it; returns what submitting did.
fn fill_form(t: &mut T, fields: &[(&str, &str)]) -> Vec<Effect> {
    let entry = t.core.nav.top_mut();
    let (Screen::View { node: ViewNode::Form(v), .. }, Some(st)) = (&entry.screen, entry.form.as_mut()) else { panic!("not a form") };
    for (k, val) in fields {
        st.set(v, k, FieldValue::Text((*val).into()));
    }
    t.core.form_submit()
}

fn create(t: &mut T, name: &str, command: &str, args: &[&str], output: &str) {
    t.core.open_command("builtin:custom-command-create", None);
    let mut fields = vec![("name", name), ("command", command), ("output", output)];
    for (i, a) in args.iter().enumerate() {
        fields.push([("arg1", *a), ("arg2", *a), ("arg3", *a)][i]);
    }
    fill_form(t, &fields);
    assert_eq!(t.core.error(), None);
    t.core.set_query("");
}

#[test]
fn a_command_without_arguments_runs_from_the_root_and_shows_its_output() {
    let mut t = T::new(60);
    create(&mut t, "Disk Usage", "df -h", &[], "show");
    assert!(matches!(t.core.screen(), Screen::Root), "saving goes back");
    assert!(t.core.model().rows.iter().any(|r| matches!(r, DisplayRow::Header { title: Some(s), .. } if s == "Custom Commands")), "its own section on the idle root");
    t.core.set_query("disk usage");
    assert_eq!(t.core.item(0).unwrap().title, "Disk Usage");
    assert_eq!(t.core.item(0).unwrap().accessories.last().unwrap().text.as_deref(), Some("Custom"));
    let effects = t.core.activate();
    assert!(matches!(&effects[..], [Effect::ExecShell { command, args, .. }] if command == "df -h" && args.is_empty()), "{effects:?}");
    assert!(matches!(t.core.top_node(), Some(ViewNode::Detail(d)) if d.is_loading));
}

#[test]
fn text_after_the_name_is_the_first_argument_and_reaches_the_script_as_data() {
    let mut t = T::new(60);
    create(&mut t, "Kill Port", "fuser -k \"$1\"/tcp", &["Port"], "background");
    t.core.set_query("kill port 8080; rm -rf ~");
    assert_eq!(t.core.item(0).unwrap().title, "Kill Port: 8080; rm -rf ~");
    let effects = t.core.activate();
    assert_eq!(effects, [Effect::RunScript { command: "fuser -k \"$1\"/tcp".into(), args: vec!["8080; rm -rf ~".into()] }, Effect::Hide]);
}

#[test]
fn a_missing_argument_is_asked_for_in_a_form_and_an_alias_works_like_the_name() {
    let mut t = T::new(60);
    create(&mut t, "Greet", "echo \"$1 $2\"", &["Who", "Greeting"], "show");
    t.core.set_query("greet");
    t.select("Greet");
    assert!(t.core.activate().is_empty());
    let Some(ViewNode::Form(f)) = t.core.top_node() else { panic!("the arguments form") };
    assert_eq!(f.fields.len(), 2);
    let effects = fill_form(&mut t, &[("arg1", "Ana"), ("arg2", "hi")]);
    assert!(matches!(&effects[..], [Effect::ExecShell { args, .. }] if args == &["Ana".to_string(), "hi".to_string()]), "{effects:?}");

    while !matches!(t.core.screen(), Screen::Root) {
        t.core.back();
    }
    t.core.set_alias("custom:1", "gr");
    t.core.set_query("gr Bia");
    assert_eq!(t.core.item(0).unwrap().title, "Greet: Bia");
    t.core.activate();
    let Some(ViewNode::Form(f)) = t.core.top_node() else { panic!("still one argument to ask") };
    assert_eq!(f.fields[0].default, Some(FieldValue::Text("Bia".into())));
}

#[test]
fn the_screen_edits_duplicates_and_deletes_and_flux_run_passes_the_text() {
    let mut t = T::new(60);
    create(&mut t, "Ping", "ping -c1 \"$1\"", &["Host"], "show");
    let effects = t.core.open_command("custom:1", Some("example.com"));
    assert!(matches!(&effects[..], [Effect::ExecShell { args, .. }] if args == &["example.com".to_string()]));

    t.core.open_command("builtin:custom-commands", None);
    assert_eq!(t.titles(), ["Ping"]);
    t.select("Ping");
    assert!(t.core.trigger_shortcut(&KeyInput { key: "d".into(), ctrl: true, ..Default::default() }));
    assert_eq!(t.titles(), ["Ping", "Ping 2"]);
    t.select("Ping 2");
    assert!(t.core.trigger_shortcut(&KeyInput { key: "e".into(), ctrl: true, ..Default::default() }));
    fill_form(&mut t, &[("name", "Ping Twice"), ("command", "ping -c2 \"$1\"")]);
    assert_eq!(t.titles(), ["Ping", "Ping Twice"]);
    assert_eq!(t.core.db.custom_commands()[1].args, ["Host"], "the arguments stay");

    // a name is unique
    t.core.open_command("builtin:custom-command-create", None);
    fill_form(&mut t, &[("name", "ping"), ("command", "x")]);
    assert!(t.core.error().is_some_and(|e| e.contains("already")));
}
