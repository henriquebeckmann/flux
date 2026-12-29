use super::*;
use tokio::sync::mpsc::UnboundedReceiver;

mod apps;
mod calculator;
mod clipboard_history;
mod command_switches;
mod commands;
mod confirm;
mod custom_commands;
mod detail;
mod fallbacks;
mod forms;
mod grid;
mod launcher_items;
mod lifecycle;
mod management;
mod permissions;
mod quicklink;
mod settings;
mod shell_history;
mod snippets;
mod views;

struct T {
    core: Core,
    rx: UnboundedReceiver<RuntimeRequest>,
}

impl T {
    fn new(reset_secs: u64) -> T {
        let (rt, rx) = RuntimeHandle::detached();
        let mut core = Core::new(Arc::new(Db::open_in_memory().unwrap()), rt, Duration::from_secs(reset_secs));
        core.on_event(RuntimeEvent::CommandsRegistered(vec![
            cmd("demo:hello", "Hello", CommandMode::View),
            cmd("demo:sync", "Sync", CommandMode::NoView),
            cmd("demo:__preferences", "Configure Demo", CommandMode::View),
        ]));
        T { core, rx }
    }

    fn sent(&mut self) -> Vec<RuntimeRequest> {
        let mut v = vec![];
        while let Ok(r) = self.rx.try_recv() {
            v.push(r);
        }
        v
    }

    fn select(&mut self, title: &str) {
        let i = (0..self.core.item_count()).position(|i| self.core.item(i).unwrap().title == title).unwrap_or_else(|| panic!("no row {title}"));
        self.core.set_selected(i);
    }

    fn titles(&self) -> Vec<String> {
        (0..self.core.item_count()).map(|i| self.core.item(i).unwrap().title).collect()
    }

    fn push(&mut self, view_id: u64, view: ViewNode) {
        self.core.on_event(RuntimeEvent::Nav(NavEvent::Push { view_id, view }));
    }

    fn update(&mut self, view_id: u64, from: &ViewNode, to: &ViewNode) {
        let patch = diff_views(from, to).expect("views differ");
        self.core.on_event(RuntimeEvent::Nav(NavEvent::Update { view_id, patch }));
    }
}

fn cmd(id: &str, title: &str, mode: CommandMode) -> CommandInfo {
    CommandInfo { id: id.into(), title: title.into(), subtitle: None, icon: None, mode, extension: Some("demo".into()), confirm: None, disabled_by_default: false }
}

fn act(id: u64, title: &str, shortcut: Option<&str>) -> ActionSpec {
    ActionSpec { id, title: title.into(), shortcut: shortcut.map(|s| Shortcut::parse(s).unwrap()), ..Default::default() }
}

fn item(key: &str, title: &str, actions: Vec<ActionSection>) -> ListItem {
    ListItem { key: key.into(), title: title.into(), actions, ..Default::default() }
}

fn section(key: &str, title: Option<&str>, items: Vec<ListItem>) -> Section<ListItem> {
    Section { key: key.into(), title: title.map(String::from), items, ..Default::default() }
}

fn list_view() -> ViewNode {
    ViewNode::List(ListView {
        title: Some("Things".into()),
        sections: vec![section(
            "s",
            None,
            vec![
                item("a", "Alpha", vec![ActionSection { title: None, actions: vec![act(1, "Open", None), act(2, "Copy", None), act(3, "Custom", Some("ctrl+d"))] }]),
                item("b", "Beta", vec![]),
            ],
        )],
        actions: vec![ActionSection { title: Some("Global".into()), actions: vec![act(9, "Refresh", None)] }],
        ..Default::default()
    })
}

fn open_list(t: &mut T) {
    t.select("Hello");
    t.core.activate();
    t.push(1, list_view());
    t.sent();
}

fn sectioned() -> ViewNode {
    ViewNode::List(ListView {
        sections: vec![
            section("fruit", Some("Fruit"), vec![item("apple", "Apple", vec![]), item("banana", "Banana", vec![])]),
            section("veg", Some("Vegetables"), vec![item("carrot", "Carrot", vec![]), item("beet", "Beet", vec![])]),
        ],
        ..Default::default()
    })
}

fn info(name: &str, status: ExtensionStatus, enabled: bool, source: ExtensionSource) -> ExtensionInfo {
    ExtensionInfo {
        name: name.into(),
        title: name.to_uppercase(),
        version: "1.0.0".into(),
        description: None,
        author: None,
        license: None,
        dir: format!("/ext/{name}"),
        source,
        enabled,
        status,
        permissions: vec![],
        allowed_hosts: vec![],
        commands: vec![],
        isolation: String::new(),
        revoked_permissions: vec![],
    }
}

fn firefox() -> AppEntry {
    AppEntry {
        id: "firefox.desktop".into(),
        name: "Firefox".into(),
        comment: Some("Browse the web".into()),
        icon: None,
        exec: vec!["firefox".into()],
        terminal: false,
        path: "/usr/share/applications/firefox.desktop".into(),
        actions: vec![AppAction { name: "New Private Window".into(), exec: vec!["firefox".into(), "--private-window".into()] }],
        keywords: vec![],
    }
}

fn gimp() -> AppEntry {
    AppEntry { id: "gimp.desktop".into(), name: "GIMP".into(), path: "/usr/share/applications/gimp.desktop".into(), exec: vec!["gimp".into()], ..firefox() }
}

fn copied(kind: &str, content: &str, hash: &str, info: &str) -> ClipCapture {
    ClipCapture { kind: kind.into(), content: content.into(), hash: hash.into(), info: info.into(), app: "firefox".into() }
}

fn quicklink_form_submit(t: &mut T, name: &str, url: &str, keyword: &str) {
    let entry = t.core.nav.top_mut();
    let (Screen::View { node: ViewNode::Form(v), .. }, Some(st)) = (&entry.screen, entry.form.as_mut()) else { panic!("not the quicklink form") };
    st.set(v, "name", FieldValue::Text(name.into()));
    st.set(v, "url", FieldValue::Text(url.into()));
    st.set(v, "keyword", FieldValue::Text(keyword.into()));
    t.core.form_submit();
}

/// Creates a quicklink through the "Create Quicklink" command, as the user would.
fn create_quicklink(t: &mut T, name: &str, url: &str, keyword: &str) {
    t.core.set_query("Create Quicklink");
    t.select("Create Quicklink");
    t.core.activate();
    quicklink_form_submit(t, name, url, keyword);
    assert_eq!(t.core.error(), None);
    t.core.set_query("");
}

fn quicklink_row(t: &mut T, title: &str) {
    t.core.set_query("Search Quicklinks");
    t.select("Search Quicklinks");
    t.core.activate();
    t.select(title);
}
