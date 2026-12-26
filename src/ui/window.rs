use flux_core::Core;
use gpui::{
    App, AppContext, Bounds, Entity, WindowBackgroundAppearance, WindowBounds, WindowHandle, WindowKind, WindowOptions,
    layer_shell::{KeyboardInteractivity, Layer, LayerShellOptions},
    px, size,
};

use super::{launcher::Launcher, theme};

/// The launcher's size, limited to 90 % of the screen on small outputs.
pub fn card_size(cx: &App, (width, height): (u32, u32)) -> gpui::Size<gpui::Pixels> {
    let max = cx.primary_display().map(|d| (f32::from(d.bounds().size.width) * 0.9, f32::from(d.bounds().size.height) * 0.9));
    let fit = |wanted: u32, max: Option<f32>| max.map_or(wanted as f32, |m| (wanted as f32).min(m.max(240.)));
    size(px(fit(width, max.map(|m| m.0))), px(fit(height, max.map(|m| m.1))))
}

fn options(kind: WindowKind, dimensions: (u32, u32), cx: &App) -> WindowOptions {
    WindowOptions {
        titlebar: None,
        // For layer-shell the size applies; with no anchors the compositor centers the surface.
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, card_size(cx, dimensions), cx))),
        app_id: Some("dev.flux.Launcher".into()),
        window_background: WindowBackgroundAppearance::Transparent,
        focus: true,
        kind,
        is_movable: false,
        is_resizable: false,
        ..Default::default()
    }
}

/// Opens the launcher window: layer-shell (Wayland, rofi/dmenu style) or, if the
/// compositor does not support it, a centered pop-up window (X11 etc.).
pub fn open_launcher(cx: &mut App, core: Entity<Core>) -> anyhow::Result<WindowHandle<Launcher>> {
    theme::set_appearance(cx.window_appearance());
    theme::set_blurred(false);
    theme::detect_font(&cx.text_system().all_font_names());
    let layer = WindowKind::LayerShell(LayerShellOptions {
        namespace: "flux".into(),
        layer: Layer::Overlay,
        keyboard_interactivity: KeyboardInteractivity::Exclusive,
        ..Default::default()
    });
    let dimensions = core.read(cx).launcher_size().dimensions();
    let first = cx.open_window(options(layer, dimensions, cx), {
        let core = core.clone();
        move |window, cx| cx.new(|cx| Launcher::new(core, window, cx))
    });
    match first {
        Ok(handle) => {
            log::info!("launcher window: layer-shell");
            Ok(handle)
        }
        Err(e) => {
            log::warn!("layer-shell unavailable ({e}); falling back to a pop-up window");
            let handle = cx.open_window(options(WindowKind::PopUp, dimensions, cx), move |window, cx| cx.new(|cx| Launcher::new(core, window, cx)))?;
            log::info!("launcher window: pop-up");
            Ok(handle)
        }
    }
}
