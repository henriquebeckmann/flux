//! Installed desktop applications: scans the XDG `applications` directories, parses the
//! `.desktop` entries and launches them detached from the launcher.

use std::{
    collections::{HashMap, HashSet},
    os::unix::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use flux_api::{AppAction, AppEntry};

/// Directories searched for `applications/`, most important first.
pub fn data_dirs() -> Vec<PathBuf> {
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    let mut dirs = vec![std::env::var_os("XDG_DATA_HOME").filter(|v| !v.is_empty()).map(PathBuf::from).unwrap_or_else(|| home.join(".local/share"))];
    match std::env::var("XDG_DATA_DIRS") {
        Ok(v) if !v.is_empty() => dirs.extend(v.split(':').filter(|d| !d.is_empty()).map(PathBuf::from)),
        _ => dirs.extend(["/usr/local/share", "/usr/share"].map(PathBuf::from)),
    }
    for extra in [PathBuf::from("/var/lib/flatpak/exports/share"), home.join(".local/share/flatpak/exports/share")] {
        if !dirs.contains(&extra) {
            dirs.push(extra);
        }
    }
    dirs
}

/// Every visible application, sorted by name. Earlier directories win on equal desktop ids.
pub fn scan() -> Vec<AppEntry> {
    scan_dirs(&data_dirs(), &Env::from_system())
}

/// What decides whether an entry is shown to this user.
pub struct Env {
    /// `XDG_CURRENT_DESKTOP`, split on `:`.
    pub desktops: Vec<String>,
    /// Locale candidates for `Name[xx]`, best first (`pt_BR`, `pt`).
    pub locales: Vec<String>,
}

impl Env {
    pub fn from_system() -> Env {
        let desktops = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default().split(':').filter(|d| !d.is_empty()).map(String::from).collect();
        let raw = ["LC_ALL", "LC_MESSAGES", "LANG"].iter().find_map(|k| std::env::var(k).ok().filter(|v| !v.is_empty())).unwrap_or_default();
        let base = raw.split(['.', '@']).next().unwrap_or("").to_string();
        let mut locales = vec![];
        if !base.is_empty() && base != "C" && base != "POSIX" {
            locales.push(base.clone());
            if let Some((lang, _)) = base.split_once('_') {
                locales.push(lang.to_string());
            }
        }
        Env { desktops, locales }
    }
}

pub fn scan_dirs(dirs: &[PathBuf], env: &Env) -> Vec<AppEntry> {
    let icons = IconIndex::new(dirs);
    let mut seen = HashSet::new();
    let mut apps = vec![];
    for dir in dirs {
        let root = dir.join("applications");
        let mut files = vec![];
        collect(&root, &mut files);
        files.sort();
        for file in files {
            let Ok(rel) = file.strip_prefix(&root) else { continue };
            let id = rel.to_string_lossy().replace('/', "-");
            if !seen.insert(id.clone()) {
                continue; // shadowed by a more important directory (even if that one is hidden)
            }
            let Ok(text) = std::fs::read_to_string(&file) else { continue };
            if let Some(app) = parse(&id, &file, &text, env, &icons) {
                apps.push(app);
            }
        }
    }
    apps.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()).then_with(|| a.id.cmp(&b.id)));
    apps
}

fn collect(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for entry in rd.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect(&path, out);
        } else if path.extension().is_some_and(|e| e == "desktop") {
            out.push(path);
        }
    }
}

// ---------------------------------------------------------------- parsing

type Group = HashMap<String, String>;

fn groups(text: &str) -> HashMap<String, Group> {
    let mut out: HashMap<String, Group> = HashMap::new();
    let mut current: Option<String> = None;
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            current = Some(name.to_string());
            out.entry(name.to_string()).or_default();
        } else if let (Some(g), Some((k, v))) = (&current, line.split_once('=')) {
            out.get_mut(g).unwrap().entry(k.trim().to_string()).or_insert_with(|| v.trim().to_string());
        }
    }
    out
}

fn localized(group: &Group, key: &str, env: &Env) -> Option<String> {
    env.locales.iter().find_map(|l| group.get(&format!("{key}[{l}]"))).or_else(|| group.get(key)).filter(|v| !v.is_empty()).cloned()
}

fn list(group: &Group, key: &str) -> Vec<String> {
    group.get(key).map(|v| v.split(';').filter(|s| !s.is_empty()).map(String::from).collect()).unwrap_or_default()
}

fn flag(group: &Group, key: &str) -> bool {
    group.get(key).is_some_and(|v| v == "true")
}

fn parse(id: &str, path: &Path, text: &str, env: &Env, icons: &IconIndex) -> Option<AppEntry> {
    let groups = groups(text);
    let entry = groups.get("Desktop Entry")?;
    if entry.get("Type").map(String::as_str) != Some("Application") || flag(entry, "NoDisplay") || flag(entry, "Hidden") {
        return None;
    }
    let only = list(entry, "OnlyShowIn");
    if !only.is_empty() && !only.iter().any(|d| env.desktops.contains(d)) {
        return None;
    }
    if list(entry, "NotShowIn").iter().any(|d| env.desktops.contains(d)) {
        return None;
    }
    if let Some(try_exec) = entry.get("TryExec").filter(|t| !t.is_empty())
        && !executable_exists(try_exec)
    {
        return None;
    }
    let name = localized(entry, "Name", env)?;
    let exec = split_exec(entry.get("Exec")?);
    if exec.is_empty() {
        return None;
    }
    let mut actions = vec![];
    for action_id in list(entry, "Actions") {
        let Some(group) = groups.get(&format!("Desktop Action {action_id}")) else { continue };
        let (Some(name), Some(exec)) = (localized(group, "Name", env), group.get("Exec").map(|e| split_exec(e))) else { continue };
        if !exec.is_empty() {
            actions.push(AppAction { name, exec });
        }
    }
    let mut keywords = list(entry, "Keywords");
    if let Some(local) = env.locales.iter().find_map(|l| entry.get(&format!("Keywords[{l}]"))) {
        keywords.extend(local.split(';').filter(|s| !s.is_empty()).map(String::from));
    }
    Some(AppEntry {
        id: id.to_string(),
        name,
        comment: localized(entry, "Comment", env),
        icon: entry.get("Icon").and_then(|i| icons.resolve(i)),
        exec,
        terminal: flag(entry, "Terminal"),
        path: path.to_path_buf(),
        actions,
        keywords,
    })
}

/// The names of the executable files in the `PATH` directories: what can start a shell command line.
pub fn path_commands() -> HashSet<String> {
    use std::os::unix::fs::PermissionsExt;
    let Some(path) = std::env::var_os("PATH") else { return HashSet::new() };
    std::env::split_paths(&path)
        .filter_map(|dir| std::fs::read_dir(dir).ok())
        .flatten()
        .flatten()
        .filter(|e| std::fs::metadata(e.path()).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0))
        .filter_map(|e| e.file_name().into_string().ok())
        .collect()
}

pub(crate) fn executable_exists(cmd: &str) -> bool {
    if cmd.contains('/') {
        return Path::new(cmd).is_file();
    }
    std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(cmd).is_file()))
}

/// Splits an `Exec` value into arguments (quotes and backslashes per the spec) and drops the
/// field codes (`%f`, `%U`, …) that need a file or URL; `%%` becomes `%`.
pub fn split_exec(exec: &str) -> Vec<String> {
    let mut args: Vec<String> = vec![];
    let mut cur = String::new();
    let mut started = false;
    let mut quoted = false;
    let mut chars = exec.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                quoted = !quoted;
                started = true;
            }
            '\\' if quoted => {
                if let Some(n) = chars.next() {
                    cur.push(n);
                }
            }
            c if c.is_whitespace() && !quoted => {
                if started {
                    args.push(std::mem::take(&mut cur));
                    started = false;
                }
            }
            c => {
                cur.push(c);
                started = true;
            }
        }
    }
    if started {
        args.push(cur);
    }
    args.into_iter().filter_map(strip_field_codes).collect()
}

fn strip_field_codes(arg: String) -> Option<String> {
    if !arg.contains('%') {
        return Some(arg);
    }
    let mut out = String::new();
    let mut chars = arg.chars();
    while let Some(c) = chars.next() {
        if c != '%' {
            out.push(c);
            continue;
        }
        if let Some('%') = chars.next() {
            out.push('%')
        }
    }
    (!out.is_empty()).then_some(out)
}

// ---------------------------------------------------------------- icons

/// Resolves `Icon=` values to files: absolute paths directly, names through the icon themes.
struct IconIndex {
    roots: Vec<PathBuf>,
}

impl IconIndex {
    fn new(data_dirs: &[PathBuf]) -> IconIndex {
        let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
        let mut roots = vec![home.join(".icons")];
        roots.extend(data_dirs.iter().map(|d| d.join("icons")));
        roots.push(PathBuf::from("/usr/share/pixmaps"));
        IconIndex { roots }
    }

    fn resolve(&self, icon: &str) -> Option<String> {
        if icon.is_empty() {
            return None;
        }
        if icon.starts_with('/') {
            return Path::new(icon).is_file().then(|| icon.to_string());
        }
        let theme = current_theme();
        let mut themes = vec![];
        if let Some(t) = theme {
            themes.push(t);
        }
        themes.push("hicolor".to_string());
        // Bigger raster sizes first, scalable as a fallback.
        const SIZES: [&str; 8] = ["256x256", "128x128", "96x96", "64x64", "512x512", "48x48", "scalable", "32x32"];
        for root in &self.roots {
            for theme in &themes {
                for size in SIZES {
                    for category in ["apps", "applications"] {
                        for ext in ["png", "svg"] {
                            let p = root.join(theme).join(size).join(category).join(format!("{icon}.{ext}"));
                            if p.is_file() {
                                return Some(p.to_string_lossy().into_owned());
                            }
                        }
                    }
                }
            }
            for ext in ["png", "svg"] {
                let p = root.join(format!("{icon}.{ext}"));
                if p.is_file() {
                    return Some(p.to_string_lossy().into_owned());
                }
            }
        }
        None
    }
}

/// The GTK icon theme name, when set in the usual config file.
fn current_theme() -> Option<String> {
    let home = PathBuf::from(std::env::var_os("HOME")?);
    let base = std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()).map(PathBuf::from).unwrap_or_else(|| home.join(".config"));
    for v in ["gtk-4.0", "gtk-3.0"] {
        let Ok(text) = std::fs::read_to_string(base.join(v).join("settings.ini")) else { continue };
        if let Some(t) = text.lines().find_map(|l| l.trim().strip_prefix("gtk-icon-theme-name=")) {
            return Some(t.trim().to_string());
        }
    }
    None
}

// ---------------------------------------------------------------- launching

/// The argv that starts `app` (or one of its actions), wrapped in a terminal when needed.
pub fn command_line(app: &AppEntry, action: Option<usize>) -> Option<Vec<String>> {
    let exec = match action {
        Some(i) => app.actions.get(i)?.exec.clone(),
        None => app.exec.clone(),
    };
    if !app.terminal {
        return Some(exec);
    }
    let mut argv = terminal()?;
    argv.extend(exec);
    Some(argv)
}

fn terminal() -> Option<Vec<String>> {
    if let Some(t) = std::env::var("TERMINAL").ok().filter(|t| !t.is_empty()) {
        let parts: Vec<String> = t.split_whitespace().map(String::from).collect();
        return Some([parts, vec!["-e".into()]].concat());
    }
    for (cmd, flag) in [
        ("xdg-terminal-exec", None),
        ("x-terminal-emulator", Some("-e")),
        ("kitty", None),
        ("alacritty", Some("-e")),
        ("foot", None),
        ("gnome-terminal", Some("--")),
        ("konsole", Some("-e")),
        ("xterm", Some("-e")),
    ] {
        if executable_exists(cmd) {
            return Some(std::iter::once(cmd.to_string()).chain(flag.map(String::from)).collect());
        }
    }
    None
}

/// Starts the application detached: it gets its own session, no stdio, and outlives the launcher.
pub fn launch(app: &AppEntry, action: Option<usize>) -> Result<(), String> {
    let argv = command_line(app, action).ok_or_else(|| format!("cannot start {}: no terminal emulator found", app.name))?;
    let (program, args) = argv.split_first().ok_or_else(|| format!("{} has no command", app.name))?;
    let mut cmd = Command::new(program);
    cmd.args(args);
    spawn_detached(cmd).map_err(|e| format!("cannot start {}: {e}", app.name))
}

/// Makes the child a session leader, so it outlives the launcher and can be signalled as a group.
pub(crate) fn detach_session(cmd: &mut Command) {
    // SAFETY: `setsid` is async-signal-safe and touches no memory of this process.
    unsafe {
        cmd.pre_exec(|| {
            if libc_setsid() < 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
}

/// Runs `cmd` in its own session with no stdio, from `$HOME`, and reaps it in the background.
pub(crate) fn spawn_detached(mut cmd: Command) -> std::io::Result<()> {
    cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    if let Some(home) = std::env::var_os("HOME") {
        cmd.current_dir(home);
    }
    detach_session(&mut cmd);
    let mut child = cmd.spawn()?;
    // Reap the child in the background so it does not stay a zombie while the launcher lives.
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

unsafe extern "C" {
    #[link_name = "setsid"]
    fn libc_setsid() -> i32;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env() -> Env {
        Env { desktops: vec!["Hyprland".into()], locales: vec!["pt_BR".into(), "pt".into()] }
    }

    fn write(dir: &Path, name: &str, body: &str) {
        let apps = dir.join("applications");
        std::fs::create_dir_all(apps.join(Path::new(name).parent().unwrap())).unwrap();
        std::fs::write(apps.join(name), body).unwrap();
    }

    const FIREFOX: &str = "[Desktop Entry]\nType=Application\nName=Firefox\nName[pt_BR]=Firefox Navegador\nComment=Browse the web\nExec=firefox %u\nIcon=/nonexistent.png\nKeywords=web;browser;\nActions=private;\n\n[Desktop Action private]\nName=New Private Window\nExec=firefox --private-window %u\n";

    #[test]
    fn parses_names_actions_and_field_codes() {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), "firefox.desktop", FIREFOX);
        let apps = scan_dirs(&[dir.path().to_path_buf()], &env());
        assert_eq!(apps.len(), 1);
        let app = &apps[0];
        assert_eq!(app.id, "firefox.desktop");
        assert_eq!(app.name, "Firefox Navegador");
        assert_eq!(app.exec, vec!["firefox"]);
        assert_eq!(app.keywords, vec!["web", "browser"]);
        assert_eq!(app.actions, vec![AppAction { name: "New Private Window".into(), exec: vec!["firefox".into(), "--private-window".into()] }]);
        assert_eq!(app.icon, None, "a missing absolute icon is dropped");
    }

    #[test]
    fn hides_nodisplay_hidden_and_other_desktops() {
        let dir = tempfile::tempdir().unwrap();
        let entry = |extra: &str| format!("[Desktop Entry]\nType=Application\nName=X\nExec=x\n{extra}\n");
        write(dir.path(), "a.desktop", &entry("NoDisplay=true"));
        write(dir.path(), "b.desktop", &entry("Hidden=true"));
        write(dir.path(), "c.desktop", &entry("OnlyShowIn=GNOME;"));
        write(dir.path(), "d.desktop", &entry("NotShowIn=Hyprland;"));
        write(dir.path(), "e.desktop", &entry("TryExec=/definitely/not/here"));
        write(dir.path(), "f.desktop", &entry("OnlyShowIn=Hyprland;"));
        write(dir.path(), "g.desktop", "[Desktop Entry]\nType=Link\nName=L\nURL=x\n");
        let ids: Vec<_> = scan_dirs(&[dir.path().to_path_buf()], &env()).into_iter().map(|a| a.id).collect();
        assert_eq!(ids, vec!["f.desktop"]);
    }

    #[test]
    fn earlier_directories_shadow_later_ones() {
        let (user, system) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        write(user.path(), "app.desktop", "[Desktop Entry]\nType=Application\nName=Mine\nExec=mine\n");
        write(system.path(), "app.desktop", "[Desktop Entry]\nType=Application\nName=Theirs\nExec=theirs\n");
        write(system.path(), "sub/other.desktop", "[Desktop Entry]\nType=Application\nName=Other\nExec=other\n");
        let apps = scan_dirs(&[user.path().to_path_buf(), system.path().to_path_buf()], &env());
        let names: Vec<_> = apps.iter().map(|a| (a.id.as_str(), a.name.as_str())).collect();
        assert_eq!(names, vec![("app.desktop", "Mine"), ("sub-other.desktop", "Other")]);
    }

    #[test]
    fn splits_exec_with_quotes_and_field_codes() {
        assert_eq!(split_exec(r#"env FOO=1 "/opt/My App/run" --arg "a b" %U"#), vec!["env", "FOO=1", "/opt/My App/run", "--arg", "a b"]);
        assert_eq!(split_exec("app --pct=100%% %f"), vec!["app", "--pct=100%"]);
        assert_eq!(split_exec(r#"sh -c "echo \"hi\"""#), vec!["sh", "-c", r#"echo "hi""#]);
    }

    #[test]
    fn resolves_icons_from_the_theme_tree() {
        let dir = tempfile::tempdir().unwrap();
        let icon = dir.path().join("icons/hicolor/128x128/apps/foo.png");
        std::fs::create_dir_all(icon.parent().unwrap()).unwrap();
        std::fs::write(&icon, b"png").unwrap();
        write(dir.path(), "foo.desktop", "[Desktop Entry]\nType=Application\nName=Foo\nExec=foo\nIcon=foo\n");
        let apps = scan_dirs(&[dir.path().to_path_buf()], &env());
        assert_eq!(apps[0].icon.as_deref(), Some(icon.to_str().unwrap()));
    }

    #[test]
    fn action_command_line_and_terminal_wrapping() {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), "firefox.desktop", FIREFOX);
        let app = scan_dirs(&[dir.path().to_path_buf()], &env()).remove(0);
        assert_eq!(command_line(&app, None).unwrap(), vec!["firefox"]);
        assert_eq!(command_line(&app, Some(0)).unwrap(), vec!["firefox", "--private-window"]);
        assert_eq!(command_line(&app, Some(1)), None);
    }
}
