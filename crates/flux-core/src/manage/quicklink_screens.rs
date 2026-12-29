//! The Quicklinks screen and the form that creates or edits one.

use super::*;

/// The Quicklinks screen: every saved link, filtered by the search on its name, link and keyword.
pub fn quicklinks_screen(links: &[Quicklink]) -> Native {
    let mut ids = Ids::new();
    let (mut found, mut searches) = (Vec::new(), Vec::new());
    for l in links {
        let item = {
            let open = ids.action("Open in Browser", NativeAction::OpenQuicklink(l.id));
            let mut edit = ids.action("Edit Quicklink", NativeAction::EditQuicklink(l.id));
            edit.shortcut = Some(Shortcut::new("e").ctrl());
            let mut duplicate = ids.action("Duplicate Quicklink", NativeAction::DuplicateQuicklink(l.id));
            duplicate.shortcut = Some(Shortcut::new("d").ctrl());
            let copy = ids.action("Copy Link", NativeAction::CopyAndClose(l.url.clone()));
            let mut delete = ids.action("Delete Quicklink", NativeAction::DeleteQuicklink(l.id));
            delete.style = ActionStyle::Destructive;
            delete.confirm = Some(Confirm { title: format!("Delete {}?", l.name), message: Some("The quicklink is removed from the launcher.".into()) });
            let mut create = ids.action("Create Quicklink", NativeAction::CreateQuicklink);
            create.shortcut = Some(Shortcut::new("n").ctrl());
            ListItem {
                key: format!("ql:{}", l.id),
                title: l.name.clone(),
                subtitle: Some(l.url.clone()),
                icon: Some(crate::quicklinks::icon(l)),
                accessories: [
                    (l.kind == Kind::Search).then(|| Accessory { tag: Some(Tag { text: "Search".into(), color: Some("purple".into()) }), ..Default::default() }),
                    (!l.keyword.is_empty()).then(|| Accessory { tag: Some(Tag { text: l.keyword.clone(), color: None }), ..Default::default() }),
                ]
                .into_iter()
                .flatten()
                .collect(),
                keywords: vec![l.keyword.clone()],
                actions: vec![
                    ActionSection { title: None, actions: vec![open, copy] },
                    ActionSection { title: None, actions: vec![create, edit, duplicate] },
                    ActionSection { title: None, actions: vec![delete] },
                ],
                ..Default::default()
            }
        };
        if l.kind == Kind::Search { &mut searches } else { &mut found }.push(item);
    }
    let node = ViewNode::List(ListView {
        title: Some("Quicklinks".into()),
        search_bar_placeholder: Some("Search quicklinks\u{2026}".into()),
        empty: EmptyView {
            title: Some("No quicklinks yet".into()),
            description: Some("Run \"Create Quicklink\" from the launcher to save your first link".into()),
            icon: Some(icon("link", "gray")),
        },
        sections: vec![Section { key: "link".into(), items: found, ..Default::default() }, Section { key: "search".into(), items: searches, ..Default::default() }],
        filter: Some(ViewFilter { all_label: "All Quicklinks".into(), options: vec![plain_option("link", "Links"), plain_option("search", "Searches")] }),
        pin_scope: Some("builtin:quicklinks".into()),
        ..Default::default()
    });
    Native { node, actions: ids.map }
}

/// The form to create a quicklink, or to change `link`.
pub fn quicklink_form(link: Option<&Quicklink>) -> Native {
    let title = if link.is_some() { "Edit Quicklink" } else { "Create Quicklink" };
    let mut kind = Field::new(
        "kind",
        FieldKind::Dropdown {
            options: vec![
                FieldOption { value: Kind::Link.as_str().into(), title: "Link".into(), icon: None, section: None },
                FieldOption { value: Kind::Search.as_str().into(), title: "Search".into(), icon: None, section: None },
            ],
        },
    );
    kind.title = Some("Type".into());
    kind.info = Some("Link opens when you find it by name or keyword. Search is also offered for anything you type in the launcher, and what you typed goes into {query}".into());
    kind.default = Some(FieldValue::Text(link.map_or(Kind::Link, |l| l.kind).as_str().into()));
    let mut name = Field::new("name", FieldKind::Text);
    name.title = Some("Name".into());
    name.placeholder = Some("GitHub".into());
    name.required = true;
    name.autofocus = true;
    name.default = link.map(|l| FieldValue::Text(l.name.clone()));
    let mut url = Field::new("url", FieldKind::Text);
    url.title = Some("Link".into());
    url.placeholder = Some("https://github.com/search?q={query}".into());
    url.info = Some("http, https or mailto. Placeholders: {query} is what you type after the keyword, {clipboard} the last text you copied, {date} today (YYYY-MM-DD), {time}, {datetime}, {day}, {uuid}".into());
    url.required = true;
    url.default = link.map(|l| FieldValue::Text(l.url.clone()));
    let mut keyword = Field::new("keyword", FieldKind::Text);
    keyword.title = Some("Keyword".into());
    keyword.placeholder = Some("gh".into());
    keyword.info = Some("Optional. Type it in the launcher to find the link first; with {query}, text after it fills the link (\"gh rust\")".into());
    keyword.default = link.filter(|l| !l.keyword.is_empty()).map(|l| FieldValue::Text(l.keyword.clone()));
    let node = ViewNode::Form(FormView { title: Some(title.into()), submit_title: Some("Save".into()), fields: vec![name, kind, url, keyword], ..Default::default() });
    Native { node, actions: HashMap::new() }
}

/// The form that gives a command or an application an alias (`current`, if it has one).
pub fn alias_form(title: &str, current: Option<&str>) -> Native {
    let mut alias = Field::new("alias", FieldKind::Text);
    alias.title = Some("Alias".into());
    alias.placeholder = Some("ff".into());
    alias.autofocus = true;
    alias.info = Some(format!("One word that finds \u{201c}{title}\u{201d} first in the launcher. Leave it empty to remove the alias"));
    alias.default = current.map(|a| FieldValue::Text(a.into()));
    let node = ViewNode::Form(FormView { title: Some(format!("Alias for {title}")), submit_title: Some("Save".into()), fields: vec![alias], ..Default::default() });
    Native { node, actions: HashMap::new() }
}
