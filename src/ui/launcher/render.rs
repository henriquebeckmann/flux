//! Drawing the launcher: the search header, the body (list, grid, detail, form), the footer and the overlays.

use super::rows::{grid_row, item_row};
use super::*;

impl Render for Launcher {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        text_input::set_error_sound(self.core.read(cx).error_sound());
        let screen = self.core.read(cx).screen().clone();
        let loading = self.core.read(cx).is_loading();
        let header = self.render_header(&screen, cx);
        let body = self.render_body(&screen, cx);
        let footer = self.render_footer(&screen, cx);
        let panel = self.render_action_panel(cx);
        let filter_menu = self.render_filter_menu(cx);
        let confirm_overlay = self.render_confirm(cx);

        div()
            .key_context(KEY_CONTEXT)
            .track_focus(&self.root_focus)
            .on_action(cx.listener(Self::confirm))
            .on_action(cx.listener(Self::back))
            .on_action(cx.listener(Self::select_next))
            .on_action(cx.listener(Self::select_prev))
            .on_action(cx.listener(Self::select_left))
            .on_action(cx.listener(Self::select_right))
            .on_action(cx.listener(Self::toggle_actions))
            .on_action(cx.listener(Self::toggle_filter))
            .on_action(cx.listener(Self::toggle_pin))
            .on_action(cx.listener(Self::history_prev))
            .on_action(cx.listener(Self::history_next))
            .on_action(cx.listener(Self::focus_next))
            .on_action(cx.listener(Self::focus_prev))
            .on_action(cx.listener(Self::page_up))
            .on_action(cx.listener(Self::page_down))
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, window, cx| this.on_key_down(ev, window, cx)))
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded(px(theme::RADIUS_WINDOW))
            .border_1()
            .border_color(theme::border())
            .bg(theme::background())
            .when_some(theme::font(), |d, f| d.font_family(f))
            .text_size(px(15.))
            .text_color(theme::text())
            .child(header)
            .child(loading_bar(loading))
            .child(div().flex_1().min_h_0().py_2().child(body))
            .child(div().h(px(1.)).bg(theme::divider()))
            .child(footer)
            .children(panel)
            .children(filter_menu)
            .children(confirm_overlay)
    }
}

impl Launcher {
    /// The top bar: back button, search field (or the screen title) and the header filter button.
    fn render_header(&self, screen: &Screen, cx: &mut Context<Self>) -> Div {
        let core = self.core.read(cx);
        let depth = core.navigator().depth();
        let shows_search = core.shows_search_field();
        let filter_label = core.filter_label();
        let filter_open = core.filter_menu().is_some();
        div()
            .h(px(64.))
            .px_5()
            .flex()
            .items_center()
            .gap_3()
            .text_size(px(22.))
            .when(depth > 1, |d| {
                d.child(
                    div()
                        .id("back-button")
                        .px_1p5()
                        .rounded_md()
                        .cursor_pointer()
                        .text_color(theme::text_dim())
                        .hover(|h| h.bg(theme::hover()).text_color(theme::text()))
                        .child("‹")
                        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.run(window, cx, |c| c.back()))),
                )
            })
            .when(shows_search && depth <= 1, |d| d.child(svg().path("icons/search.svg").size(px(22.)).flex_none().text_color(theme::text_faint())))
            .when(shows_search, |d| d.child(self.input.clone()))
            .when(!shows_search, |d| d.child(div().text_color(theme::text()).child(screen_title(screen))))
            .when_some(filter_label, |d, label| {
                d.child(
                    div()
                        .id("filter-button")
                        .flex_none()
                        .h(px(28.))
                        .px_2()
                        .rounded_md()
                        .cursor_pointer()
                        .flex()
                        .items_center()
                        .gap_1p5()
                        .text_size(px(13.))
                        .text_color(theme::text_dim())
                        .bg(theme::chip())
                        .when(filter_open, |d| d.bg(theme::hover()).text_color(theme::text()))
                        .hover(|h| h.bg(theme::hover()).text_color(theme::text()))
                        .child(svg().path("icons/layout-grid.svg").size(px(14.)).flex_none().text_color(theme::text_dim()))
                        .child(label)
                        .child(svg().path(if filter_open { "icons/chevron-up.svg" } else { "icons/chevron-down.svg" }).size(px(14.)).flex_none().text_color(if filter_open { theme::text() } else { theme::text_dim() }))
                        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.toggle_filter(&ToggleFilter, window, cx))),
                )
            })
    }

    /// What fills the space between the header and the footer for the current screen.
    fn render_body(&self, screen: &Screen, cx: &mut Context<Self>) -> AnyElement {
        let core_entity = self.core.clone();
        let core = self.core.read(cx);
        let model = core.model();
        let (empty_title, empty_desc, empty_icon) = core.empty_view();
        let item_count = model.vis.len();
        let detail = core.detail();
        let calc_preview = core.calc_preview();
        let body: AnyElement = match screen {
            Screen::View { node: flux_api::ViewNode::Input(view), title, .. } => div()
                .flex_1()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap_1()
                .child(div().text_color(theme::text()).child(title.clone()))
                .child(div().text_size(px(12.)).text_color(theme::text_faint()).child(if view.secure {
                    "The text is hidden. Press Enter to save, Esc to cancel."
                } else {
                    "Press Enter to save, Esc to cancel."
                }))
                .into_any_element(),
            Screen::View { node: flux_api::ViewNode::Form(f), .. } if f.fields.is_empty() => centered("This form has no fields", Some("Press Esc to go back."), None, cx),
            Screen::View { node: flux_api::ViewNode::Form(_), view_id, .. } => match self.forms.get(view_id) {
                Some(f) => f.clone().into_any_element(),
                None => div().into_any_element(),
            },
            Screen::View { node: flux_api::ViewNode::Detail(d), .. } if d.blocks.is_empty() && d.metadata.is_empty() && !d.is_loading => {
                centered("Nothing to show", Some("This screen has no content."), None, cx)
            }
            Screen::View { node: flux_api::ViewNode::Detail(_), .. } => {
                let model = detail.clone().unwrap_or_default();
                let on_link = link_handler(core_entity.clone());
                let content = detail_content(&model, &on_link, cx);
                let meta = (!model.metadata.is_empty()).then(|| metadata_panel(&model.metadata, &on_link, cx));
                div()
                    .size_full()
                    .flex()
                    .child(div().id("detail-scroll").flex_1().min_w_0().h_full().overflow_y_scroll().track_scroll(&self.detail_scroll).px_5().py_2().child(content))
                    .children(meta)
                    .into_any_element()
            }
            Screen::Loading { .. } => centered(&empty_title, None, None, cx),
            _ if item_count == 0 => centered(&empty_title, empty_desc.as_deref(), empty_icon.as_ref(), cx),
            _ => self.render_list(model, cx),
        };

        // Calculator History: the entry under the cursor is shown as a card above the compact list.
        let body: AnyElement = match &calc_preview {
            Some((expr, result)) => div()
                .size_full()
                .flex()
                .flex_col()
                .child(calc_card(expr, result, "Expression", false))
                .child(div().flex_1().min_h_0().pt_2().child(body)) // same gap below the card as above it
                .into_any_element(),
            None => body,
        };
        body
    }

    /// The virtual list of the current screen (rows, headers and grid rows), with the item detail beside it when split.
    fn render_list(&self, model: Rc<flux_core::Model>, cx: &mut Context<Self>) -> AnyElement {
        let core_entity = self.core.clone();
        let core = self.core.read(cx);
        let selected = core.selected();
        let grid = core.grid_geometry();
        let titles_in_footer = core.grid_titles_in_footer();
        let split = core.shows_item_detail();
        let item_detail = core.item_detail();
        let this = cx.entity();
        let core_e = core_entity.clone();
        let grid_fill = self.grid_fill;
        let grid_cell = grid.map(|(w, h, _, fit)| (w, h, fit));
        let rows: AnyElement = list(self.list_state.clone(), move |ix, _window, cx| match &model.rows[ix] {
            DisplayRow::Header { title, subtitle } => header_row(title, subtitle, ix == 0),
            DisplayRow::Item(i) => {
                let Some(item) = core_e.read(cx).item(*i) else { return div().into_any_element() };
                item_row(ix, *i, item, *i == selected, split, this.clone(), cx)
            }
            DisplayRow::GridRow { start, len } => {
                let (cw, ch, fit) = grid_cell.unwrap_or((112., 112., GridFit::Contain));
                let (cw, ch) = match grid_fill {
                    Some(w) if titles_in_footer => (w, w),
                    _ => (cw, ch),
                };
                grid_row(&core_e, *start..start + len, selected, (cw, ch, fit), titles_in_footer, &this, cx)
            }
        })
        .size_full()
        .into_any_element();
        if split {
            // the list on the left, the selected item's detail on the right
            let panel = item_detail_panel(item_detail.as_ref(), &link_handler(core_entity.clone()), cx);
            div()
                .size_full()
                .flex()
                .child(div().w(px(SPLIT_LIST_W)).flex_none().h_full().border_r_1().border_color(theme::divider()).child(rows))
                .child(panel)
                .into_any_element()
        } else {
            rows
        }
    }

    /// The bottom bar: where we are (or the error) on the left, what Enter does and the actions shortcut on the right.
    fn render_footer(&self, screen: &Screen, cx: &mut Context<Self>) -> Div {
        let core = self.core.read(cx);
        let error = core.error().map(str::to_string);
        let primary = core.primary_action_title();
        let is_form = core.form().is_some();
        let footer_title = core.footer_title();
        // left: the name of the menu we are in; right: what Enter does, then the actions shortcut
        let menu_name = match screen {
            Screen::Root => "Flux".to_string(),
            Screen::Loading { title, .. } | Screen::View { title, .. } => title.clone(),
        };
        let menu_icon = core.navigator().top().icon.clone();
        let enter_hint = match (screen, &primary) {
            (Screen::Loading { .. }, _) => None,
            (_, _) if is_form => Some(("ctrl+↵", "Submit".to_string())),
            (Screen::Root, p) => Some(("↵", p.clone().unwrap_or_else(|| "Run".into()))),
            (_, Some(p)) => Some(("↵", p.to_string())),
            _ => None,
        };
        let footer_content = match &error {
            Some(e) => div().flex_1().truncate().text_color(theme::error()).child(e.clone()).into_any_element(),
            None => div()
                .flex_1()
                .flex()
                .items_center()
                .gap_2()
                .overflow_hidden()
                .when_some(menu_icon, |d, ic| d.child(div().flex_none().h(px(16.)).flex().items_center().child(render_icon(&ic, 14., theme::text_dim().into(), cx))))
                .child(div().flex_none().h(px(16.)).flex().items_center().line_height(px(16.)).child(menu_name))
                .when_some(footer_title, |d, t| d.child(div().text_color(theme::text_dim()).truncate().child(t)))
                .into_any_element(),
        };
        let has_actions = !matches!(screen, Screen::Loading { .. } | Screen::View { node: flux_api::ViewNode::Input(_), .. }) && (primary.is_some() || is_form);
        div()
            .h(px(38.))
            .px_4()
            .flex()
            .items_center()
            .justify_between()
            .gap_4()
            .text_size(px(12.))
            .text_color(theme::text_faint())
            .bg(theme::footer_background())
            .child(footer_content)
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap_4()
                    .when_some(enter_hint, |d, (key, label)| d.child(hint_item(key, label)))
                    .when(has_actions, |d| d.child(hint_item("Ctrl+K", "Actions".into()))),
            )
    }

    /// The action panel (Ctrl+K), floating above the footer.
    fn render_action_panel(&self, cx: &App) -> Option<Div> {
        self.core.read(cx).panel().map(|p| {
            let rows = p.rows();
            let selected = p.selected_index();
            div()
                .absolute()
                .bottom(px(40.))
                .right(px(12.))
                .w(px(340.))
                .max_h(px(300.))
                .flex()
                .flex_col()
                .rounded_lg()
                .border_1()
                .border_color(theme::border())
                .bg(theme::panel_background())
                .shadow_lg()
                .overflow_hidden()
                .child(div().h(px(40.)).px_3().flex().items_center().text_size(px(14.)).child(self.panel_input.clone()))
                .child(div().h(px(1.)).bg(theme::divider()))
                .child(
                    div()
                        .id("panel-rows")
                        .flex_1()
                        .overflow_y_scroll()
                        .py_1()
                        .children(rows.into_iter().map(|row| match row {
                            PanelRow::Header(title) => div().px_3().pt_2().pb_1().text_size(px(11.)).text_color(theme::text_faint()).child(title.to_string()).into_any_element(),
                            PanelRow::Action { index, entry } => {
                                let color = if entry.style == ActionStyle::Destructive { theme::destructive() } else { theme::text() };
                                div()
                                    .id(("panel-action", index))
                                    .mx_1()
                                    .px_2()
                                    .min_h(px(34.))
                                    .py_1p5() // rows with a description grow instead of squeezing the two lines
                                    .rounded_md()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .when(index == selected, |d| d.bg(theme::selected()))
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .flex()
                                            .flex_col()
                                            .gap_0p5()
                                            .child(div().text_size(px(13.)).text_color(color).truncate().child(entry.title.clone()))
                                            .when_some(entry.description.clone(), |d, s| d.child(div().text_size(px(11.)).text_color(theme::text_faint()).truncate().child(s))),
                                    )
                                    .when_some(entry.shortcut.as_ref().map(|s| s.pretty()), |d, s| {
                                        d.child(div().px_1p5().py_0p5().rounded_sm().bg(theme::chip()).text_size(px(11.)).text_color(theme::text_dim()).child(s))
                                    })
                                    .into_any_element()
                            }
                        })),
                )
        })
    }

    /// The header filter menu (Ctrl+F), under the filter button.
    fn render_filter_menu(&self, cx: &mut Context<Self>) -> Option<Div> {
        self.core.read(cx).filter_menu().map(|selected| {
            let rows = self.core.read(cx).filter_rows();
            div()
                .absolute()
                .top(px(56.))
                .right(px(16.))
                .occlude()
                .w(px(240.))
                .max_h(px(320.))
                .flex()
                .flex_col()
                .rounded_lg()
                .border_1()
                .border_color(theme::border())
                .bg(theme::panel_background())
                .shadow_lg()
                .overflow_hidden()
                .child(
                    div().id("filter-rows").flex_1().overflow_y_scroll().py_1().children(rows.into_iter().enumerate().map(|(i, (label, on))| {
                        div()
                            .id(("filter-row", i))
                            .mx_1()
                            .px_2()
                            .h(px(32.))
                            .rounded_md()
                            .flex()
                            .items_center()
                            .gap_2()
                            .cursor_pointer()
                            .text_size(px(13.))
                            .when(i == selected, |d| d.bg(theme::selected()))
                            .hover(|h| h.bg(theme::hover()))
                            .child(div().flex_1().truncate().child(label))
                            .when(on, |d| d.child(svg().path("icons/check.svg").size(px(14.)).flex_none().text_color(theme::text_dim())))
                            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                                this.run(window, cx, |c| {
                                    c.filter_menu_set(i);
                                    c.filter_menu_select();
                                    vec![]
                                })
                            }))
                    })),
                )
        })
    }

    /// The confirmation popup over a dimmed launcher.
    fn render_confirm(&self, cx: &App) -> Option<Div> {
        self.core.read(cx).confirmation().cloned().map(|c| {
            div()
                .absolute()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .bg(theme::scrim())
                .child(
                    div()
                        .w(px(380.))
                        .p_4()
                        .rounded_lg()
                        .border_1()
                        .border_color(theme::border())
                        .bg(theme::panel_background())
                        .shadow_lg()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .child(div().text_size(px(15.)).font_weight(FontWeight::BOLD).text_color(if c.destructive { theme::destructive() } else { theme::text() }).child(c.title.clone()))
                        .when_some(c.message.clone(), |d, m| d.child(div().text_size(px(13.)).text_color(theme::text_dim()).child(m)))
                        .child(div().mt_2().flex().justify_end().gap_3().text_size(px(12.)).text_color(theme::text_dim()).child("esc Cancel").child(
                            div().text_color(if c.destructive { theme::destructive() } else { theme::accent() }).child("↵ Confirm"),
                        )),
                )
        })
    }
}
