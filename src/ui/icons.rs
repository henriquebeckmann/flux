//! Built-in icon set (original 24×24 line drawings, embedded in the binary) and the rendering of
//! `Icon`/`Image` values. SVGs are tinted with the text colour, images are loaded by GPUI from
//! local files or from the download cache.

use std::{borrow::Cow, collections::HashMap, path::PathBuf};

use anyhow::Result;
use flux_api::{COLOR_NAMES, Icon, IconKind, Image, ImageMask, ImageSource};
use gpui::{
    AnyElement, AssetSource, Div, Hsla, IntoElement, ObjectFit, Rgba, SharedString, StyledImage, div, img, linear_color_stop, linear_gradient, prelude::*, px, relative, rgb, svg,
};

use super::{images::Images, theme};

include!(concat!(env!("OUT_DIR"), "/lucide_icons.rs"));

/// Serves the bundled Lucide icons to GPUI as `icons/<name>.svg` (old names resolve through `flux_api::ICON_ALIASES`).
pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        let Some(name) = path.strip_prefix("icons/").and_then(|p| p.strip_suffix(".svg")) else { return Ok(None) };
        let Some(file) = flux_api::builtin_icon_file(name) else { return Ok(None) };
        Ok(LUCIDE_ICONS.binary_search_by_key(&file, |(n, _)| n).ok().map(|i| Cow::Borrowed(LUCIDE_ICONS[i].1)))
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        Ok(if path.trim_end_matches('/') == "icons" { LUCIDE_ICONS.iter().map(|(n, _)| SharedString::from(format!("icons/{n}.svg"))).collect() } else { vec![] })
    }
}

/// Palette for named colors (tags, tints).
pub fn named_color(name: &str) -> Hsla {
    let c: Rgba = match name {
        "red" => rgb(0xff_45_3a),
        "orange" => rgb(0xff_9f_0a),
        "yellow" => rgb(0xff_d6_0a),
        "green" => rgb(0x30_d1_58),
        "blue" => rgb(0x0a_84_ff),
        "purple" => rgb(0xbf_5a_f2),
        "pink" => rgb(0xff_37_5f),
        "gray" => rgb(0x8e_8e_93),
        hex if hex.starts_with('#') => {
            let h = &hex[1..];
            let h: String = if h.len() == 3 { h.chars().flat_map(|c| [c, c]).collect() } else { h.to_string() };
            rgb(u32::from_str_radix(&h, 16).unwrap_or(0x9a9aa8))
        }
        _ => theme::text_dim(),
    };
    c.into()
}

pub fn tint_or(tint: &Option<String>, fallback: Hsla) -> Hsla {
    tint.as_deref().map(named_color).unwrap_or(fallback)
}

/// A square icon of `size` px.
pub fn render_icon(icon: &Icon, size: f32, fallback_color: Hsla, cx: &mut gpui::App) -> AnyElement {
    let color = tint_or(&icon.tint, fallback_color);
    match &icon.kind {
        IconKind::Named(name) => svg().path(format!("icons/{name}.svg")).size(px(size)).flex_none().text_color(color).into_any_element(),
        IconKind::Text(t) => {
            let glyph: String = t.chars().take(2).collect();
            div().size(px(size)).flex_none().flex().items_center().justify_center().text_size(px(size * 0.85)).text_color(color).child(glyph).into_any_element()
        }
        // Remote pictures (favicons, avatars) fill their whole box and look bigger than the glyphs and the
        // local application icons beside them, so they are drawn a little smaller, centred in the same box.
        IconKind::Image(image) if matches!(image.source, ImageSource::Url(_)) => {
            let inner = (size * REMOTE_ICON_SCALE).round();
            div()
                .size(px(size))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .child(render_image(image, inner, inner, ObjectFit::Cover, fallback_color, cx))
                .into_any_element()
        }
        IconKind::Image(image) => render_image(image, size, size, ObjectFit::Cover, fallback_color, cx),
    }
}

/// How much of its box a remote image icon fills.
const REMOTE_ICON_SCALE: f32 = 1.0;

/// Tile colors used when an icon has no tint of its own; picked from the icon name so it stays stable.
const TILE_COLORS: [&str; 6] = ["blue", "green", "orange", "purple", "pink", "red"];

fn tile_color(key: &str) -> Hsla {
    let hash = key.bytes().fold(0usize, |h, b| h.wrapping_mul(31).wrapping_add(b as usize));
    named_color(TILE_COLORS[hash % TILE_COLORS.len()])
}

/// An icon on a rounded, colored tile, `size` px square. Built-in and text icons get a tile
/// (the tint, or a stable color derived from the name, fills it); images keep their own look.
pub fn render_tile(icon: &Icon, size: f32, cx: &mut gpui::App) -> AnyElement {
    let (glyph, key) = match &icon.kind {
        IconKind::Image(image) => return render_image(image, size, size, ObjectFit::Cover, theme::text_dim().into(), cx),
        IconKind::Named(name) => (None, name.to_string()),
        IconKind::Text(t) => (Some(t.chars().take(2).collect::<String>()), t.clone()),
    };
    let tile = div().size(px(size)).flex_none().flex().items_center().justify_center().rounded(px(theme::radius::ICON));
    // A text icon with no text but a tint is a colour sample: the tile itself is filled with it.
    if let (Some(g), Some(tint)) = (&glyph, &icon.tint)
        && g.is_empty()
    {
        return tile.bg(named_color(tint)).border_1().border_color(theme::divider()).into_any_element();
    }
    let base = icon.tint.as_deref().map(named_color).unwrap_or_else(|| tile_color(&key));
    match glyph {
        Some(g) => apple_tile(tile, size, base, div().text_size(px(size * 0.75)).text_color(gpui::white()).child(g).into_any_element()),
        None => apple_tile(tile, size, base, render_icon(&Icon { kind: icon.kind.clone(), tint: None }, size * 0.60, gpui::white(), cx)),
    }
}

/// iOS/macOS app-icon look: a squircle-ish rounded square (corner radius ≈ 22% of the side) filled with a
/// vertical gradient of the colour (lighter on top), a hairline inner edge and a faint top sheen.
fn apple_tile(tile: Div, size: f32, base: Hsla, content: AnyElement) -> AnyElement {
    let white = gpui::white();
    let radius = px(size * 0.2237);
    let top = Hsla { l: (base.l + 0.07).min(1.), s: base.s, ..base };
    let bottom = Hsla { l: (base.l - 0.06).max(0.), ..base };
    let sheen = div().absolute().top_0().left_0().right_0().h(relative(0.5)).rounded_t(radius).bg(linear_gradient(
        180.,
        linear_color_stop(white.opacity(0.16), 0.),
        linear_color_stop(white.opacity(0.0), 1.),
    ));
    tile.relative()
        .rounded(radius)
        .bg(linear_gradient(180., linear_color_stop(top, 0.), linear_color_stop(bottom, 1.)))
        .border_1()
        .border_color(white.opacity(0.14))
        .shadow(vec![gpui::BoxShadow { color: gpui::black().opacity(0.25), offset: gpui::point(px(0.), px(0.5)), blur_radius: px(1.5), spread_radius: px(0.), inset: false }])
        .child(sheen)
        .child(content)
        .into_any_element()
}

fn local_or_cached(source: &ImageSource, cx: &mut gpui::App) -> Option<PathBuf> {
    match source {
        ImageSource::Path(p) => Some(PathBuf::from(p)),
        ImageSource::Url(u) => Images::request(u, cx),
    }
}

/// An image box. While a remote image downloads, or when it cannot be loaded, the fallback
/// (icon name or text) is shown instead.
pub fn render_image(image: &Image, w: f32, h: f32, fit: ObjectFit, color: Hsla, cx: &mut gpui::App) -> AnyElement {
    let radius = match image.mask {
        ImageMask::None => px(0.),
        ImageMask::Circle => px(w.max(h)),
        ImageMask::RoundedRectangle => px(w.min(h) * 0.18),
    };
    let frame = div().w(px(w)).h(px(h)).flex_none().overflow_hidden().rounded(radius).flex().items_center().justify_center();
    match local_or_cached(&image.source, cx) {
        Some(path) if !Images::failed(&image.source, cx) => frame.child(img(path).w(px(w)).h(px(h)).object_fit(fit)).into_any_element(),
        _ => {
            let fb = image.fallback.as_deref().map(Icon::from_str).unwrap_or_else(|| Icon { kind: IconKind::Named("image".into()), tint: None });
            let size = (w.min(h) * 0.5).clamp(12., 40.);
            let failed = Images::failed(&image.source, cx);
            // A fallback for an image that could not be loaded carries a small warning dot, so it is not mistaken for the real thing.
            frame
                .relative()
                .bg(theme::chip())
                .child(render_icon(&fb, size, color, cx))
                .when(failed && w.min(h) >= 24., |f| f.child(div().absolute().right(px(2.)).bottom(px(2.)).size(px(6.)).rounded_full().bg(theme::destructive())))
                .into_any_element()
        }
    }
}

#[allow(dead_code)]
pub fn colors() -> HashMap<&'static str, Hsla> {
    COLOR_NAMES.iter().map(|n| (*n, named_color(n))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use flux_api::{ICON_ALIASES, LUCIDE_NAMES};

    #[test]
    fn every_lucide_name_has_a_drawing_and_every_alias_points_to_one() {
        let have: Vec<&str> = LUCIDE_ICONS.iter().map(|(n, _)| *n).collect();
        assert_eq!(have, LUCIDE_NAMES);
        for (old, new) in ICON_ALIASES {
            assert!(LUCIDE_NAMES.binary_search(new).is_ok(), "{old} -> {new} is not a Lucide icon");
        }
    }

    #[test]
    fn icons_are_served_as_svg_and_unknown_ones_are_not() {
        for name in ["folder", "gear", "power"] {
            let text = String::from_utf8(Assets.load(&format!("icons/{name}.svg")).unwrap().unwrap().to_vec()).unwrap();
            assert!(text.contains("<svg") && text.trim_end().ends_with("</svg>") && text.contains("<path"), "{name}");
        }
        assert_eq!(Assets.load("icons/gear.svg").unwrap(), Assets.load("icons/settings.svg").unwrap(), "an old name draws its Lucide icon");
        assert!(Assets.load("icons/nope.svg").unwrap().is_none());
        assert!(Assets.load("../etc/passwd").unwrap().is_none());
        assert_eq!(Assets.list("icons").unwrap().len(), LUCIDE_NAMES.len());
    }

    #[test]
    fn colors_parse() {
        assert_ne!(named_color("red"), named_color("green"));
        assert_eq!(named_color("#fff"), named_color("#ffffff"));
    }
}
