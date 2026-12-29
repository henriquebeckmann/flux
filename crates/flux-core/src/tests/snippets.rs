//! Snippets: files in a folder, found on the root, pasted (or copied) with their placeholders filled in.

use super::*;

fn with_folder(t: &mut T) -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    t.core.set_snippets_dir(d.path().to_path_buf());
    d
}

fn submit(t: &mut T, fields: &[(&str, &str)]) -> Vec<Effect> {
    let entry = t.core.nav.top_mut();
    let (Screen::View { node: ViewNode::Form(v), .. }, Some(st)) = (&entry.screen, entry.form.as_mut()) else { panic!("not a form") };
    for (k, val) in fields {
        st.set(v, k, FieldValue::Text((*val).into()));
    }
    t.core.form_submit()
}

#[test]
fn a_snippet_created_in_the_form_is_a_file_found_by_name_or_keyword_and_pasted() {
    let mut t = T::new(60);
    let dir = with_folder(&mut t);
    t.core.open_command("builtin:snippet-create", None);
    submit(&mut t, &[("name", "Signature"), ("keyword", "!sig"), ("text", "Best,\nAna")]);
    assert_eq!(t.core.error(), None);
    assert!(matches!(t.core.screen(), Screen::Root));
    let file = std::fs::read_to_string(dir.path().join("signature.md")).unwrap();
    assert!(file.contains("keyword: \"!sig\"") && file.ends_with("Best,\nAna"));

    t.core.set_query("!sig");
    let row = t.core.item(0).unwrap();
    assert_eq!(row.title, "Signature");
    let tags: Vec<_> = row.accessories.iter().map(|a| a.tag.as_ref().map(|g| g.text.clone()).or_else(|| a.text.clone()).unwrap()).collect();
    assert_eq!(tags, ["!sig", "Snippet"]);
    assert_eq!(t.core.primary_action_title().as_deref(), Some("Paste"));
    assert_eq!(t.core.activate(), [Effect::PasteText("Best,\nAna".into()), Effect::Hide]);

    // Ctrl+Enter copies instead
    t.core.on_show(Instant::now());
    t.core.set_query("signature");
    assert!(t.core.trigger_shortcut(&KeyInput { key: "enter".into(), ctrl: true, ..Default::default() }));
    assert_eq!(t.core.take_effects(), [Effect::CopyText("Best,\nAna".into()), Effect::Hide]);
}

#[test]
fn files_edited_outside_show_up_the_next_time_the_launcher_opens() {
    let mut t = T::new(60);
    let dir = with_folder(&mut t);
    std::fs::write(dir.path().join("todo.md"), "- [ ] {date}").unwrap();
    t.core.on_hide(Instant::now());
    t.core.on_show(Instant::now());
    t.core.set_query("todo");
    assert_eq!(t.core.item(0).unwrap().title, "todo");
    let effects = t.core.activate();
    let [Effect::PasteText(text), Effect::Hide] = effects.as_slice() else { panic!("{effects:?}") };
    assert!(text.starts_with("- [ ] 20") && text.len() == "- [ ] 2026-01-01".len(), "{text}");
}

#[test]
fn arguments_are_asked_for_and_go_in_as_typed() {
    let mut t = T::new(60);
    let _dir = with_folder(&mut t);
    t.core.open_command("builtin:snippet-create", None);
    submit(&mut t, &[("name", "Reply"), ("text", "Hi {argument name=\"Who\"}, {argument}! {argument name=\"who\"}")]);
    t.core.set_query("reply");
    assert!(t.core.activate().is_empty(), "the form comes first");
    let Some(ViewNode::Form(f)) = t.core.top_node() else { panic!() };
    assert_eq!(f.fields.iter().map(|f| f.title.clone().unwrap()).collect::<Vec<_>>(), ["Who", "Argument"]);
    let effects = submit(&mut t, &[("arg1", "Ana & {date}"), ("arg2", "thanks")]);
    assert_eq!(effects, [Effect::PasteText("Hi Ana & {date}, thanks! Ana & {date}".into()), Effect::Hide], "values are not expanded again");
}

#[test]
fn the_screen_edits_duplicates_deletes_and_lists_broken_files() {
    let mut t = T::new(60);
    let dir = with_folder(&mut t);
    std::fs::write(dir.path().join("a.md"), "---\nname: \"Alpha\"\n---\nA").unwrap();
    std::fs::write(dir.path().join("broken.md"), "---\nwhat\n---\n").unwrap();
    t.core.open_command("builtin:snippets", None);
    assert_eq!(t.titles(), ["Alpha", "broken.md"]);
    t.select("Alpha");
    assert!(t.core.trigger_shortcut(&KeyInput { key: "d".into(), ctrl: true, ..Default::default() }));
    assert_eq!(t.titles(), ["Alpha", "Alpha Copy", "broken.md"]);
    assert!(dir.path().join("alpha-copy.md").exists());
    t.select("Alpha");
    assert!(t.core.trigger_shortcut(&KeyInput { key: "e".into(), ctrl: true, ..Default::default() }));
    submit(&mut t, &[("name", "Alpha One")]);
    assert_eq!(t.titles(), ["Alpha Copy", "Alpha One", "broken.md"], "sorted by name");
    assert!(dir.path().join("a.md").exists(), "an edit keeps the file");
    assert!(!dir.path().join("alpha-one.md").exists());
}
