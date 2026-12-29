//! Shell History and Execute Shell Command.

use super::*;

fn shell_titles(t: &T) -> Vec<String> {
    (0..t.core.item_count()).filter_map(|i| t.core.item(i)).map(|i| i.title).collect()
}

fn shell_history(commands: &[&str]) -> shell::History {
    shell::History { shell: "Zsh".into(), entries: commands.iter().map(|c| shell::Entry { command: c.to_string(), at: None }).collect(), utc_offset: 0 }
}

#[test]
fn shell_history_loads_filters_runs_and_copies_only_what_is_in_it() {
    let mut t = T::new(60);
    t.select("Search Shell History");
    assert_eq!(t.core.activate(), [Effect::LoadShellHistory], "opening asks for the history to be read");
    assert_eq!(t.core.item_count(), 0);

    t.core.set_shell_history(shell_history(&["git status", "cargo test", "git stash"]));
    assert_eq!(shell_titles(&t), ["git status", "cargo test", "git stash"]);
    assert_eq!(t.core.primary_action_title().as_deref(), Some("Run Command"));

    t.core.set_query("git st");
    assert_eq!(shell_titles(&t), ["git status", "git stash"], "no row to run what was typed");
    t.core.set_query("nothing like this");
    assert_eq!(t.core.item_count(), 0, "a command that is not in the history cannot be run");

    t.core.set_query("git stat");
    let effects = t.core.activate();
    assert!(matches!(effects.as_slice(), [Effect::ExecShell { command, .. }] if command == "git status"), "Enter runs it and shows the output: {effects:?}");
    assert!(matches!(t.core.top_node(), Some(ViewNode::Detail(_))), "on the output screen");
    t.core.back();

    t.core.set_query("git stat");
    assert!(t.core.trigger_shortcut(&KeyInput { key: "enter".into(), ctrl: true, ..Default::default() }));
    assert_eq!(t.core.take_effects(), [Effect::RunShell("git status".into()), Effect::Hide], "Ctrl+Enter starts it detached");

    t.core.set_query("");
    t.core.set_selected(1);
    assert!(t.core.toggle_panel());
    let titles: Vec<_> = t.core.panel().unwrap().visible().iter().map(|e| e.title.clone()).collect();
    assert_eq!(titles, ["Run Command", "Run in Background", "Copy Command", "Show Detail"], "the item's own actions, then the screen's");
    t.core.panel_mut().unwrap().select_next();
    t.core.panel_mut().unwrap().select_next();
    assert_eq!(t.core.run_panel_selected(), [Effect::CopyText("cargo test".into()), Effect::Hide]);
}

fn output_of(text: &str, code: i32) -> ShellOutput {
    ShellOutput { text: text.into(), code: Some(code), timed_out: false, truncated: false }
}

fn detail_markdown(t: &T) -> String {
    match t.core.top_node() {
        Some(ViewNode::Detail(DetailView { blocks, .. })) => match &blocks[0] {
            DetailBlock::Markdown(m) => m.clone(),
            _ => panic!(),
        },
        other => panic!("expected the output screen, got {other:?}"),
    }
}

#[test]
fn execute_shell_command_runs_what_is_typed_and_shows_the_output() {
    let mut t = T::new(60);
    t.select("Execute Shell Command");
    assert!(t.core.activate().is_empty(), "opening runs nothing");
    assert_eq!(t.core.item_count(), 0, "nothing typed, nothing to run");

    t.core.set_query("echo hi");
    assert_eq!(shell_titles(&t), ["Execute \u{201c}echo hi\u{201d}"]);
    assert_eq!(t.core.primary_action_title().as_deref(), Some("Execute"));
    let effects = t.core.activate();
    let [Effect::ExecShell { view, command, .. }] = effects.as_slice() else { panic!("{effects:?}") };
    assert_eq!(command, "echo hi");
    assert_eq!(detail_markdown(&t), "```\n$ echo hi\n```", "the command shows while it runs");
    assert!(matches!(t.core.top_node(), Some(ViewNode::Detail(d)) if d.is_loading), "loading until the output arrives");

    t.core.set_shell_output(*view, "echo hi", &[], output_of("hi", 0));
    assert_eq!(detail_markdown(&t), "```\n$ echo hi\nhi\n```");
    assert_eq!(t.core.primary_action_title().as_deref(), Some("Copy to Clipboard"));
    assert_eq!(t.core.activate(), [Effect::CopyText("hi".into()), Effect::Hide]);

    // Run Again redoes it on the same screen
    assert!(t.core.toggle_panel());
    let titles: Vec<_> = t.core.panel().unwrap().visible().iter().map(|e| e.title.clone()).collect();
    assert_eq!(titles, ["Copy to Clipboard", "Copy Command", "Run Again", "Run in Background"]);
    t.core.panel_mut().unwrap().select_next();
    t.core.panel_mut().unwrap().select_next();
    assert_eq!(t.core.run_panel_selected(), [Effect::ExecShell { view: *view, command: "echo hi".into(), args: vec![] }]);
    assert_eq!(detail_markdown(&t), "```\n$ echo hi\n```", "running again");
    t.core.set_shell_output(*view, "echo hi", &[], output_of("hi again", 1));
    assert!(detail_markdown(&t).ends_with("_Exit code 1_"));
}

#[test]
fn an_output_that_arrives_after_leaving_the_screen_is_dropped() {
    let mut t = T::new(60);
    t.select("Execute Shell Command");
    t.core.activate();
    t.core.set_query("sleep 1");
    let effects = t.core.activate();
    let [Effect::ExecShell { view, .. }] = effects.as_slice() else { panic!("{effects:?}") };
    t.core.back();
    t.core.set_shell_output(*view, "sleep 1", &[], output_of("", 0));
    assert_eq!(t.core.query(), "sleep 1", "still on the typing screen, untouched");
    assert_eq!(shell_titles(&t), ["Execute \u{201c}sleep 1\u{201d}"]);
}

#[test]
fn shell_history_detail_is_toggled_by_ctrl_d_and_the_panel_and_remembered() {
    let mut t = T::new(60);
    t.select("Search Shell History");
    t.core.activate();
    let entries = vec![shell::Entry { command: "FOO=1 cargo test".into(), at: Some(1_719_664_199) }, shell::Entry { command: "ls".into(), at: None }];
    t.core.set_shell_history(shell::History { shell: "Zsh".into(), entries, utc_offset: -3 * 3600 });
    assert!(!t.core.shows_item_detail());
    assert!(t.core.item_detail().is_none());

    assert!(t.core.trigger_shortcut(&KeyInput { key: "d".into(), ctrl: true, ..Default::default() }));
    assert!(t.core.shows_item_detail());
    let d = t.core.item_detail().expect("the selected command has a detail");
    assert!(matches!(&d.items[..], [DetailItem::Markdown(_)]));
    assert_eq!(d.metadata[0], MetaItem::Label { title: "Time".into(), text: "2024-06-29 09:29:59".into(), icon: None });
    assert_eq!(d.metadata[1], MetaItem::TagList { title: "CLI".into(), tags: vec![Tag { text: "cargo".into(), color: None }] });

    t.core.set_selected(1);
    assert_eq!(t.core.item_detail().unwrap().metadata.len(), 2, "the detail follows the selection");
    t.core.set_query("zzz");
    assert!(t.core.shows_item_detail() && t.core.item_detail().is_none(), "nothing selected, nothing to show");
    t.core.set_query("");

    assert!(t.core.toggle_panel());
    let titles: Vec<_> = t.core.panel().unwrap().visible().iter().map(|e| e.title.clone()).collect();
    assert_eq!(titles.last().map(String::as_str), Some("Hide Detail"));
    t.core.panel_mut().unwrap().select_prev(); // wraps to the last action
    t.core.run_panel_selected();
    assert!(!t.core.shows_item_detail());

    t.core.trigger_shortcut(&KeyInput { key: "d".into(), ctrl: true, ..Default::default() });
    assert_eq!(t.core.db.setting(SETTING_SHELL_DETAIL).as_deref(), Some("on"), "the choice is stored");
    t.core.back();
    t.select("Search Shell History");
    t.core.activate();
    assert!(t.core.shows_item_detail(), "and used the next time the screen opens");
}

#[test]
fn the_shell_history_row_on_the_root_has_a_dark_icon_tile() {
    let mut t = T::new(60);
    t.core.set_query("shell");
    let shell = (0..t.core.item_count()).filter_map(|i| t.core.item(i)).find(|i| i.title == "Search Shell History").expect("the command is listed");
    assert_eq!(shell.icon.and_then(|i| i.tint).as_deref(), Some("#2e2e38"));
}

#[test]
fn shell_history_that_arrives_late_keeps_the_search() {
    let mut t = T::new(60);
    t.select("Search Shell History");
    t.core.activate();
    t.core.set_query("ls");
    t.core.set_shell_history(shell_history(&["ls -la", "pwd"]));
    assert_eq!(shell_titles(&t), ["ls -la"]);
}

fn with_path(t: &mut T, programs: &[&str]) {
    t.core.set_path_commands(programs.iter().map(|p| p.to_string()).collect());
}

fn root_titles(t: &T) -> Vec<String> {
    (0..t.core.item_count()).filter_map(|i| t.core.item(i)).map(|i| i.title).collect()
}

#[test]
fn a_program_typed_on_the_root_offers_to_run_the_line_before_the_search_quicklinks() {
    let mut t = T::new(60);
    with_path(&mut t, &["killall", "ls"]);
    create_quicklink(&mut t, "Google", "https://google.com/?q={query}", "");
    t.core
        .db
        .save_quicklink(Some(1), &Quicklink { id: 1, name: "Google".into(), url: "https://google.com/?q={query}".into(), keyword: String::new(), kind: quicklinks::Kind::Search });
    t.core.reload_quicklinks();

    t.core.set_query("killall quickshell");
    let titles = root_titles(&t);
    let run = titles.iter().position(|s| s == "Run \u{201c}killall quickshell\u{201d}").expect("offered");
    let search = titles.iter().position(|s| s.starts_with("Search Google")).expect("search still offered");
    assert!(run < search, "{titles:?}");
    assert_eq!((t.core.selected(), run), (0, 0), "a line with arguments comes first");
    assert_eq!(t.core.item(run).unwrap().accessories[0].text.as_deref(), Some("Shell"));
    assert_eq!(t.core.primary_action_title().as_deref(), Some("Run Command"));

    t.core.set_query("firefox");
    assert!(!root_titles(&t).iter().any(|s| s.starts_with("Run \u{201c}")), "not a program in the PATH");
    with_path(&mut t, &["killall", "ls", "settings"]);
    t.core.set_query("settings");
    let titles = root_titles(&t);
    assert_eq!(titles.first().map(String::as_str), Some("Settings"), "a lone word lists the matches first: {titles:?}");
    assert!(titles.contains(&"Run \u{201c}settings\u{201d}".to_string()));
    t.core.set_query("LANG=C ls -la");
    assert!(root_titles(&t).contains(&"Run \u{201c}LANG=C ls -la\u{201d}".to_string()), "assignments before the program are skipped");
}

#[test]
fn enter_on_the_shell_row_shows_the_output_and_ctrl_enter_runs_it_in_the_background() {
    let mut t = T::new(60);
    with_path(&mut t, &["echo"]);
    t.core.set_query("echo hi");
    let effects = t.core.activate();
    let [Effect::ExecShell { command, .. }] = effects.as_slice() else { panic!("{effects:?}") };
    assert_eq!(command, "echo hi");
    assert!(matches!(t.core.top_node(), Some(ViewNode::Detail(d)) if d.is_loading), "the output screen, loading");
    assert!(t.core.db.history().iter().all(|(id, ..)| id != SHELL_RUN), "a typed command is not a suggestion");

    t.core.back();
    t.core.set_query("echo bye");
    assert!(t.core.trigger_shortcut(&KeyInput { key: "enter".into(), ctrl: true, ..Default::default() }));
    assert_eq!(t.core.take_effects(), [Effect::RunShell("echo bye".into()), Effect::Hide]);
}

#[test]
fn the_actions_of_the_shell_row() {
    let mut t = T::new(60);
    with_path(&mut t, &["echo"]);
    t.core.set_query("echo hi");
    assert!(t.core.toggle_panel());
    let entries: Vec<_> = t.core.panel().unwrap().visible().iter().map(|e| (e.title.clone(), e.shortcut.as_ref().map(|s| s.to_string()))).collect();
    assert_eq!(entries, [("Run and Show Output".into(), Some("enter".into())), ("Run in Background".into(), Some("ctrl+enter".into())), ("Copy Command".into(), None)]);
    t.core.panel_mut().unwrap().select_next();
    assert_eq!(t.core.run_panel_selected(), [Effect::RunShell("echo hi".into()), Effect::Hide]);
}
