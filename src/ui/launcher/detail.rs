//! Detail screens and the detail pane next to a list: markdown blocks, progress bars and metadata.

use super::*;

/// Opens the links of markdown and metadata through the core, which only lets `http(s)` and `mailto` through.
pub(super) fn link_handler(core: Entity<Core>) -> markdown_view::LinkHandler {
    Rc::new(move |url, _w, cx| {
        let effects = core.update(cx, |c, cx| {
            let e = c.open_url(url);
            cx.notify();
            e
        });
        shell::apply(effects, cx);
    })
}

/// The blocks of a detail (markdown, progress bars) one under the other.
pub(super) fn detail_content(model: &flux_core::DetailModel, on_link: &markdown_view::LinkHandler, cx: &mut App) -> gpui::Div {
    let mut content = div().flex().flex_col().gap_3();
    for item in &model.items {
        content = content.child(match item {
            DetailItem::Markdown(blocks) => markdown_view::render(blocks, on_link),
            DetailItem::ProgressBar { value, label } => progress_block(*value, label.as_deref()),
            DetailItem::Loading { label } => progress_block(None, label.as_deref().or(Some("Loading…"))),
            DetailItem::Image(image) => {
                div().w_full().flex().justify_center().child(render_image(image, 320., 220., ObjectFit::Contain, theme::text_dim().into(), cx)).into_any_element()
            }
            DetailItem::Swatch { color, label } => div()
                .w_full()
                .flex()
                .flex_col()
                .items_center()
                .gap_3()
                .py_4()
                .child(div().size(px(96.)).rounded_full().border_4().border_color(theme::divider()).bg(named_color(color)))
                .when_some(label.clone(), |d, l| d.child(div().text_size(px(14.)).text_color(theme::text()).child(l)))
                .into_any_element(),
        });
    }
    content
}

/// The right-hand side of a list that shows details: the content of the selected item and, under a rule, its metadata.
pub(super) fn item_detail_panel(model: Option<&flux_core::DetailModel>, on_link: &markdown_view::LinkHandler, cx: &mut App) -> AnyElement {
    let content = model.map(|m| detail_content(m, on_link, cx)).unwrap_or_else(|| div());
    let meta = model
        .filter(|m| !m.metadata.is_empty())
        .map(|m| div().flex_none().border_t_1().border_color(theme::divider()).px_4().py_3().child(metadata_column(&m.metadata, on_link, MetaLayout::Inline, cx)));
    div()
        .flex_1()
        .min_w_0()
        .h_full()
        .flex()
        .flex_col()
        .child(div().id("item-detail").flex_1().min_h_0().overflow_y_scroll().px_4().py_3().child(content))
        .children(meta)
        .into_any_element()
}

/// The metadata of a detail as a column on the right of the screen.
pub(super) fn metadata_panel(items: &[flux_api::MetaItem], on_link: &markdown_view::LinkHandler, cx: &mut App) -> AnyElement {
    div()
        .w(px(220.))
        .flex_none()
        .h_full()
        .border_l_1()
        .border_color(theme::divider())
        .px_4()
        .py_3()
        .overflow_hidden()
        .child(metadata_column(items, on_link, MetaLayout::Stacked, cx))
        .into_any_element()
}

/// How a metadata row is laid out: the title above its value (the narrow column of a detail screen) or the
/// title on the left and the value on the right (the wide panel next to a list).
#[derive(Clone, Copy, PartialEq)]
enum MetaLayout {
    Stacked,
    Inline,
}

fn metadata_column(items: &[flux_api::MetaItem], on_link: &markdown_view::LinkHandler, layout: MetaLayout, cx: &mut App) -> gpui::Div {
    use flux_api::MetaItem;
    let mut col = div().flex().flex_col().gap_3();
    for (i, item) in items.iter().enumerate() {
        let (title, value): (&String, AnyElement) = match item {
            MetaItem::Separator => {
                col = col.child(div().h(px(1.)).w_full().bg(theme::divider()));
                continue;
            }
            MetaItem::Label { title, text, icon } => (
                title,
                div()
                    .flex()
                    .items_center()
                    .gap_1p5()
                    .min_w_0()
                    .text_size(px(13.))
                    .text_color(theme::text())
                    .when_some(icon.clone(), |d, ic| d.child(render_icon(&ic, 14., theme::text_dim().into(), cx)))
                    // long values (folder paths) end in an ellipsis instead of running under the panel edge
                    .child(div().min_w_0().overflow_hidden().text_ellipsis().whitespace_nowrap().child(text.clone()))
                    .into_any_element(),
            ),
            MetaItem::TagList { title, tags } => (
                title,
                div()
                    .flex()
                    .flex_wrap()
                    .gap_1()
                    .when(layout == MetaLayout::Inline, |d| d.justify_end())
                    .children(tags.iter().map(|t| {
                        let color = t.color.as_deref().map(named_color).unwrap_or_else(|| theme::text_dim().into());
                        div()
                            .px_1p5()
                            .py_0p5()
                            .rounded_full()
                            .border_1()
                            .border_color(color.opacity(0.5))
                            .bg(color.opacity(0.14))
                            .text_size(px(11.))
                            .text_color(color)
                            .child(t.text.clone())
                    }))
                    .into_any_element(),
            ),
            MetaItem::Link { title, text, url } => {
                let (on_link, url) = (on_link.clone(), url.clone());
                (
                    title,
                    div()
                        .id(("meta-link", i))
                        .text_size(px(13.))
                        .text_color(theme::accent())
                        .cursor_pointer()
                        .truncate()
                        .child(text.clone())
                        .on_click(move |_, window, cx| on_link(&url, window, cx))
                        .into_any_element(),
                )
            }
        };
        let title = div().flex_none().text_size(px(if layout == MetaLayout::Inline { 12. } else { 11. })).text_color(theme::text_faint()).child(title.clone());
        col = col.child(match layout {
            MetaLayout::Stacked => div().flex().flex_col().gap_1().child(title).child(value),
            MetaLayout::Inline => div().flex().items_center().justify_between().gap_3().child(title).child(div().min_w_0().flex().justify_end().child(value)),
        });
    }
    col
}
