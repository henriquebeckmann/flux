//! One list row and one grid row, drawn inside the virtual list.

use std::ops::Range;

use flux_core::ItemData;

use super::*;

/// How a row is lit: whether it is the selection, and whether the pointer may light it (see `HoverArming`).
#[derive(Clone, Copy)]
pub(super) struct RowLight {
    pub selected: bool,
    pub hover: bool,
}

/// A list item (or the calculator card). `ix` is the display row, `idx` the item index.
pub(super) fn item_row(
    ix: usize,
    idx: usize,
    item: ItemData,
    RowLight { selected: is_selected, hover }: RowLight,
    split: bool,
    this: Entity<Launcher>,
    cx: &mut App,
) -> AnyElement {
    if item.card {
        // in the history the caption says how long ago; in the root it names the left half
        let caption = item.accessories.first().and_then(|a| a.text.clone()).unwrap_or_else(|| "Expression".into());
        let card = calc_card(item.subtitle.as_deref().unwrap_or_default(), &item.title, &caption, is_selected);
        return card
            .id(("row", ix))
            .on_click(move |_: &ClickEvent, window, cx| {
                this.update(cx, |this, cx| {
                    this.run(window, cx, |c| {
                        c.set_selected(idx);
                        c.activate()
                    });
                })
            })
            .into_any_element();
    }
    let icon = item.icon.clone();
    let fallback_letter = item.title.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default();
    // a row with no second line is shorter and its title regular weight; the icon column is the same either way,
    // so titles start at one x on every screen
    let compact = item.subtitle.is_none();
    let slot = theme::size::RESULT_ROW_ICON;
    let icon_size = if compact { slot - 2. } else { slot };
    div()
        .id(("row", ix))
        .group("row")
        .h(px(if compact { ROW_H_COMPACT } else { ROW_H }))
        .px(px(theme::spacing::MD))
        .child(
            div()
                .size_full()
                .px(px(theme::spacing::MD))
                .rounded(px(theme::radius::ROW))
                .flex()
                .items_center()
                .gap(px(theme::spacing::LG))
                // selection beats hover
                .when(is_selected, |d| d.bg(theme::selection()))
                .when(!is_selected && hover, |d| d.group_hover("row", |h| h.bg(theme::row_hover())))
                .child(
                    div().w(px(slot)).flex_none().flex().items_center().justify_center().child(match &icon {
                        Some(ic) => render_tile(ic, icon_size, cx),
                        None => div()
                            .size(px(icon_size))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(theme::radius::ICON))
                            .bg(theme::control_surface())
                            .text_size(px(13.))
                            .text_color(theme::text_secondary())
                            .child(fallback_letter)
                            .into_any_element(),
                    }),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(div().when(!compact, |d| d.font_weight(FontWeight::MEDIUM)).text_color(theme::text_primary()).truncate().child(item.title.clone()))
                        .when_some(item.subtitle.clone(), |d, s| d.child(div().text_size(px(12.)).text_color(theme::text_tertiary()).truncate().child(s))),
                )
                .children(item.accessories.iter().filter(|_| !split).map(|a| accessory(a, false, cx))),
        )
        .on_click(move |_: &ClickEvent, window, cx| {
            this.update(cx, |this, cx| {
                this.run(window, cx, |c| {
                    c.set_selected(idx);
                    c.activate()
                });
            })
        })
        .into_any_element()
}

/// A row of grid cells; `cell` is the cell size and fit, already adjusted to fill the row.
pub(super) fn grid_row(
    core: &Entity<Core>,
    cells: Range<usize>,
    (selected, hover): (usize, bool),
    (cw, ch, fit): (f32, f32, GridFit),
    titles_in_footer: bool,
    this: &Entity<Launcher>,
    cx: &mut App,
) -> AnyElement {
    let mut row = div().px_4().py(px(GRID_GAP / 2.)).flex().gap(px(GRID_GAP));
    for i in cells {
        let Some(cell) = core.read(cx).cell(i) else { continue };
        let is_selected = i == selected;
        let this = this.clone();
        let fit = if fit == GridFit::Fill { ObjectFit::Cover } else { ObjectFit::Contain };
        let content: AnyElement = match &cell.content {
            GridContent::Image(img) => render_image(img, cw, ch, fit, theme::text_dim().into(), cx),
            GridContent::Icon(ic) => div()
                .w(px(cw))
                .h(px(ch))
                .flex()
                .items_center()
                .justify_center()
                .child(render_icon(ic, (cw.min(ch) * 0.5).clamp(16., 64.), theme::text_dim().into(), cx))
                .into_any_element(),
            GridContent::Text(t) => div()
                .w(px(cw))
                .h(px(ch))
                .flex()
                .items_center()
                .justify_center()
                .when_some(theme::emoji_base_font(), |d, base| d.font(emoji_font(base)))
                .text_size(px((cw.min(ch) * if titles_in_footer { 0.5 } else { 0.4 }).clamp(14., 48.)))
                .text_color(theme::text())
                .child(t.clone())
                .into_any_element(),
        };
        row = row.child(
            div()
                .id(("cell", i))
                .w(px(cw))
                .flex_none()
                .flex()
                .flex_col()
                .when(!titles_in_footer, |d| d.gap_1().p_1())
                .rounded_lg()
                .border_1()
                .border_color(if is_selected { theme::accent() } else { gpui::Rgba { r: 0., g: 0., b: 0., a: 0. } })
                .when(is_selected, |d| d.bg(theme::selected()))
                .when(!is_selected && hover, |d| d.hover(|h| h.bg(theme::row_hover())))
                .child(div().rounded_md().overflow_hidden().bg(theme::chip()).child(content))
                .when_some(cell.title.clone().filter(|_| !titles_in_footer), |d, t| d.child(div().text_size(px(12.)).text_color(theme::text()).line_clamp(2).child(t)))
                .when_some(cell.subtitle.clone(), |d, t| d.child(div().text_size(px(11.)).text_color(theme::text_dim()).truncate().child(t)))
                .on_click(move |_: &ClickEvent, window, cx| {
                    this.update(cx, |this, cx| {
                        this.run(window, cx, |c| {
                            c.set_selected(i);
                            c.activate()
                        });
                    })
                }),
        );
    }
    row.into_any_element()
}
