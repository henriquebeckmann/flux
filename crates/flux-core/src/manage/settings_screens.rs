//! Settings and its sub-screens (Reset to Root, Launcher Size, Applications, Fallback Commands).

use super::*;

/// The Settings home: one row per section.
pub fn settings_list(history_enabled: bool, error_sound: bool, root_subtitles: bool, clip_limit: usize, size: crate::LauncherSize, reset_after: std::time::Duration) -> Native {
    let mut ids = Ids::new();
    let open = ids.action("Open", NativeAction::OpenApplications);
    let open_fallbacks = ids.action("Open", NativeAction::OpenFallbacks);
    let toggle = ids.action(if history_enabled { "Disable" } else { "Enable" }, NativeAction::SetHistoryEnabled(!history_enabled));
    let sound = ids.action(if error_sound { "Disable" } else { "Enable" }, NativeAction::SetErrorSound(!error_sound));
    let subtitles = ids.action(if root_subtitles { "Disable" } else { "Enable" }, NativeAction::SetRootSubtitles(!root_subtitles));
    let mut reset = ids.action("Reset", NativeAction::ResetHistory);
    reset.style = ActionStyle::Destructive;
    reset.confirm = Some(Confirm {
        title: "Reset usage history?".into(),
        message: Some("The ranking of applications and commands starts from scratch. Hidden applications stay hidden.".into()),
    });
    let open_limit = ids.action("Choose", NativeAction::OpenClipboardLimit);
    let open_size = ids.action("Choose", NativeAction::OpenLauncherSize);
    let open_reset = ids.action("Choose", NativeAction::OpenResetPolicy);
    let items = vec![
        ListItem {
            key: "applications".into(),
            title: "Applications".into(),
            subtitle: Some("Choose which installed applications the launcher shows".into()),
            icon: Some(icon("app", "blue")),
            actions: vec![ActionSection { title: None, actions: vec![open] }],
            ..Default::default()
        },
        ListItem {
            key: "fallbacks".into(),
            title: "Fallback Commands".into(),
            subtitle: Some("What the launcher offers to do with what you typed, below the results".into()),
            icon: Some(icon("list-ordered", "purple")),
            actions: vec![ActionSection { title: None, actions: vec![open_fallbacks] }],
            ..Default::default()
        },
        ListItem {
            key: "usage-history".into(),
            title: "Usage History".into(),
            subtitle: Some("Remember what you open and search to rank the results; off keeps the list alphabetical".into()),
            icon: Some(icon("clock", "orange")),
            accessories: vec![Accessory {
                tag: Some(Tag { text: if history_enabled { "On" } else { "Off" }.into(), color: Some(if history_enabled { "green" } else { "gray" }.into()) }),
                ..Default::default()
            }],
            actions: vec![ActionSection { title: None, actions: vec![toggle] }],
            ..Default::default()
        },
        ListItem {
            key: "error-sound".into(),
            title: "Error Sound".into(),
            subtitle: Some("Play the system sound when a key has nothing to do, like Backspace on a field with no text".into()),
            icon: Some(icon("bell", "pink")),
            accessories: vec![Accessory {
                tag: Some(Tag { text: if error_sound { "On" } else { "Off" }.into(), color: Some(if error_sound { "green" } else { "gray" }.into()) }),
                ..Default::default()
            }],
            actions: vec![ActionSection { title: None, actions: vec![sound] }],
            ..Default::default()
        },
        ListItem {
            key: "root-descriptions".into(),
            title: "Root Descriptions".into(),
            subtitle: Some("Show a second line under each result in the root search: the app's comment, the command's description or the link".into()),
            icon: Some(icon("subtitles", "gray")),
            accessories: vec![Accessory {
                tag: Some(Tag { text: if root_subtitles { "On" } else { "Off" }.into(), color: Some(if root_subtitles { "green" } else { "gray" }.into()) }),
                ..Default::default()
            }],
            actions: vec![ActionSection { title: None, actions: vec![subtitles] }],
            ..Default::default()
        },
        ListItem {
            key: "clipboard-limit".into(),
            title: "Clipboard History Limit".into(),
            subtitle: Some("How many copied items Clipboard History keeps; the oldest go first".into()),
            icon: Some(icon("clipboard", "purple")),
            accessories: vec![Accessory { tag: Some(Tag { text: format!("{clip_limit} items"), color: Some("gray".into()) }), ..Default::default() }],
            actions: vec![ActionSection { title: None, actions: vec![open_limit] }],
            ..Default::default()
        },
        ListItem {
            key: "launcher-size".into(),
            title: "Launcher Size".into(),
            subtitle: Some("How big the launcher window is".into()),
            icon: Some(icon("app", "green")),
            accessories: vec![Accessory { tag: Some(Tag { text: size.label().into(), color: Some("gray".into()) }), ..Default::default() }],
            actions: vec![ActionSection { title: None, actions: vec![open_size] }],
            ..Default::default()
        },
        ListItem {
            key: "reset-to-root".into(),
            title: "Reset to Root".into(),
            subtitle: Some("When the launcher forgets the screen and search you left and starts over".into()),
            icon: Some(icon("refresh", "yellow")),
            accessories: vec![Accessory { tag: Some(Tag { text: crate::reset_policy::label_of(reset_after), color: Some("gray".into()) }), ..Default::default() }],
            actions: vec![ActionSection { title: None, actions: vec![open_reset] }],
            ..Default::default()
        },
        ListItem {
            key: "reset-history".into(),
            title: "Reset Usage History".into(),
            subtitle: Some("Forget how often and how recently things were used, and the recent searches".into()),
            icon: Some(icon("history", "red")),
            actions: vec![ActionSection { title: None, actions: vec![reset] }],
            ..Default::default()
        },
    ];
    let node = ViewNode::List(ListView {
        title: Some("Settings".into()),
        search_bar_placeholder: Some("Search settings…".into()),
        sections: vec![Section { key: "all".into(), items, ..Default::default() }],
        ..Default::default()
    });
    Native { node, actions: ids.map }
}

/// Settings > Reset to Root: when to start over, the one matching `current` ticked (none if only `config.toml` sets it).
pub fn reset_policy_list(current: std::time::Duration) -> Native {
    let mut ids = Ids::new();
    let now = crate::ResetPolicy::from_duration(current);
    let items = crate::ResetPolicy::ALL
        .into_iter()
        .map(|policy| {
            let choose = ids.action("Use This", NativeAction::SetResetPolicy(policy));
            ListItem {
                key: format!("reset:{}", policy.as_str()),
                title: policy.label().into(),
                subtitle: Some(policy.description().into()),
                icon: Some(if Some(policy) == now { icon("check", "green") } else { icon("refresh", "gray") }),
                accessories: if Some(policy) == now {
                    vec![Accessory { tag: Some(Tag { text: "Current".into(), color: Some("green".into()) }), ..Default::default() }]
                } else {
                    vec![]
                },
                actions: vec![ActionSection { title: None, actions: vec![choose] }],
                ..Default::default()
            }
        })
        .collect();
    let node = ViewNode::List(ListView {
        title: Some("Reset to Root".into()),
        search_bar_placeholder: Some("Search\u{2026}".into()),
        selected_key: now.map(|p| format!("reset:{}", p.as_str())),
        sections: vec![Section { key: "all".into(), items, ..Default::default() }],
        ..Default::default()
    });
    Native { node, actions: ids.map }
}

/// Settings > Launcher Size: the sizes to choose from, `current` ticked.
pub fn launcher_size_list(current: crate::LauncherSize) -> Native {
    let mut ids = Ids::new();
    let items = crate::LauncherSize::ALL
        .into_iter()
        .map(|size| {
            let (w, h) = size.dimensions();
            let choose = ids.action("Use This Size", NativeAction::SetLauncherSize(size));
            ListItem {
                key: format!("size:{}", size.as_str()),
                title: size.label().into(),
                subtitle: Some(format!("{w} \u{d7} {h}")),
                icon: Some(if size == current { icon("check", "green") } else { icon("app", "gray") }),
                accessories: if size == current {
                    vec![Accessory { tag: Some(Tag { text: "Current".into(), color: Some("green".into()) }), ..Default::default() }]
                } else {
                    vec![]
                },
                actions: vec![ActionSection { title: None, actions: vec![choose] }],
                ..Default::default()
            }
        })
        .collect();
    let node = ViewNode::List(ListView {
        title: Some("Launcher Size".into()),
        search_bar_placeholder: Some("Search\u{2026}".into()),
        selected_key: Some(format!("size:{}", current.as_str())),
        sections: vec![Section { key: "all".into(), items, ..Default::default() }],
        ..Default::default()
    });
    Native { node, actions: ids.map }
}

pub fn applications_list(apps: &[AppEntry], hidden: &std::collections::HashSet<String>) -> Native {
    let mut ids = Ids::new();
    let items = apps
        .iter()
        .map(|a| {
            let is_hidden = hidden.contains(&a.id);
            let toggle = ids.action(if is_hidden { "Show in Launcher" } else { "Hide from Launcher" }, NativeAction::SetAppHidden { id: a.id.clone(), hidden: !is_hidden });
            let icon = match &a.icon {
                Some(path) => Icon { kind: IconKind::Image(Image { source: ImageSource::Path(path.clone()), mask: ImageMask::None, fallback: Some("app".into()) }), tint: None },
                None => icon("app", "gray"),
            };
            ListItem {
                key: a.id.clone(),
                title: a.name.clone(),
                subtitle: a.comment.clone(),
                icon: Some(icon),
                accessories: if is_hidden { vec![Accessory { tag: Some(Tag { text: "Hidden".into(), color: Some("gray".into()) }), ..Default::default() }] } else { vec![] },
                keywords: a.keywords.clone(),
                group: None,
                actions: vec![ActionSection { title: None, actions: vec![toggle] }],
                detail: None,
            }
        })
        .collect();
    let node = ViewNode::List(ListView {
        title: Some("Applications".into()),
        search_bar_placeholder: Some("Search applications…".into()),
        empty: EmptyView { title: Some("No applications found".into()), description: None, icon: Some(icon("app", "gray")) },
        sections: vec![Section { key: "all".into(), items, ..Default::default() }],
        ..Default::default()
    });
    Native { node, actions: ids.map }
}

/// Settings > Fallback Commands: every fallback in its order, Enter turns one on or off, Ctrl+Shift+Up/Down moves it.
pub fn fallbacks_list(fallbacks: &[crate::fallbacks::Fallback]) -> Native {
    let mut ids = Ids::new();
    let last = fallbacks.len().saturating_sub(1);
    let items = fallbacks
        .iter()
        .enumerate()
        .map(|(i, f)| {
            let toggle = ids.action(if f.enabled { "Disable" } else { "Enable" }, NativeAction::SetFallbackEnabled { id: f.id.clone(), enabled: !f.enabled });
            let mut moves = vec![];
            if i > 0 {
                let mut up = ids.action("Move Up", NativeAction::MoveFallback { id: f.id.clone(), delta: -1 });
                up.shortcut = Shortcut::parse("ctrl+shift+up").ok();
                up.icon = Some(Icon::from_str("arrow-up"));
                moves.push(up);
            }
            if i < last {
                let mut down = ids.action("Move Down", NativeAction::MoveFallback { id: f.id.clone(), delta: 1 });
                down.shortcut = Shortcut::parse("ctrl+shift+down").ok();
                down.icon = Some(Icon::from_str("arrow-down"));
                moves.push(down);
            }
            ListItem {
                key: f.id.clone(),
                title: f.name.clone(),
                icon: Some(icon(f.icon, if f.enabled { "purple" } else { "gray" })),
                accessories: vec![Accessory {
                    tag: Some(if f.enabled { Tag { text: "On".into(), color: Some("green".into()) } } else { Tag { text: "Off".into(), color: Some("gray".into()) } }),
                    ..Default::default()
                }],
                actions: vec![ActionSection { title: None, actions: vec![toggle] }, ActionSection { title: None, actions: moves }],
                ..Default::default()
            }
        })
        .collect();
    let node = ViewNode::List(ListView {
        title: Some("Fallback Commands".into()),
        search_bar_placeholder: Some("Search fallback commands\u{2026}".into()),
        empty: EmptyView { title: Some("No fallback commands".into()), description: None, icon: Some(icon("list-ordered", "gray")) },
        sections: vec![Section {
            key: "all".into(),
            title: Some("Offered in this order for what you type".into()),
            subtitle: Some("Search quicklinks appear here too".into()),
            items,
        }],
        ..Default::default()
    });
    Native { node, actions: ids.map }
}
