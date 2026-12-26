//! Clipboard History and the setting for how many entries it keeps.

use super::*;

/// How many clipboard rows the screen draws at once.
const CLIPBOARD_ROWS: usize = 1000;

/// Longest text shown in the detail's code block.
const CLIPBOARD_PREVIEW_CHARS: usize = 4000;

fn clip_icon(e: &ClipEntry) -> Icon {
    match e.kind {
        ClipKind::Text => icon("file-text", "gray"),
        ClipKind::Link => icon("link", "blue"),
        // no text + a tint: the row draws a tile filled with the colour
        ClipKind::Color => Icon { kind: IconKind::Text(String::new()), tint: clipboard::color(&e.content) },
        ClipKind::Email => icon("at", "orange"),
        ClipKind::Files => icon("file", "gray"),
        ClipKind::Image => {
            Icon { kind: IconKind::Image(Image { source: ImageSource::Path(e.content.clone()), mask: ImageMask::RoundedRectangle, fallback: Some("image".into()) }), tint: None }
        }
    }
}

/// The Clipboard History screen: what was copied, newest first, filtered by the search. `now_micros` is the current
/// time and `utc_offset` the local time zone's distance from UTC in seconds. With `show_detail` each entry carries a
/// preview (text, picture, colour sample) and when it was copied; Ctrl+D switches that on and off.
pub fn clipboard_screen(entries: &[ClipEntry], query: &str, now_micros: i64, utc_offset: i64, show_detail: bool) -> Native {
    let mut ids = Ids::new();
    let query = query.trim();
    let mut matches: Vec<(i32, &ClipEntry)> = entries.iter().filter_map(|e| crate::search::fuzzy_score(query, &clipboard::haystack(e)).map(|s| (s, e))).collect();
    matches.sort_by_key(|(score, _)| std::cmp::Reverse(*score)); // stable: recency breaks ties
    let items = matches
        .into_iter()
        .take(CLIPBOARD_ROWS)
        .map(|(_, e)| {
            let copy = ids.action("Copy to Clipboard", NativeAction::CopyClip { kind: e.kind, content: e.content.clone() });
            let open = matches!(e.kind, ClipKind::Link | ClipKind::Email).then(|| {
                let (title, url) = if e.kind == ClipKind::Email { ("Send Email", format!("mailto:{}", e.content.trim())) } else { ("Open Link", e.content.trim().to_string()) };
                let mut a = ids.action(title, NativeAction::OpenLink(url));
                a.shortcut = Some(Shortcut::new("o").ctrl());
                a
            });
            let delete = ids.action("Delete Entry", NativeAction::DeleteClip(e.id));
            let mut clear = ids.action("Clear History", NativeAction::ClearClipboard);
            clear.style = ActionStyle::Destructive;
            clear.confirm = Some(Confirm { title: "Clear the clipboard history?".into(), message: Some("Everything that was copied is forgotten.".into()) });
            ListItem {
                key: format!("clip:{}", e.id),
                title: clipboard::title(e),
                icon: Some(clip_icon(e)),
                accessories: if show_detail { vec![] } else { vec![Accessory { text: Some(ago((now_micros - e.used_at) / 1_000_000)), ..Default::default() }] },
                actions: vec![
                    ActionSection { title: None, actions: [Some(copy), open].into_iter().flatten().collect() },
                    ActionSection { title: None, actions: vec![delete, clear] },
                ],
                detail: show_detail.then(|| clipboard_detail(e, utc_offset)),
                group: Some(e.kind.as_str().into()),
                ..Default::default()
            }
        })
        .collect();
    let mut toggle = ids.action(if show_detail { "Hide Detail" } else { "Show Detail" }, NativeAction::ToggleClipboardDetail);
    toggle.shortcut = Some(Shortcut::new("d").ctrl());
    let node = ViewNode::List(ListView {
        title: Some("Clipboard History".into()),
        search_bar_placeholder: Some("Type to filter entries\u{2026}".into()),
        filtering: false,
        is_showing_detail: show_detail,
        empty: EmptyView {
            title: Some("Nothing copied yet".into()),
            description: Some("What you copy shows up here while the launcher runs".into()),
            icon: Some(icon("clipboard", "gray")),
        },
        sections: vec![Section { key: "recent".into(), title: Some("Most recent".into()), items, ..Default::default() }],
        filter: Some(ViewFilter {
            all_label: "All Types".into(),
            options: [("text", "Text"), ("link", "Links"), ("email", "Emails"), ("color", "Colors"), ("image", "Images"), ("files", "Files")]
                .map(|(v, t)| plain_option(v, t))
                .into(),
        }),
        actions: vec![ActionSection { title: None, actions: vec![toggle] }],
        ..Default::default()
    });
    Native { node, actions: ids.map }
}

/// The preview of an entry, then where it came from, what it is and when it was copied.
fn clipboard_detail(e: &ClipEntry, utc_offset: i64) -> ItemDetail {
    let label = |title: &str, text: String| MetaItem::Label { title: title.into(), text, icon: None };
    let when = |micros: i64| crate::shell::local_time(micros / 1_000_000, utc_offset);
    let mut metadata = vec![];
    let block = match e.kind {
        ClipKind::Color => DetailBlock::Swatch { color: clipboard::color(&e.content).unwrap_or_else(|| e.content.clone()), label: Some(clipboard::title(e)) },
        ClipKind::Image => DetailBlock::Image(Image { source: ImageSource::Path(e.content.clone()), mask: ImageMask::None, fallback: Some("image".into()) }),
        ClipKind::Files => DetailBlock::Markdown(fence(&clipboard::paths(&e.content).join("\n"))),
        ClipKind::Text | ClipKind::Link | ClipKind::Email => {
            let text: String = e.content.chars().take(CLIPBOARD_PREVIEW_CHARS).collect();
            DetailBlock::Markdown(fence(&text))
        }
    };
    if !e.app.is_empty() {
        metadata.push(label("Application", e.app.clone()));
    }
    metadata.push(label("Content type", e.kind.label().into()));
    match e.kind {
        ClipKind::Image if !e.info.is_empty() => metadata.push(label("Dimensions", e.info.clone())),
        ClipKind::Files => {
            let paths = clipboard::paths(&e.content);
            if let [one] = paths.as_slice() {
                metadata.push(label("Name", clipboard::file_name(one).into()));
                metadata.push(label("Path", one.clone()));
                metadata.push(label("Type", clipboard::file_type(one)));
            } else {
                metadata.push(label("Items", paths.len().to_string()));
            }
        }
        _ => {}
    }
    metadata.push(label("Times copied", e.times.to_string()));
    metadata.push(label("Last copied", when(e.used_at)));
    metadata.push(label("First copied", when(e.first_at)));
    ItemDetail { blocks: vec![block], metadata }
}

/// The dropdown value that means "the number typed below".
pub(crate) const LIMIT_CUSTOM: &str = "custom";

/// Settings > Clipboard History Limit as a form: a dropdown with the usual numbers (the default marked) and
/// "Custom\u{2026}", plus a field for the number when Custom is chosen. The core handles the submit itself.
pub fn clipboard_limit_form(options: &[usize], default: usize, range: &std::ops::RangeInclusive<usize>, current: usize) -> Native {
    let mut choices: Vec<FieldOption> = options
        .iter()
        .map(|n| FieldOption { value: n.to_string(), title: if *n == default { format!("{n} items (default)") } else { format!("{n} items") }, icon: None, section: None })
        .collect();
    choices.push(FieldOption { value: LIMIT_CUSTOM.into(), title: "Custom\u{2026}".into(), icon: None, section: None });
    let custom = !options.contains(&current);
    let mut keep = Field::new("limit", FieldKind::Dropdown { options: choices });
    keep.title = Some("Keep".into());
    keep.info = Some("How many copied items Clipboard History remembers; the oldest go first".into());
    keep.default = Some(FieldValue::Text(if custom { LIMIT_CUSTOM.into() } else { current.to_string() }));
    keep.autofocus = true;
    let mut amount = Field::new("custom", FieldKind::Text);
    amount.title = Some("Custom amount".into());
    amount.placeholder = Some(format!("Between {} and {}", range.start(), range.end()));
    amount.info = Some("Used when Keep is set to Custom".into());
    amount.default = custom.then(|| FieldValue::Text(current.to_string()));
    let node = ViewNode::Form(FormView { title: Some("Clipboard History Limit".into()), submit_title: Some("Save".into()), fields: vec![keep, amount], ..Default::default() });
    Native { node, actions: HashMap::new() }
}

/// Settings > Clipboard History Limit as a list: the numbers to choose from; `current` is ticked (and listed even if it is not
/// one of the usual numbers, e.g. set in the database by hand).
#[allow(dead_code)] // the list version, kept in case the form is not wanted
pub fn clipboard_limit_list(options: &[usize], current: usize) -> Native {
    let mut ids = Ids::new();
    let mut all: Vec<usize> = options.to_vec();
    if !all.contains(&current) {
        all.push(current);
        all.sort_unstable();
    }
    let items = all
        .into_iter()
        .map(|n| {
            let choose = ids.action("Keep This Many", NativeAction::SetClipboardLimit(n));
            ListItem {
                key: format!("limit:{n}"),
                title: format!("{n} items"),
                icon: Some(if n == current { icon("check", "green") } else { icon("clipboard", "gray") }),
                accessories: if n == current { vec![Accessory { tag: Some(Tag { text: "Current".into(), color: Some("green".into()) }), ..Default::default() }] } else { vec![] },
                actions: vec![ActionSection { title: None, actions: vec![choose] }],
                ..Default::default()
            }
        })
        .collect();
    let node = ViewNode::List(ListView {
        title: Some("Clipboard History Limit".into()),
        search_bar_placeholder: Some("Search\u{2026}".into()),
        sections: vec![Section { key: "all".into(), items, ..Default::default() }],
        ..Default::default()
    });
    Native { node, actions: ids.map }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clip(id: i64, kind: ClipKind, content: &str, info: &str) -> ClipEntry {
        ClipEntry {
            id,
            kind,
            content: content.into(),
            hash: format!("h{id}"),
            info: info.into(),
            app: "firefox".into(),
            times: 2,
            first_at: 1_000_000_000,
            used_at: 1_000_000_000 + 120_000_000,
        }
    }

    #[test]
    fn clipboard_screen_lists_entries_with_their_icons_and_actions() {
        let entries = [
            clip(1, ClipKind::Text, "hello", ""),
            clip(2, ClipKind::Link, "https://a.org", ""),
            clip(3, ClipKind::Color, "#ff6363", ""),
            clip(4, ClipKind::Image, "/c/1.png", "4\u{d7}4"),
            clip(5, ClipKind::Email, "me@a.org", ""),
        ];
        let n = clipboard_screen(&entries, "", 1_000_000_000 + 300_000_000, 0, false);
        let ViewNode::List(l) = &n.node else { panic!() };
        let f = l.filter.as_ref().expect("clipboard has a type filter");
        let groups: Vec<_> = l.items().filter_map(|i| i.group.as_deref()).collect();
        assert!(groups.iter().all(|g| f.options.iter().any(|o| o.value == *g)), "every entry's kind is a filter option: {groups:?}");
        assert!(!l.filtering && !l.is_showing_detail);
        assert_eq!(l.sections[0].title.as_deref(), Some("Most recent"));
        let items = &l.sections[0].items;
        assert_eq!(items.iter().map(|i| i.title.as_str()).collect::<Vec<_>>(), ["hello", "https://a.org", "#FF6363", "Image (4\u{d7}4)", "me@a.org"]);
        assert_eq!(items[0].accessories[0].text.as_deref(), Some("3 min ago"), "how long ago while there is no detail");
        assert_eq!(items[2].icon.as_ref().unwrap().tint.as_deref(), Some("#FF6363"), "a colour is its own icon");
        assert!(matches!(items[3].icon.as_ref().unwrap().kind, IconKind::Image(_)), "an image is its own thumbnail");
        assert!(items.iter().all(|i| i.detail.is_none()));
        let acts: Vec<_> = items[0].actions.iter().flat_map(|s| s.actions.iter()).collect();
        assert_eq!(acts.iter().map(|a| a.title.as_str()).collect::<Vec<_>>(), ["Copy to Clipboard", "Delete Entry", "Clear History"]);
        assert_eq!(n.actions[&acts[0].id], NativeAction::CopyClip { kind: ClipKind::Text, content: "hello".into() });
        assert_eq!(n.actions[&acts[1].id], NativeAction::DeleteClip(1));
        assert_eq!(n.actions[&acts[2].id], NativeAction::ClearClipboard);
        assert_eq!((acts[2].style, acts[2].confirm.is_some()), (ActionStyle::Destructive, true));
        let link: Vec<_> = items[1].actions.iter().flat_map(|s| s.actions.iter()).collect();
        assert_eq!(link.iter().map(|a| a.title.as_str()).collect::<Vec<_>>(), ["Copy to Clipboard", "Open Link", "Delete Entry", "Clear History"], "only links can be opened");
        assert_eq!(link[1].shortcut.as_ref().map(|s| s.pretty()).as_deref(), Some("Ctrl+O"));
        assert_eq!(n.actions[&link[1].id], NativeAction::OpenLink("https://a.org".into()));
        assert!(matches!(&items[2].icon.as_ref().unwrap().kind, IconKind::Text(t) if t.is_empty()), "a colour is a swatch: no glyph, just the tint");
        let mail: Vec<_> = items[4].actions.iter().flat_map(|s| s.actions.iter()).collect();
        assert_eq!((mail[1].title.as_str(), mail[1].shortcut.as_ref().map(|s| s.pretty()).as_deref()), ("Send Email", Some("Ctrl+O")));
        assert_eq!(n.actions[&mail[1].id], NativeAction::OpenLink("mailto:me@a.org".into()));
        assert_eq!(items[4].icon, Some(icon("at", "orange")));

        let ViewNode::List(l) = &clipboard_screen(&entries, "https", 0, 0, false).node else { panic!() };
        assert_eq!(l.sections[0].items.iter().map(|i| i.key.as_str()).collect::<Vec<_>>(), ["clip:2"]);
    }

    #[test]
    fn clipboard_detail_previews_the_entry_and_says_where_and_when_it_was_copied() {
        let entries = [
            clip(1, ClipKind::Text, "hello", ""),
            clip(2, ClipKind::Color, "#fa0", ""),
            clip(3, ClipKind::Image, "/c/1.png", "4\u{d7}4"),
            clip(4, ClipKind::Files, "file:///h/a%20b.png", ""),
        ];
        let n = clipboard_screen(&entries, "", 0, -3 * 3600, true);
        let ViewNode::List(l) = &n.node else { panic!() };
        assert!(l.is_showing_detail);
        let toggle = &l.actions[0].actions[0];
        assert_eq!((toggle.title.as_str(), n.actions[&toggle.id].clone()), ("Hide Detail", NativeAction::ToggleClipboardDetail));
        let d = |i: usize| l.sections[0].items[i].detail.as_ref().unwrap();
        let label = |i: usize, title: &str| {
            d(i).metadata.iter().find_map(|m| match m {
                MetaItem::Label { title: t, text, .. } if t == title => Some(text.clone()),
                _ => None,
            })
        };
        assert_eq!(d(0).blocks, [DetailBlock::Markdown("```\nhello\n```".into())]);
        assert_eq!(d(1).blocks, [DetailBlock::Swatch { color: "#FFAA00".into(), label: Some("#FFAA00".into()) }]);
        assert!(matches!(&d(2).blocks[..], [DetailBlock::Image(Image { source: ImageSource::Path(p), .. })] if p == "/c/1.png"));
        assert_eq!(label(0, "Application").as_deref(), Some("firefox"));
        assert_eq!((label(0, "Content type").as_deref(), label(0, "Times copied").as_deref()), (Some("Text"), Some("2")));
        assert_eq!(label(0, "First copied"), Some(crate::shell::local_time(1000, -3 * 3600)));
        assert_eq!(label(0, "Last copied"), Some(crate::shell::local_time(1120, -3 * 3600)));
        assert_eq!(label(2, "Dimensions").as_deref(), Some("4\u{d7}4"));
        assert_eq!((label(3, "Name").as_deref(), label(3, "Path").as_deref(), label(3, "Type").as_deref()), (Some("a b.png"), Some("/h/a b.png"), Some("PNG image")));
    }
}
