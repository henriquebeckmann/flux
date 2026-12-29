//! Small pieces of the launcher: footer hints, accessories, headers, the calculator card, empty and loading states.

use super::*;

pub(super) fn emoji_font(base: &'static str) -> gpui::Font {
    gpui::Font {
        family: base.into(),
        features: gpui::FontFeatures::default(),
        fallbacks: Some(gpui::FontFallbacks::from_fonts(vec![EMOJI_FONT.to_string()])),
        weight: FontWeight::NORMAL,
        style: gpui::FontStyle::Normal,
    }
}

/// Text cells are emojis. The UI font has monochrome glyphs for some of them (❤ turns white), so the cell
/// uses a base font without those and the color emoji font as its fallback.
#[cfg(target_os = "macos")]
const EMOJI_FONT: &str = "Apple Color Emoji";
#[cfg(target_os = "windows")]
const EMOJI_FONT: &str = "Segoe UI Emoji";
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
const EMOJI_FONT: &str = "Noto Color Emoji";

/// How a keycap is drawn: outlined for hints on rows and in menus, filled in the footer.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum KeyCapStyle {
    Outline,
    Filled,
}

/// One key.
pub(super) fn keycap(key: &str, style: KeyCapStyle) -> Div {
    let cap = div()
        .h(px(theme::size::KEY_CAP))
        .min_w(px(theme::size::KEY_CAP))
        .px(px(theme::spacing::XS))
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .rounded(px(theme::radius::KEY_CAP))
        .text_size(px(11.))
        .text_color(theme::text_secondary())
        .child(key.to_string());
    match style {
        KeyCapStyle::Filled => cap.bg(theme::control_surface()),
        KeyCapStyle::Outline => cap.border_1().border_color(theme::border()),
    }
}

/// A shortcut as one keycap per key (`"Ctrl+K"` → `Ctrl` `K`). A lone `+` is a key, not a separator.
pub(super) fn split_keys(shortcut: &str) -> Vec<&str> {
    if shortcut == "+" {
        return vec!["+"];
    }
    let mut keys: Vec<&str> = shortcut.split('+').filter(|k| !k.is_empty()).collect();
    if shortcut.ends_with("++") {
        keys.push("+");
    }
    keys
}

/// The keycaps of a shortcut, side by side.
pub(super) fn keycaps(keys: &[&str], style: KeyCapStyle) -> Div {
    div().flex().flex_none().items_center().gap(px(theme::spacing::XXS)).children(keys.iter().map(|k| keycap(k, style)))
}

/// A footer hint: what it does followed by its keycaps (just the text when there is no key).
pub(super) fn hint_item(key: &str, label: String) -> Div {
    let item = div().flex().flex_none().items_center().gap(px(theme::spacing::SM)).child(label);
    if key.is_empty() { item } else { item.child(keycaps(&split_keys(key), KeyCapStyle::Filled)) }
}

pub(super) fn accessory(a: &Accessory, selected: bool, cx: &mut App) -> AnyElement {
    // On the blue selection bar the dim greys are unreadable, so the plain bits turn translucent white.
    let dim: gpui::Hsla = if selected { gpui::white().opacity(0.85) } else { theme::text_tertiary().into() };
    let mut row = div().flex().items_center().gap_1p5().flex_none();
    if let Some(i) = &a.icon {
        row = row.child(render_icon(i, 14., if selected { dim } else { theme::text_dim().into() }, cx));
    }
    if let Some(p) = a.progress {
        row = row.child(div().w(px(56.)).h(px(5.)).rounded_full().bg(theme::chip()).child(div().h_full().w(relative(p.clamp(0., 1.))).rounded_full().bg(theme::accent())));
    }
    if let Some(t) = &a.text {
        row = row.child(div().text_size(px(13.)).text_color(dim).child(t.clone()));
    }
    if let Some(tag) = &a.tag {
        let color = tag.color.as_deref().map(named_color).unwrap_or_else(|| dim);
        row = row.child(
            div().px_1p5().py_0p5().rounded_full().border_1().border_color(color.opacity(0.5)).bg(color.opacity(0.14)).text_size(px(11.)).text_color(color).child(tag.text.clone()),
        );
    }
    row.into_any_element()
}

/// A section title, on the rows' text column. Every title but the list's first has `spacing::SECTION` above it, which
/// separates the groups; the first sits on the list's own inset.
pub(super) fn header_row(title: &Option<String>, subtitle: &Option<String>, first: bool) -> AnyElement {
    div()
        .pl(px(ROW_INSET))
        .pr(px(ROW_INSET))
        .pt(px(if first { theme::spacing::XS } else { theme::spacing::SECTION }))
        .pb(px(theme::spacing::SECTION_HEADER_BOTTOM))
        .flex()
        .gap_2()
        .items_end()
        .text_size(px(12.5))
        .text_color(theme::text_secondary())
        .child(div().font_weight(FontWeight::MEDIUM).child(title.clone().unwrap_or_default()))
        .when_some(subtitle.clone(), |d, s| d.child(div().child(s)))
        .into_any_element()
}

/// The calculator's answer: the expression and its result side by side, like a card.
pub(super) fn calc_card(expression: &str, result: &str, caption: &str, selected: bool) -> Div {
    let half = |text: String, label: String| {
        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .px_4()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_3()
            .child(div().max_w_full().truncate().text_size(px(26.)).font_weight(FontWeight::BOLD).text_color(theme::text()).child(text))
            .child(div().px_2().py_0p5().rounded(px(6.)).bg(theme::chip()).text_size(px(12.)).text_color(theme::text_dim()).child(label))
    };
    div().h(px(CALC_CARD_H)).px_2().py_1().child(
        div()
            .size_full()
            .rounded(px(theme::radius::MENU_PANEL))
            .bg(if selected { theme::selection() } else { theme::card_fill() })
            .border_1()
            .border_color(if selected { theme::border() } else { theme::card_stroke() })
            .flex()
            .items_center()
            .child(half(expression.to_string(), caption.to_string()))
            .child(div().w(px(40.)).flex_none().flex().justify_center().text_size(px(22.)).text_color(theme::text_dim()).child("→"))
            .child(half(result.to_string(), "Result".to_string())),
    )
}

pub(super) fn screen_title(screen: &Screen) -> String {
    match screen {
        Screen::View { title, .. } => title.clone(),
        _ => String::new(),
    }
}

pub(super) fn centered(title: &str, desc: Option<&str>, icon: Option<&flux_api::Icon>, cx: &mut App) -> AnyElement {
    div()
        .size_full()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap_1p5()
        .when_some(icon.cloned(), |d, i| d.child(render_icon(&i, 28., theme::text_faint().into(), cx)))
        .child(div().text_color(theme::text_dim()).child(title.to_string()))
        .when_some(desc.map(String::from), |d, s| d.child(div().text_size(px(12.)).text_color(theme::text_faint()).child(s)))
        .into_any_element()
}

/// A 2 px indeterminate bar under the search field while the screen is loading.
/// Drawn only while loading, over the header's lower edge: at rest there is no line between the header and the list.
pub(super) fn loading_bar(loading: bool) -> Option<AnyElement> {
    if !loading {
        return None;
    }
    let track = div().absolute().left_0().right_0().top(px(theme::size::HEADER + theme::size::HEADER_PADDING * 2. - 2.)).h(px(2.)).overflow_hidden();
    let segment = div().absolute().top_0().h_full().w(relative(0.3)).bg(theme::accent());
    if super::reduce_motion() {
        return Some(track.child(segment.left(relative(0.35))).into_any_element());
    }
    Some(track.child(segment.with_animation("loading-bar", Animation::new(Duration::from_millis(1100)).repeat(), |el, t| el.left(relative(-0.3 + 1.3 * t)))).into_any_element())
}

pub(super) fn progress_block(value: Option<f32>, label: Option<&str>) -> AnyElement {
    let bar = div().h(px(6.)).w_full().rounded_full().bg(theme::chip()).overflow_hidden().relative();
    let bar = match value {
        Some(v) => bar.child(div().h_full().w(relative(v.clamp(0., 1.))).bg(theme::accent())),
        None => {
            let segment = div().absolute().top_0().h_full().w(relative(0.3)).bg(theme::accent());
            if super::reduce_motion() {
                bar.child(segment.left(relative(0.35)))
            } else {
                bar.child(segment.with_animation("progress-indeterminate", Animation::new(Duration::from_millis(1100)).repeat(), |el, t| el.left(relative(-0.3 + 1.3 * t))))
            }
        }
    };
    div()
        .flex()
        .flex_col()
        .gap_1()
        .when_some(label.map(String::from), |d, l| {
            d.child(div().flex().justify_between().text_size(px(12.)).text_color(theme::text_dim()).child(l).when_some(value, |d, v| d.child(format!("{:.0}%", v * 100.))))
        })
        .child(bar)
        .into_any_element()
}

/// Width of the band at the list's top edge where rows dissolve, and the lowest opacity they reach there.
const DISSOLVE_TOP_BAND: f32 = 32.;
const DISSOLVE_TOP_FLOOR: f32 = 0.15;
/// The bottom band covers the floating footer and reaches 28 px past it into the list.
const DISSOLVE_BOTTOM_BAND: f32 = theme::size::BOTTOM_BAR + 28.;
const DISSOLVE_BOTTOM_FLOOR: f32 = 0.25;

/// The opacity of a row that spans `row` (top, bottom) in a viewport spanning `view`, with `hidden` (above, below)
/// pixels of content scrolled out of sight. Rows ghost as they near an edge with more content past it; with nothing
/// past an edge, that edge does not fade, so a list that fits is never dimmed.
pub(super) fn dissolve_alpha(row: (f32, f32), view: (f32, f32), hidden: (f32, f32)) -> f32 {
    let center = (row.0 + row.1) / 2.;
    let depth = |into: f32, band: f32| (into / band).clamp(0., 1.);
    let top = depth(view.0 + DISSOLVE_TOP_BAND - center, DISSOLVE_TOP_BAND) * depth(hidden.0, DISSOLVE_TOP_BAND);
    let bottom = depth(center - (view.1 - DISSOLVE_BOTTOM_BAND), DISSOLVE_BOTTOM_BAND) * depth(hidden.1, DISSOLVE_BOTTOM_BAND);
    (1. - (1. - DISSOLVE_TOP_FLOOR) * top).min(1. - (1. - DISSOLVE_BOTTOM_FLOOR) * bottom)
}

/// The opacity of each laid-out row that is not fully opaque, read from the list's last layout (the list's state
/// cannot be read while it lays itself out).
pub(super) fn row_opacities(state: &ListState) -> HashMap<usize, f32> {
    let mut out = HashMap::new();
    let view = state.viewport_bounds();
    if view.size.height <= px(0.) {
        return out;
    }
    let above = f32::from(-state.scroll_px_offset_for_scrollbar().y).max(0.);
    let below = (f32::from(state.max_offset_for_scrollbar().y) - above).max(0.);
    if above <= 0. && below <= 0. {
        return out;
    }
    let (top, bottom) = (f32::from(view.top()), f32::from(view.bottom()));
    for ix in state.logical_scroll_top().item_ix..state.item_count() {
        let Some(b) = state.bounds_for_item(ix) else { break };
        if f32::from(b.top()) > bottom {
            break;
        }
        let alpha = dissolve_alpha((f32::from(b.top()), f32::from(b.bottom())), (top, bottom), (above, below));
        if alpha < 1. {
            out.insert(ix, alpha);
        }
    }
    out
}

/// A floating menu: fixed width so it never jitters as its rows change, `MENU_PANEL` corners, a hairline edge.
pub(super) fn menu_panel(width: f32) -> Div {
    div()
        .absolute()
        .w(px(width))
        .flex()
        .flex_col()
        .rounded(px(theme::radius::MENU_PANEL))
        .border_1()
        .border_color(theme::hairline())
        .bg(theme::floating_surface())
        .overflow_hidden()
}

/// A menu row: inset `spacing::SM` from the panel, so its `MENU_ROW` corners are concentric with the panel's.
pub(super) fn menu_row(selected: bool) -> Div {
    div().px(px(theme::spacing::SM)).rounded(px(theme::radius::MENU_ROW)).flex().items_center().gap(px(theme::spacing::MD)).when(selected, |d| d.bg(theme::menu_hover()))
}

/// The square glyph slot every menu row shares, so rows keep one height and labels one column.
pub(super) fn menu_icon_slot(glyph: Option<AnyElement>) -> Div {
    div().size(px(theme::size::MENU_ICON)).flex_none().flex().items_center().justify_center().children(glyph)
}

pub(super) fn menu_section_title(title: &str) -> AnyElement {
    div()
        .px(px(theme::spacing::SM))
        .pt(px(theme::spacing::MD))
        .pb(px(theme::spacing::XS))
        .text_size(px(11.5))
        .font_weight(FontWeight::MEDIUM)
        .text_color(theme::text_tertiary())
        .child(title.to_string())
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shortcut_splits_into_one_keycap_per_key() {
        assert_eq!(split_keys("Ctrl+K"), ["Ctrl", "K"]);
        assert_eq!(split_keys("↵"), ["↵"]);
        assert_eq!(split_keys("Ctrl+Shift+P"), ["Ctrl", "Shift", "P"]);
        assert_eq!(split_keys("+"), ["+"]);
        assert_eq!(split_keys("Ctrl++"), ["Ctrl", "+"]);
    }

    #[test]
    fn rows_dissolve_only_towards_an_edge_with_more_content_past_it() {
        let view = (0., 400.);
        let middle = (180., 220.);
        let under_footer = (370., 400.);
        let at_top = (0., 20.);
        // a list that fits never fades
        assert_eq!(dissolve_alpha(under_footer, view, (0., 0.)), 1.);
        assert_eq!(dissolve_alpha(at_top, view, (0., 0.)), 1.);
        // mid-list rows stay opaque
        assert_eq!(dissolve_alpha(middle, view, (500., 500.)), 1.);
        // rows near an edge ghost, but never below the floor
        let bottom = dissolve_alpha(under_footer, view, (0., 500.));
        assert!((DISSOLVE_BOTTOM_FLOOR..0.6).contains(&bottom), "{bottom}");
        let top = dissolve_alpha(at_top, view, (500., 0.));
        assert!((DISSOLVE_TOP_FLOOR..0.8).contains(&top), "{top}");
        // a little content past the edge fades a little
        assert!(dissolve_alpha(under_footer, view, (0., 10.)) > bottom);
    }
}
