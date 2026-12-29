//! Design tokens: spacing, radii, sizes and the colours of the launcher.
//!
//! Neutral colours come from one alpha ramp (`ramp`): white ink at a fixed alpha over the dark surface, black ink at
//! a matched alpha over the light one, never a gray. The surface itself is a scrim over the compositor's blur when
//! there is one, and an almost opaque fill when there is not.

use std::sync::{
    OnceLock,
    atomic::{AtomicBool, Ordering},
};

use gpui::{Rgba, WindowAppearance, rgba};

static LIGHT: AtomicBool = AtomicBool::new(false);
static BLURRED: AtomicBool = AtomicBool::new(false);

/// Gaps and insets.
#[allow(dead_code)]
pub mod spacing {
    pub const XXS: f32 = 2.;
    pub const XS: f32 = 4.;
    pub const SM: f32 = 6.;
    pub const MD: f32 = 8.;
    pub const LG: f32 = 10.;
    pub const XL: f32 = 12.;
    pub const DIALOG_INSET: f32 = 18.;
    pub const XXL: f32 = 20.;
    /// From a section title to its first row.
    pub const SECTION_HEADER_BOTTOM: f32 = 6.;
    /// Above every section title except the list's first.
    pub const SECTION: f32 = 14.;
}

/// Corner radii. Where two corners are seen together the inner one is the outer minus the gap between them
/// (`MENU_PANEL` 16 − `spacing::SM` 6 = `MENU_ROW` 10).
#[allow(dead_code)]
pub mod radius {
    pub const PANEL: f32 = 26.;
    pub const ROW: f32 = 10.;
    pub const CARD: f32 = 10.;
    pub const FORM_FIELD: f32 = 10.;
    pub const DIALOG: f32 = 20.;
    pub const MENU_PANEL: f32 = 16.;
    pub const MENU_ROW: f32 = 10.;
    pub const BAR_CONTROL: f32 = 8.;
    pub const THUMBNAIL: f32 = 6.;
    pub const KEY_CAP: f32 = 6.;
    pub const ICON: f32 = 7.;
}

/// Fixed sizes.
#[allow(dead_code)]
pub mod size {
    pub const HEADER: f32 = 36.;
    pub const HEADER_PADDING: f32 = 10.;
    pub const BOTTOM_BAR: f32 = 52.;
    pub const RESULT_ROW_ICON: f32 = 26.;
    pub const KEY_CAP: f32 = 18.;
    pub const MENU_BUTTON: f32 = 36.;
    pub const BAR_BUTTON: f32 = 28.;
    pub const MENU_WIDTH: f32 = 276.;
    pub const FILTER_MENU_WIDTH: f32 = 220.;
    pub const MENU_ICON: f32 = 20.;
    pub const LIST_PREVIEW_WIDTH: f32 = 290.;
    pub const DIALOG_WIDTH: f32 = 420.;
    pub const DIALOG_BUTTON: f32 = 34.;
    pub const SEARCH_TEXT: f32 = 20.;
}

pub fn set_appearance(appearance: WindowAppearance) {
    let light = matches!(appearance, WindowAppearance::Light | WindowAppearance::VibrantLight);
    LIGHT.store(light, Ordering::Relaxed);
}

/// Whether the compositor blurs what is behind the window; the surface is a translucent scrim when it does.
pub fn set_blurred(blurred: bool) {
    BLURRED.store(blurred, Ordering::Relaxed);
}

pub fn is_blurred() -> bool {
    BLURRED.load(Ordering::Relaxed)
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

/// Ink at an alpha: white over the dark surface, black over the light one.
fn ramp_for(light: bool, dark_alpha: f32, light_alpha: f32) -> Rgba {
    if light { Rgba { r: 0., g: 0., b: 0., a: light_alpha } } else { Rgba { r: 1., g: 1., b: 1., a: dark_alpha } }
}

pub fn ramp(dark_alpha: f32, light_alpha: f32) -> Rgba {
    ramp_for(light(), dark_alpha, light_alpha)
}

fn opaque_surface(dark_rgb: u32, light_rgb: u32, alpha: u32) -> Rgba {
    rgba(((if light() { light_rgb } else { dark_rgb }) << 8) | alpha)
}

/// The panel's own surface: a scrim over the blur, or an almost opaque fill without one.
pub fn panel_scrim() -> Rgba {
    if is_blurred() { pick(0x00000066, 0xffffff8c) } else { opaque_surface(0x1c1c22, 0xf6f6f8, 0xfa) }
}

/// Surfaces floating over the panel (menus, pills, dialogs). There is no blur inside the window, so they stay
/// nearly opaque to keep what is under them from showing through.
pub fn floating_surface() -> Rgba {
    opaque_surface(0x26262e, 0xffffff, 0xfc)
}

// The ramp. Dark is the design; light is the same stop with the ink inverted.
pub fn selection() -> Rgba {
    ramp(0.10, 0.09)
}
pub fn row_hover() -> Rgba {
    ramp(0.05, 0.045)
}
pub fn menu_hover() -> Rgba {
    ramp(0.10, 0.09)
}
pub fn separator() -> Rgba {
    ramp(0.10, 0.12)
}
/// Filled keycaps, chips and glyph tiles.
pub fn control_surface() -> Rgba {
    ramp(0.10, 0.08)
}
/// Outlined keycaps and control borders.
pub fn border() -> Rgba {
    ramp(0.20, 0.18)
}
/// The panel's edge.
pub fn hairline() -> Rgba {
    ramp(0.12, 0.12)
}
pub fn text_primary() -> Rgba {
    ramp(1.0, 0.88)
}
pub fn text_secondary() -> Rgba {
    ramp(0.62, 0.62)
}
/// Placeholders and trailing kind labels. Over the opaque fallback it is a little stronger, so it keeps a 4.5:1
/// contrast on the surface; over the blur the scrim beneath decides.
pub fn text_tertiary() -> Rgba {
    if is_blurred() { ramp(0.45, 0.50) } else { ramp(0.52, 0.58) }
}
pub fn card_fill() -> Rgba {
    ramp(0.05, 0.04)
}
pub fn card_stroke() -> Rgba {
    ramp(0.10, 0.10)
}

// Older names, kept while the views move to the ramp's names.
pub fn panel_background() -> Rgba {
    floating_surface()
}
pub fn divider() -> Rgba {
    separator()
}
pub fn text() -> Rgba {
    text_primary()
}
pub fn text_dim() -> Rgba {
    text_secondary()
}
pub fn text_faint() -> Rgba {
    text_tertiary()
}
pub fn selected() -> Rgba {
    selection()
}
pub fn hover() -> Rgba {
    row_hover()
}
pub fn chip() -> Rgba {
    control_surface()
}

// Fixed hues.
pub fn accent() -> Rgba {
    pick(0x0a84ffff, 0x007affff)
}
pub fn error() -> Rgba {
    pick(0xff6b6bff, 0xd70015ff)
}
pub fn selection_text() -> Rgba {
    pick(0x0a84ff66, 0x007aff44)
}
pub fn destructive() -> Rgba {
    pick(0xff6b6bff, 0xd70015ff)
}
/// Backdrop behind modal dialogs.
pub fn scrim() -> Rgba {
    pick(0x00000073, 0x00000040)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn over(ink: Rgba, bg: (f32, f32, f32)) -> (f32, f32, f32) {
        let mix = |i: f32, b: f32| i * ink.a + b * (1. - ink.a);
        (mix(ink.r, bg.0), mix(ink.g, bg.1), mix(ink.b, bg.2))
    }

    fn luminance((r, g, b): (f32, f32, f32)) -> f32 {
        let lin = |c: f32| if c <= 0.03928 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) };
        0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b)
    }

    fn contrast(a: (f32, f32, f32), b: (f32, f32, f32)) -> f32 {
        let (la, lb) = (luminance(a), luminance(b));
        (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
    }

    fn rgb(hex: u32) -> (f32, f32, f32) {
        (((hex >> 16) & 0xff) as f32 / 255., ((hex >> 8) & 0xff) as f32 / 255., (hex & 0xff) as f32 / 255.)
    }

    #[test]
    fn the_ramp_inverts_the_ink_between_appearances() {
        let dark = ramp_for(false, 0.10, 0.09);
        let light = ramp_for(true, 0.10, 0.09);
        assert_eq!((dark.r, dark.g, dark.b, dark.a), (1., 1., 1., 0.10));
        assert_eq!((light.r, light.g, light.b, light.a), (0., 0., 0., 0.09));
    }

    #[test]
    fn tertiary_text_reads_on_the_opaque_surface() {
        for (light, bg) in [(false, rgb(0x1c1c22)), (true, rgb(0xf6f6f8))] {
            let ink = if light { ramp_for(true, 0.52, 0.58) } else { ramp_for(false, 0.52, 0.58) };
            let c = contrast(over(ink, bg), bg);
            assert!(c >= 4.5, "light={light}: {c}");
        }
    }
}
