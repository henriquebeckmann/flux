//! Shell History, Execute Shell Command and the output screen.

use super::*;

/// The dark tile behind the terminal icon, in the Shell screen and on its root row.
pub(crate) const SHELL_TILE: &str = "#2e2e38";

/// How many history rows the Shell screen draws at once (the rest is one search away).
const SHELL_ROWS: usize = 200;

/// The Shell History screen: the commands of the user's shell filtered by the search (best match first, newest
/// first among equals) under a header with the shell's name and how many commands match. The core filters, so the
/// view comes with `filtering: false`. `now` is in Unix seconds. With `show_detail` the screen is split and each
/// command carries its detail (the command, when it ran, its CLI and the shell); Ctrl+D switches that on and off.
pub fn shell_screen(history: &crate::shell::History, query: &str, now: i64, show_detail: bool) -> Native {
    let mut ids = Ids::new();
    let query = query.trim();
    let mut matches: Vec<(i32, &crate::shell::Entry)> = history.entries.iter().filter_map(|e| crate::search::fuzzy_score(query, &e.command).map(|s| (s, e))).collect();
    matches.sort_by_key(|(score, _)| std::cmp::Reverse(*score)); // stable: recency breaks ties
    let total = matches.len();
    let items = matches
        .into_iter()
        .take(SHELL_ROWS)
        .map(|(_, e)| {
            // Enter runs it and shows what it printed; Ctrl+Enter starts it detached (programs with a window, long-running ones)
            let run = ids.action("Run Command", NativeAction::ExecShell(e.command.clone()));
            let background = ids.action("Run in Background", NativeAction::RunShell(e.command.clone()));
            let copy = ids.action("Copy Command", NativeAction::CopyAndClose(e.command.clone()));
            ListItem {
                key: format!("history:{}", e.command),
                title: e.command.clone(),
                icon: Some(icon("terminal", SHELL_TILE)),
                accessories: e.at.map(|at| Accessory { text: Some(ago((now - at).max(0))), ..Default::default() }).into_iter().collect(),
                actions: vec![ActionSection { title: None, actions: vec![run, background, copy] }],
                detail: show_detail.then(|| shell_detail(history, e)),
                ..Default::default()
            }
        })
        .collect();
    let mut toggle = ids.action(if show_detail { "Hide Detail" } else { "Show Detail" }, NativeAction::ToggleShellDetail);
    toggle.shortcut = Some(Shortcut::new("d").ctrl());
    let title = (!history.shell.is_empty()).then(|| format!("{} {total}", history.shell));
    let node = ViewNode::List(ListView {
        title: Some("Shell History".into()),
        search_bar_placeholder: Some("Search shell history\u{2026}".into()),
        filtering: false,
        is_showing_detail: show_detail,
        empty: EmptyView { title: Some("No commands found".into()), description: Some("Nothing in your shell history matches".into()), icon: Some(icon("terminal", "gray")) },
        sections: vec![Section { key: "all".into(), title, items, ..Default::default() }],
        actions: vec![ActionSection { title: None, actions: vec![toggle] }],
        ..Default::default()
    });
    Native { node, actions: ids.map }
}

/// The detail of one history entry: the command in a code block, then when it ran, its CLI and the shell.
fn shell_detail(history: &crate::shell::History, e: &crate::shell::Entry) -> ItemDetail {
    let mut metadata = vec![];
    if let Some(at) = e.at {
        metadata.push(MetaItem::Label { title: "Time".into(), text: crate::shell::local_time(at, history.utc_offset), icon: None });
    }
    metadata.push(MetaItem::TagList { title: "CLI".into(), tags: vec![Tag { text: cli_of(&e.command).into(), color: None }] });
    metadata.push(MetaItem::Label { title: "Shell".into(), text: history.shell.clone(), icon: Some(icon("terminal", "gray")) });
    ItemDetail { blocks: vec![DetailBlock::Markdown(fence(&e.command))], metadata }
}

/// The program a command line starts: its first word, past leading `VAR=value` assignments.
pub(crate) fn cli_of(command: &str) -> &str {
    let is_assignment = |w: &str| w.split_once('=').is_some_and(|(name, _)| !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'));
    let mut words = command.split_whitespace();
    let first = words.clone().next().unwrap_or("");
    words.find(|w| !is_assignment(w)).unwrap_or(first)
}

/// "Execute Shell Command": what is typed is the command; Enter runs it and shows the output.
pub fn shell_exec_screen(query: &str) -> Native {
    let mut ids = Ids::new();
    let query = query.trim();
    let items = if query.is_empty() {
        vec![]
    } else {
        let run = ids.action("Execute", NativeAction::ExecShell(query.into()));
        // Ctrl+Enter starts it detached and without the 30 s limit (a bar, a wallpaper daemon, anything that stays running)
        let background = ids.action("Run in Background", NativeAction::RunShell(query.into()));
        let copy = ids.action("Copy Command", NativeAction::CopyAndClose(query.into()));
        vec![ListItem {
            key: "exec".into(),
            title: format!("Execute \u{201c}{query}\u{201d}"),
            subtitle: Some("Runs with your shell and shows the output".into()),
            icon: Some(icon("terminal", SHELL_TILE)),
            actions: vec![ActionSection { title: None, actions: vec![run, background, copy] }],
            ..Default::default()
        }]
    };
    let node = ViewNode::List(ListView {
        title: Some("Execute Shell Command".into()),
        search_bar_placeholder: Some("Type a shell command\u{2026}".into()),
        filtering: false,
        empty: EmptyView { title: Some("Type a shell command".into()), description: Some("Press Enter to run it and see the output".into()), icon: Some(icon("terminal", "gray")) },
        sections: vec![Section { key: "all".into(), items, ..Default::default() }],
        ..Default::default()
    });
    Native { node, actions: ids.map }
}

/// The output screen of a command: `$ command` and what it printed in a code block. `None` = still running.
/// `args`: the positional parameters of a saved command, listed under it.
pub fn shell_output(command: &str, args: &[String], output: Option<&ShellOutput>) -> Native {
    let mut ids = Ids::new();
    let mut md = match output {
        Some(o) if !o.text.is_empty() => fence(&format!("$ {command}\n{}", o.text)),
        _ => fence(&format!("$ {command}")),
    };
    if !args.is_empty() {
        let list: Vec<String> = args.iter().enumerate().map(|(i, a)| format!("`${}` = `{}`", i + 1, a.replace('`', "'"))).collect();
        md.push_str(&format!("\n\n{}", list.join(" \u{b7} ")));
    }
    let mut sections = vec![];
    if let Some(o) = output {
        let note = if o.timed_out {
            Some("Stopped: it was still running after 30 seconds.".to_string())
        } else if o.code.is_none() {
            Some("The command was stopped before it finished.".to_string())
        } else if o.code != Some(0) {
            Some(format!("Exit code {}", o.code.unwrap_or_default()))
        } else if o.text.is_empty() {
            Some("No output.".to_string())
        } else {
            None
        };
        for line in note.into_iter().chain(o.truncated.then(|| "The output was cut: only the first 256 KB of each stream is shown.".to_string())) {
            md.push_str(&format!("\n\n_{line}_"));
        }
        let mut first = vec![];
        if !o.text.is_empty() {
            first.push(ids.action("Copy to Clipboard", NativeAction::CopyAndClose(o.text.clone())));
        }
        first.push(ids.action("Copy Command", NativeAction::CopyAndClose(command.into())));
        sections.push(ActionSection { title: None, actions: first });
        sections.push(ActionSection {
            title: None,
            actions: vec![
                ids.action("Run Again", NativeAction::RerunShell { command: command.into(), args: args.to_vec() }),
                ids.action("Run in Background", NativeAction::RunScript { command: command.into(), args: args.to_vec() }),
            ],
        });
    }
    let node = ViewNode::Detail(DetailView {
        title: Some("Output".into()),
        is_loading: output.is_none(),
        blocks: vec![DetailBlock::Markdown(md)],
        actions: sections,
        ..Default::default()
    });
    Native { node, actions: ids.map }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_history() -> crate::shell::History {
        use crate::shell::{Entry, History};
        let e = |c: &str, at| Entry { command: c.into(), at };
        History { shell: "Zsh".into(), entries: vec![e("git status", Some(1000 - 120)), e("cargo test", None), e("git stash", Some(1000 - 3 * 86_400))], utc_offset: -3 * 3600 }
    }

    #[test]
    fn shell_screen_lists_the_matching_history_under_the_shell_name_and_count_with_how_long_ago() {
        let history = sample_history();
        let n = shell_screen(&history, "", 1000, false);
        let ViewNode::List(l) = &n.node else { panic!() };
        assert!(!l.filtering && !l.is_showing_detail);
        assert_eq!(l.sections[0].title.as_deref(), Some("Zsh 3"));
        let items = &l.sections[0].items;
        assert_eq!(items.iter().map(|i| i.title.as_str()).collect::<Vec<_>>(), ["git status", "cargo test", "git stash"], "history as given, no run row");
        let ago = |i: &ListItem| i.accessories.first().and_then(|a| a.text.clone());
        assert_eq!((ago(&items[0]), ago(&items[1]), ago(&items[2])), (Some("2 min ago".into()), None, Some("3 d ago".into())));
        assert!(items.iter().all(|i| i.detail.is_none()), "no detail is built while it is hidden");

        let n = shell_screen(&history, "git st", 1000, false);
        let ViewNode::List(l) = &n.node else { panic!() };
        assert_eq!(l.sections[0].title.as_deref(), Some("Zsh 2"), "the count follows the search");
        assert_eq!(l.sections[0].items.iter().map(|i| i.title.as_str()).collect::<Vec<_>>(), ["git status", "git stash"]);
        let acts = &l.sections[0].items[0].actions[0].actions;
        assert_eq!(acts.iter().map(|a| a.title.as_str()).collect::<Vec<_>>(), ["Run Command", "Run in Background", "Copy Command"]);
        assert_eq!(n.actions[&acts[0].id], NativeAction::ExecShell("git status".into()));
        assert_eq!(n.actions[&acts[1].id], NativeAction::RunShell("git status".into()));
        assert_eq!(n.actions[&acts[2].id], NativeAction::CopyAndClose("git status".into()));

        let ViewNode::List(l) = &shell_screen(&crate::shell::History::default(), "", 1000, false).node else { panic!() };
        assert_eq!(l.sections[0].title, None, "no header before the history is read");
    }

    #[test]
    fn shell_screen_detail_shows_the_command_when_it_ran_its_cli_and_the_shell_and_has_a_toggle() {
        let history = sample_history();
        let n = shell_screen(&history, "", 1_719_664_199 + 120, true);
        let ViewNode::List(l) = &n.node else { panic!() };
        assert!(l.is_showing_detail);
        let toggle = &l.actions[0].actions[0];
        assert_eq!((toggle.title.as_str(), toggle.shortcut.as_ref().map(|s| s.pretty()).as_deref()), ("Hide Detail", Some("Ctrl+D")));
        assert_eq!(n.actions[&toggle.id], NativeAction::ToggleShellDetail);
        let off = shell_screen(&history, "", 0, false);
        let ViewNode::List(l) = &off.node else { panic!() };
        assert_eq!(l.actions[0].actions[0].title, "Show Detail");

        let items = &l.sections[0].items;
        assert!(items[0].detail.is_none());
        let ViewNode::List(l) = &n.node else { panic!() };
        let timed = l.sections[0].items[0].detail.as_ref().unwrap();
        assert_eq!(timed.blocks, [DetailBlock::Markdown("```\ngit status\n```".into())]);
        assert_eq!(
            timed.metadata,
            [
                MetaItem::Label { title: "Time".into(), text: crate::shell::local_time(1000 - 120, -3 * 3600), icon: None },
                MetaItem::TagList { title: "CLI".into(), tags: vec![Tag { text: "git".into(), color: None }] },
                MetaItem::Label { title: "Shell".into(), text: "Zsh".into(), icon: Some(icon("terminal", "gray")) },
            ]
        );
        let untimed = l.sections[0].items[1].detail.as_ref().unwrap();
        assert_eq!(untimed.metadata.len(), 2, "no Time when the shell did not record one");
    }

    #[test]
    fn the_cli_is_the_first_word_past_variable_assignments() {
        assert_eq!(cli_of("git status"), "git");
        assert_eq!(cli_of("FOO=1 BAR=x cargo test"), "cargo");
        assert_eq!(cli_of("sudo pacman -Syu"), "sudo");
        assert_eq!(cli_of("a=b"), "a=b", "only assignments: show it as is");
        assert_eq!(cli_of("./run.sh --x=1"), "./run.sh");
        assert_eq!(cli_of(""), "");
    }

    #[test]
    fn shell_exec_screen_offers_to_execute_what_is_typed() {
        let ViewNode::List(l) = &shell_exec_screen("  ").node else { panic!() };
        assert!(!l.filtering && l.sections[0].items.is_empty(), "nothing typed, nothing to run");
        let n = shell_exec_screen(" ps aux | grep flux ");
        let ViewNode::List(l) = &n.node else { panic!() };
        let item = &l.sections[0].items[0];
        assert_eq!(item.title, "Execute \u{201c}ps aux | grep flux\u{201d}");
        assert_eq!(n.actions[&item.actions[0].actions[0].id], NativeAction::ExecShell("ps aux | grep flux".into()));
        assert_eq!(n.actions[&item.actions[0].actions[1].id], NativeAction::RunShell("ps aux | grep flux".into()), "Ctrl+Enter starts it detached");
        assert_eq!(n.actions[&item.actions[0].actions[2].id], NativeAction::CopyAndClose("ps aux | grep flux".into()));
    }

    #[test]
    fn shell_output_shows_the_command_and_what_it_printed_and_how_it_ended() {
        let out = |text: &str, code, timed_out, truncated| ShellOutput { text: text.into(), code, timed_out, truncated };
        let md = |n: &Native| match &n.node {
            ViewNode::Detail(d) => match &d.blocks[0] {
                DetailBlock::Markdown(m) => m.clone(),
                _ => panic!(),
            },
            _ => panic!(),
        };
        let running = shell_output("sleep 1", &[], None);
        let ViewNode::Detail(d) = &running.node else { panic!() };
        assert!(d.is_loading && d.actions.is_empty());
        assert_eq!(md(&running), "```\n$ sleep 1\n```");

        let done = shell_output("echo hi", &[], Some(&out("hi", Some(0), false, false)));
        let ViewNode::Detail(d) = &done.node else { panic!() };
        assert!(!d.is_loading);
        assert_eq!(md(&done), "```\n$ echo hi\nhi\n```");
        let titles: Vec<_> = d.actions.iter().flat_map(|s| s.actions.iter().map(|a| a.title.as_str())).collect();
        assert_eq!(titles, ["Copy to Clipboard", "Copy Command", "Run Again", "Run in Background"]);
        assert_eq!(done.actions[&d.actions[0].actions[0].id], NativeAction::CopyAndClose("hi".into()));
        assert_eq!(done.actions[&d.actions[1].actions[0].id], NativeAction::RerunShell { command: "echo hi".into(), args: vec![] });

        assert!(md(&shell_output("false", &[], Some(&out("", Some(1), false, false)))).ends_with("_Exit code 1_"));
        assert!(md(&shell_output("true", &[], Some(&out("", Some(0), false, false)))).ends_with("_No output._"));
        assert!(md(&shell_output("sleep 99", &[], Some(&out("", None, true, false)))).contains("still running after 30 seconds"));
        assert!(md(&shell_output("yes", &[], Some(&out("y", Some(0), false, true)))).contains("The output was cut"));
        let ViewNode::Detail(d) = &shell_output("x", &[], Some(&out("", Some(0), false, false))).node else { panic!() };
        assert_eq!(d.actions[0].actions[0].title, "Copy Command", "nothing to copy as output when it printed nothing");
    }
}
