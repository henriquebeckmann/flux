use std::sync::{
    OnceLock,
    atomic::{AtomicBool, Ordering},
};

use gpui::{Rgba, WindowAppearance, rgba};

static LIGHT: AtomicBool = AtomicBool::new(false);
static BLURRED: AtomicBool = AtomicBool::new(false);

pub const RADIUS_WINDOW: f32 = 20.;
pub const RADIUS_ROW: f32 = 12.;
/// The rounded highlight of a list row.
pub const RADIUS_ROW_SELECTED: f32 = 8.;
pub const RADIUS_ICON: f32 = 7.;

pub fn set_appearance(appearance: WindowAppearance) {
    let light = matches!(appearance, WindowAppearance::Light | WindowAppearance::VibrantLight);
    LIGHT.store(light, Ordering::Relaxed);
}

/// Whether the compositor blurs what is behind the window; the surfaces are more translucent when it does.
pub fn set_blurred(blurred: bool) {
    BLURRED.store(blurred, Ordering::Relaxed);
}

static FONT: OnceLock<Option<&'static str>> = OnceLock::new();
static EMOJI_BASE: OnceLock<Option<&'static str>> = OnceLock::new();

/// Primary fonts for emoji cells: none of them has a glyph for ❤ & co., so the color emoji font (a
/// fallback; the toolkit refuses it as primary) is used instead of a monochrome glyph from the UI font.
const EMOJI_BASE_CANDIDATES: [&str; 7] = ["Noto Sans", "Roboto", "Ubuntu", "Cantarell", "Verdana", "Arial", "Liberation Sans"];

const FONT_CANDIDATES: [&str; 6] = ["Inter", "Cantarell", "Noto Sans", "Roboto", "Ubuntu", "DejaVu Sans"];

/// Picks the first installed UI font; with none of them installed the toolkit default stays.
pub fn detect_font(installed: &[String]) {
    let _ = FONT.set(FONT_CANDIDATES.into_iter().find(|c| installed.iter().any(|n| n == c)));
    let _ = EMOJI_BASE.set(EMOJI_BASE_CANDIDATES.into_iter().find(|c| installed.iter().any(|n| n == c)));
}

pub fn emoji_base_font() -> Option<&'static str> {
    EMOJI_BASE.get().copied().flatten()
}

pub fn font() -> Option<&'static str> {
    FONT.get().copied().flatten()
}

fn light() -> bool {
    LIGHT.load(Ordering::Relaxed)
}

fn pick(dark: u32, light_value: u32) -> Rgba {
    rgba(if light() { light_value } else { dark })
}

fn surface(dark_rgb: u32, light_rgb: u32) -> Rgba {
    let alpha = if BLURRED.load(Ordering::Relaxed) { 0xe6 } else { 0xfa };
    rgba(((if light() { light_rgb } else { dark_rgb }) << 8) | alpha)
}

pub fn background() -> Rgba {
    surface(0x1c1c22, 0xf6f6f8)
}
pub fn panel_background() -> Rgba {
    surface(0x26262e, 0xffffff)
}
pub fn border() -> Rgba {
    pick(0xffffff24, 0x00000024)
}
pub fn divider() -> Rgba {
    pick(0xffffff14, 0x0000000f)
}
pub fn text() -> Rgba {
    pick(0xf5f5f7ff, 0x1d1d1fff)
}
pub fn text_dim() -> Rgba {
    pick(0xa1a1aaff, 0x5f5f68ff)
}
/// At least 4.5:1 on the background in both appearances.
pub fn text_faint() -> Rgba {
    pick(0x8e8e9aff, 0x6b6b75ff)
}
pub fn selected() -> Rgba {
    pick(0xffffff24, 0x0000001a)
}
pub fn hover() -> Rgba {
    pick(0xffffff14, 0x0000000d)
}
pub fn accent() -> Rgba {
    pick(0x0a84ffff, 0x007affff)
}
pub fn error() -> Rgba {
    pick(0xff6b6bff, 0xd70015ff)
}
pub fn selection_text() -> Rgba {
    pick(0x0a84ff66, 0x007aff44)
}
pub fn footer_background() -> Rgba {
    pick(0xffffff08, 0x00000008)
}
pub fn chip() -> Rgba {
    pick(0xffffff1a, 0x00000012)
}
pub fn destructive() -> Rgba {
    pick(0xff6b6bff, 0xd70015ff)
}
/// Backdrop behind modal dialogs.
pub fn scrim() -> Rgba {
    pick(0x00000073, 0x00000040)
}
