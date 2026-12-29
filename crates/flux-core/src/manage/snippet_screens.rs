//! Search Snippets, the form that creates or edits one, and the form that asks for its arguments.

use super::*;
use crate::snippets::Snippet;

pub(crate) const SNIPPET_ICON: &str = "text-quote";
pub(crate) const SNIPPET_TINT: &str = "pink";

/// Search Snippets: every snippet, found by name or keyword, with its text in the detail. `errors` are files that
/// could not be read, listed so a broken one is not silently missing.
pub fn snippets_screen(snippets: &[Snippet], errors: &[String]) -> Native {
    let mut ids = Ids::new();
    let mut items: Vec<ListItem> = snippets
        .iter()
        .map(|s| {
            let paste = ids.action("Paste", NativeAction::PasteSnippet(s.file.clone()));
            let mut copy = ids.action("Copy to Clipboard", NativeAction::CopySnippet(s.file.clone()));
            copy.shortcut = Some(Shortcut::new("enter").ctrl());
            let mut create = ids.action("Create Snippet", NativeAction::CreateSnippet);
            create.shortcut = Some(Shortcut::new("n").ctrl());
            let mut edit = ids.action("Edit Snippet", NativeAction::EditSnippet(s.file.clone()));
            edit.shortcut = Some(Shortcut::new("e").ctrl());
            let mut duplicate = ids.action("Duplicate Snippet", NativeAction::DuplicateSnippet(s.file.clone()));
            duplicate.shortcut = Some(Shortcut::new("d").ctrl());
            let folder = ids.action("Open Snippets Folder", NativeAction::OpenSnippetsFolder);
            let mut delete = ids.action("Delete Snippet", NativeAction::DeleteSnippet(s.file.clone()));
            delete.style = ActionStyle::Destructive;
            delete.confirm = Some(Confirm { title: format!("Delete {}?", s.name), message: Some(format!("{} is removed from the snippets folder.", s.file)) });
            let mut metadata = vec![MetaItem::Label { title: "File".into(), text: s.file.clone(), icon: None }];
            if !s.keyword.is_empty() {
                metadata.insert(0, MetaItem::TagList { title: "Keyword".into(), tags: vec![Tag { text: s.keyword.clone(), color: None }] });
            }
            ListItem {
                key: s.command_id(),
                title: s.name.clone(),
                icon: Some(icon(SNIPPET_ICON, SNIPPET_TINT)),
                accessories: (!s.keyword.is_empty()).then(|| Accessory { tag: Some(Tag { text: s.keyword.clone(), color: None }), ..Default::default() }).into_iter().collect(),
                keywords: vec![s.keyword.clone()],
                actions: vec![
                    ActionSection { title: None, actions: vec![paste, copy] },
                    ActionSection { title: None, actions: vec![create, edit, duplicate, folder] },
                    ActionSection { title: None, actions: vec![delete] },
                ],
                detail: Some(ItemDetail { blocks: vec![DetailBlock::Markdown(fence(&s.text))], metadata }),
                ..Default::default()
            }
        })
        .collect();
    for (i, e) in errors.iter().enumerate() {
        let folder = ids.action("Open Snippets Folder", NativeAction::OpenSnippetsFolder);
        items.push(ListItem {
            key: format!("snippet-error:{i}"),
            title: e.split(':').next().unwrap_or(e).to_string(),
            icon: Some(icon("triangle-alert", "red")),
            accessories: vec![Accessory { tag: Some(Tag { text: "Cannot read".into(), color: Some("red".into()) }), ..Default::default() }],
            actions: vec![ActionSection { title: None, actions: vec![folder] }],
            detail: Some(ItemDetail { blocks: vec![DetailBlock::Markdown(e.clone())], metadata: vec![] }),
            ..Default::default()
        });
    }
    let node = ViewNode::List(ListView {
        title: Some("Snippets".into()),
        search_bar_placeholder: Some("Search snippets\u{2026}".into()),
        is_showing_detail: true,
        empty: EmptyView {
            title: Some("No snippets yet".into()),
            description: Some("Run \"Create Snippet\" from the launcher, or put .md files in the snippets folder".into()),
            icon: Some(icon(SNIPPET_ICON, "gray")),
        },
        sections: vec![Section { key: "all".into(), items, ..Default::default() }],
        pin_scope: Some("builtin:snippets".into()),
        ..Default::default()
    });
    Native { node, actions: ids.map }
}

/// The form to create a snippet, or to change `snippet`.
pub fn snippet_form(snippet: Option<&Snippet>) -> Native {
    let title = if snippet.is_some() { "Edit Snippet" } else { "Create Snippet" };
    let mut name = Field::new("name", FieldKind::Text);
    name.title = Some("Name".into());
    name.placeholder = Some("Email signature".into());
    name.required = true;
    name.autofocus = true;
    name.default = snippet.map(|s| FieldValue::Text(s.name.clone()));
    let mut text = Field::new("text", FieldKind::TextArea { rows: 8 });
    text.title = Some("Text".into());
    text.placeholder = Some("Best regards,\nAna".into());
    text.info = Some("Placeholders: {clipboard}, {date}, {time}, {datetime}, {day}, {uuid}, {argument} or {argument name=\"Who\"} (asked before pasting), {cursor}".into());
    text.required = true;
    text.default = snippet.map(|s| FieldValue::Text(s.text.clone()));
    let mut keyword = Field::new("keyword", FieldKind::Text);
    keyword.title = Some("Keyword".into());
    keyword.placeholder = Some("!sig".into());
    keyword.info = Some("Optional. Type it in the launcher to find the snippet first".into());
    keyword.default = snippet.filter(|s| !s.keyword.is_empty()).map(|s| FieldValue::Text(s.keyword.clone()));
    let node = ViewNode::Form(FormView { title: Some(title.into()), submit_title: Some("Save".into()), fields: vec![name, text, keyword], ..Default::default() });
    Native { node, actions: HashMap::new() }
}

/// The form that asks for the arguments of a snippet (`names`, `""` being the unnamed one) before it is pasted or copied.
pub fn snippet_args_form(snippet: &Snippet, names: &[String], paste: bool) -> Native {
    let fields = names
        .iter()
        .enumerate()
        .map(|(i, n)| {
            let mut f = Field::new(&format!("arg{}", i + 1), FieldKind::Text);
            f.title = Some(if n.is_empty() { "Argument".into() } else { n.clone() });
            f.autofocus = i == 0;
            f
        })
        .collect();
    let node = ViewNode::Form(FormView { title: Some(snippet.name.clone()), submit_title: Some(if paste { "Paste" } else { "Copy" }.into()), fields, ..Default::default() });
    Native { node, actions: HashMap::new() }
}
