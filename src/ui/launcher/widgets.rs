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

fn key_badge(key: &str) -> Div {
    div()
        .h(px(18.))
        .min_w(px(18.))
        .px_1p5()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(5.))
        .bg(theme::chip())
        .text_size(px(11.))
        .text_color(theme::text_dim())
        .child(key.to_string())
}

/// A footer hint: what it does followed by its key badge (just the text when there is no key).
pub(super) fn hint_item(key: &str, label: String) -> Div {
    let item = div().flex().flex_none().items_center().gap_1p5().child(label);
    if key.is_empty() { item } else { item.child(key_badge(key)) }
}

pub(super) fn accessory(a: &Accessory, selected: bool, cx: &mut App) -> AnyElement {
    // On the blue selection bar the dim greys are unreadable, so the plain bits turn translucent white.
    let dim: gpui::Hsla = if selected { gpui::white().opacity(0.85) } else { theme::text_faint().into() };
    let mut row = div().flex().items_center().gap_1p5().flex_none();
    if let Some(i) = &a.icon {
        row = row.child(render_icon(i, 14., if selected { dim } else { theme::text_dim().into() }, cx));
    }
    if let Some(p) = a.progress {
        row = row.child(div().w(px(56.)).h(px(5.)).rounded_full().bg(theme::chip()).child(div().h_full().w(relative(p.clamp(0., 1.))).rounded_full().bg(theme::accent())));
    }
    if let Some(t) = &a.text {
        row = row.child(div().text_size(px(11.5)).text_color(dim).child(t.clone()));
    }
    if let Some(tag) = &a.tag {
        let color = tag.color.as_deref().map(named_color).unwrap_or_else(|| dim);
        row = row.child(
            div().px_1p5().py_0p5().rounded_full().border_1().border_color(color.opacity(0.5)).bg(color.opacity(0.14)).text_size(px(11.)).text_color(color).child(tag.text.clone()),
        );
    }
    row.into_any_element()
}

/// A section title. Between sections the text sits low, so the space above separates the groups. The first one
/// has the list's own 8 px padding above it, so its text sits a little higher in the row: that padding plus the
/// gap above the text then equals the gap below it.
pub(super) fn header_row(title: &Option<String>, subtitle: &Option<String>, first: bool) -> AnyElement {
    div()
        .h(px(HEADER_H))
        .px_5()
        .flex()
        .gap_2()
        .items_end()
        .when(first, |d| d.pb_3())
        .when(!first, |d| d.pb_1())
        .text_size(px(11.))
        .text_color(theme::text_faint())
        .child(div().font_weight(FontWeight::BOLD).child(title.clone().unwrap_or_default().to_uppercase()))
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
            .rounded(px(theme::RADIUS_ROW + 4.))
            .bg(theme::selected())
            .border_2()
            .border_color(if selected { theme::accent() } else { gpui::transparent_black().into() })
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
pub(super) fn loading_bar(loading: bool) -> AnyElement {
    let track = div().h(px(2.)).w_full().relative().overflow_hidden();
    if !loading {
        return track.bg(theme::divider()).into_any_element();
    }
    let segment = div().absolute().top_0().h_full().w(relative(0.3)).bg(theme::accent());
    if super::reduce_motion() {
        return track.bg(theme::divider()).child(segment.left(relative(0.35))).into_any_element();
    }
    track
        .bg(theme::divider())
        .child(segment.with_animation("loading-bar", Animation::new(Duration::from_millis(1100)).repeat(), |el, t| el.left(relative(-0.3 + 1.3 * t))))
        .into_any_element()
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

/// The bottom of the body fading into the window background, under the floating footer.
pub(super) fn bottom_fade() -> Div {
    let bg: gpui::Hsla = theme::background().into();
    div().absolute().left_0().right_0().bottom_0().h(px(56.)).bg(linear_gradient(180., linear_color_stop(bg.opacity(0.), 0.), linear_color_stop(bg, 0.8)))
}
