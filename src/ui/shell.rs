//! Application shell: owns the (optional) launcher window and the long-lived [`Core`].
//! The window is created on show and removed on hide; the state survives in `Core`.

use std::{path::PathBuf, time::Instant};

use flux_core::{Core, Effect};
use gpui::{App, Context, Entity, Global, Window, WindowHandle};

use super::{launcher::Launcher, window};

pub struct Shell {
    core: Entity<Core>,
    window: Option<WindowHandle<Launcher>>,
    socket: PathBuf,
}

impl Global for Shell {}

pub fn install(cx: &mut App, core: Entity<Core>, socket: PathBuf) {
    cx.set_global(Shell { core, window: None, socket });
}

pub fn core(cx: &App) -> Entity<Core> {
    cx.global::<Shell>().core.clone()
}

pub fn is_visible(cx: &App) -> bool {
    cx.global::<Shell>().window.is_some()
}

/// Shows the launcher (or focuses it if it is already open).
pub fn show(cx: &mut App) {
    if let Some(handle) = cx.global::<Shell>().window {
        if handle.update(cx, |_, window, _| window.activate_window()).is_ok() {
            return;
        }
        cx.global_mut::<Shell>().window = None; // the window disappeared behind our back
    }
    let core = core(cx);
    let was_reset = core.update(cx, |core, _| core.on_show(Instant::now()));
    log::debug!("show (state reset: {was_reset})");
    match window::open_launcher(cx, core) {
        Ok(handle) => cx.global_mut::<Shell>().window = Some(handle),
        Err(e) => log::error!("could not open the launcher window: {e:#}"),
    }
}

/// Hides the launcher from outside its window (daemon commands, runtime events).
pub fn hide(cx: &mut App) {
    let Some(handle) = cx.global_mut::<Shell>().window.take() else { return };
    core(cx).update(cx, |core, _| core.on_hide(Instant::now()));
    let _ = handle.update(cx, |_, window, _| window.remove_window());
}

/// Hides the launcher from inside one of its own event handlers.
pub fn hide_from_window(core: &Entity<Core>, window: &mut Window, cx: &mut Context<Launcher>) {
    cx.global_mut::<Shell>().window = None;
    core.update(cx, |core, _| core.on_hide(Instant::now()));
    window.remove_window();
}

/// `flux run <id>`: the launcher on the root, with that command already open.
pub fn run(cx: &mut App, id: &str, text: Option<&str>) {
    show(cx);
    let effects = core(cx).update(cx, |core, cx| {
        let effects = core.open_command(id, text);
        cx.notify();
        effects
    });
    apply(effects, cx);
}

pub fn toggle(cx: &mut App) {
    if is_visible(cx) { hide(cx) } else { show(cx) }
}

pub fn quit(cx: &mut App) {
    let shell = cx.global::<Shell>();
    shell.core.read(cx).shutdown();
    flux_platform::ipc::remove_socket(&shell.socket);
    cx.quit();
}

/// Applies effects produced outside a window (runtime events).
pub fn apply(effects: Vec<Effect>, cx: &mut App) {
    for e in effects {
        match e {
            Effect::Hide => hide(cx),
            Effect::Quit => quit(cx),
            other => apply_one(other, cx),
        }
    }
}

/// Effects that talk to the desktop rather than to the window.
pub fn apply_one(effect: Effect, cx: &mut App) {
    match effect {
        Effect::OpenUrl(url) => open_url(url, cx),
        Effect::OpenPath(path) => cx.open_with_system(std::path::Path::new(&path)),
        Effect::CopyText(text) => cx.write_to_clipboard(gpui::ClipboardItem::new_string(text)),
        Effect::PasteText(text) => paste_text(text, cx),
        Effect::LaunchApp { app, action } => launch_app(*app, action, cx),
        Effect::RescanApps => rescan_apps(cx),
        Effect::RunShell(command) => run_shell(command, vec![], cx),
        Effect::RunScript { command, args } => run_shell(command, args, cx),
        Effect::LoadShellHistory => load_shell_history(cx),
        Effect::CopyClip { kind, content } => copy_clip(kind, content, cx),
        Effect::LoadClipboard => load_clipboard(cx),
        Effect::DeleteFiles(paths) => {
            cx.background_executor().spawn(async move { flux_platform::clipboard::remove_files(&paths) }).detach();
        }
        Effect::ExecShell { view, command, args } => exec_shell(view, command, args, cx),
        Effect::Hide | Effect::Quit | Effect::ResizeLauncher(..) => {}
    }
}

/// Reads the installed applications in the background and hands them to the core.
pub fn rescan_apps(cx: &mut App) {
    let core = cx.global::<Shell>().core.clone();
    let scan = cx.background_executor().spawn(async { (flux_platform::apps::scan(), flux_platform::apps::path_commands()) });
    cx.spawn(async move |cx| {
        let (apps, path_commands) = scan.await;
        core.update(cx, |core, cx| {
            core.set_path_commands(path_commands);
            core.set_apps(apps);
            cx.notify();
        });
    })
    .detach();
}

/// Pastes the text into the window behind the launcher (which is hiding meanwhile). Without `wtype` it is only copied,
/// and a notification says so; without `wl-copy` the launcher's own clipboard holds it.
fn paste_text(text: String, cx: &mut App) {
    let task = cx.background_executor().spawn({
        let text = text.clone();
        async move { flux_platform::paste::paste(&text) }
    });
    cx.spawn(async move |cx| match task.await {
        Ok(flux_platform::paste::Pasted::Pasted) => {}
        Ok(flux_platform::paste::Pasted::Copied(why)) => {
            log::warn!("pasting: {why}");
            flux_platform::paste::notify("Copied to the clipboard", "Install wtype to paste straight into the window");
        }
        Err(e) => {
            log::warn!("pasting: {e}");
            cx.update(|cx| cx.write_to_clipboard(gpui::ClipboardItem::new_string(text)));
            flux_platform::paste::notify("Copied to the clipboard", "Paste it with Ctrl+V");
        }
    })
    .detach();
}

/// Puts an image or a list of files from the clipboard history back on the clipboard (`wl-copy`, which works
/// without the launcher having focus).
fn copy_clip(kind: flux_core::clipboard::ClipKind, content: String, cx: &mut App) {
    cx.background_executor()
        .spawn(async move {
            if let Err(e) = flux_platform::clipboard::copy(kind.as_str(), &content) {
                log::warn!("could not copy the clipboard entry: {e}");
            }
        })
        .detach();
}

/// Reads the local time zone for the times of the clipboard history.
fn load_clipboard(cx: &mut App) {
    let core = cx.global::<Shell>().core.clone();
    let read = cx.background_executor().spawn(async { flux_platform::shell::utc_offset_secs() });
    cx.spawn(async move |cx| {
        let offset = read.await;
        core.update(cx, |core, cx| {
            core.set_utc_offset(offset);
            cx.notify();
        });
    })
    .detach();
}

/// Reads the shell history in the background and hands it to the core.
fn load_shell_history(cx: &mut App) {
    let core = cx.global::<Shell>().core.clone();
    let read = cx.background_executor().spawn(async {
        let (shell, data) = flux_platform::shell::read_history();
        flux_core::shell::load(&shell, &data, flux_platform::shell::utc_offset_secs())
    });
    cx.spawn(async move |cx| {
        let history = read.await;
        core.update(cx, |core, cx| {
            core.set_shell_history(history);
            cx.notify();
        });
    })
    .detach();
}

/// Runs a command in the background and shows what it printed in the output screen `view`.
/// `args` are positional parameters (`$1`…).
fn exec_shell(view: u64, command: String, args: Vec<String>, cx: &mut App) {
    let core = cx.global::<Shell>().core.clone();
    let (cmd, a) = (command.clone(), args.clone());
    let task = cx.background_executor().spawn(async move { flux_platform::shell::run_captured_args(&cmd, &a) });
    cx.spawn(async move |cx| {
        let output = task.await;
        core.update(cx, |core, cx| {
            core.set_shell_output(view, &command, &args, output);
            cx.notify();
        });
    })
    .detach();
}

/// Runs a command with the user's shell (`args` as `$1`…) without blocking the UI; a failure to start brings the
/// launcher back with the error.
fn run_shell(command: String, args: Vec<String>, cx: &mut App) {
    let core = cx.global::<Shell>().core.clone();
    let task = cx.background_executor().spawn(async move { flux_platform::shell::run_args(&command, &args) });
    cx.spawn(async move |cx| {
        if let Err(message) = task.await {
            log::warn!("{message}");
            core.update(cx, |core, cx| {
                core.set_error(message);
                cx.notify();
            });
            cx.update(show);
        }
    })
    .detach();
}

/// Starts the application without blocking the UI; a failure brings the launcher back with the error.
/// Opens a link in the browser that is already running; only when none is, the desktop's default handler starts one.
fn open_url(url: String, cx: &mut App) {
    let task = cx.background_executor().spawn({
        let url = url.clone();
        async move { flux_platform::browser::open_in_running(&url) }
    });
    cx.spawn(async move |cx| {
        if !task.await {
            cx.update(|cx| cx.open_url(&url));
        }
    })
    .detach();
}

fn launch_app(app: flux_api::AppEntry, action: Option<usize>, cx: &mut App) {
    let core = cx.global::<Shell>().core.clone();
    let task = cx.background_executor().spawn(async move { flux_platform::apps::launch(&app, action) });
    cx.spawn(async move |cx| {
        if let Err(message) = task.await {
            log::warn!("{message}");
            core.update(cx, |core, cx| {
                core.set_error(message);
                cx.notify();
            });
            cx.update(show);
        }
    })
    .detach();
}

/// Runs the file chooser with the launcher hidden, then stores the result in the open form and
/// shows the launcher again. Errors (no portal) are reported in the footer.
pub fn pick_files(field: String, title: String, multiple: bool, directories: bool, cx: &mut App) {
    log::info!("file picker: requested for field '{field}' (multiple: {multiple}, directories: {directories})");
    let core = core(cx);
    let existing: Vec<String> = core.read(cx).form().map(|(_, s)| s.list(&field).to_vec()).unwrap_or_default();
    // Hide from a fresh task, not from inside the launcher's own key/click handler: removing a
    // window while it is being updated fails silently and would leave it covering the dialog.
    cx.spawn(async move |cx| {
        let task = cx.update(|cx| {
            hide(cx);
            log::info!("file picker: launcher hidden, opening the dialog");
            cx.background_executor().spawn(async move { flux_platform::files::pick_blocking(&title, multiple, directories) })
        });
        let result = task.await;
        log::info!("file picker: dialog finished: {:?}", result.as_ref().map(|p| p.len()));
        cx.update(|cx| {
            core.update(cx, |c, cx| {
                match result {
                    Ok(paths) if !paths.is_empty() => {
                        let mut list = if multiple { existing } else { vec![] };
                        for p in paths {
                            let p = p.to_string_lossy().into_owned();
                            if !list.contains(&p) {
                                list.push(p);
                            }
                        }
                        c.form_set(&field, flux_api::FieldValue::List(list));
                    }
                    Ok(_) => {}
                    Err(e) => c.set_error(format!("{e}. Type a path in the field instead.")),
                }
                cx.notify();
            });
            show(cx);
            log::info!("file picker: launcher shown again");
        });
        // The dialog is still closing when the window appears and may keep the keyboard focus:
        // ask for it again a moment later.
        cx.background_executor().timer(std::time::Duration::from_millis(250)).await;
        cx.update(show);
    })
    .detach();
}
