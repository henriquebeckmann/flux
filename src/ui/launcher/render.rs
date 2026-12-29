//! Drawing the launcher: the search header, the body (list, grid, detail, form), the footer and the overlays.

use super::rows::{RowLight, grid_row, item_row};
use super::*;

impl Render for Launcher {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        text_input::set_error_sound(self.core.read(cx).error_sound());
        let screen = self.core.read(cx).screen().clone();
        let loading = self.core.read(cx).is_loading();
        let header = self.render_header(&screen, cx);
        let (body, underlaps_footer) = self.render_body(&screen, cx);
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
            .on_mouse_move(cx.listener(|this, ev: &gpui::MouseMoveEvent, _, cx| {
                if this.hover.moved(ev.position) {
                    cx.notify();
                }
            }))
            .on_scroll(cx.listener(|this, _: &gpui::ScrollEvent, _, cx| {
                if this.hover.armed {
                    this.hover.disarm();
                    cx.notify();
                }
            }))
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded(px(theme::radius::PANEL))
            .border_1()
            .border_color(theme::hairline())
            .bg(theme::panel_scrim())
            .when_some(theme::font(), |d, f| d.font_family(f))
            .text_size(px(15.))
            .text_color(theme::text())
            .child(header)
            // a list runs under the floating footer and insets its own content; anything else stops above it
            .child(div().flex_1().min_h_0().when(!underlaps_footer, |d| d.pt(px(theme::spacing::SM)).pb(px(LIST_BOTTOM_INSET))).child(body))
            .children(loading_bar(loading))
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
            .h(px(theme::size::HEADER + theme::size::HEADER_PADDING * 2.))
            .pl(px(HEADER_GLYPH_LEFT))
            .pr(px(theme::spacing::MD * 2.))
            .flex()
            .flex_none()
            .items_center()
            .gap(px(HEADER_GAP))
            .text_size(px(theme::size::SEARCH_TEXT))
            .when(depth > 1, |d| {
                d.child(
                    div()
                        .id("back-button")
                        .size(px(HEADER_GLYPH))
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(theme::radius::BAR_CONTROL))
                        .cursor_pointer()
                        .text_color(theme::text_secondary())
                        .hover(|h| h.bg(theme::row_hover()).text_color(theme::text_primary()))
                        .child(svg().path("icons/chevron-left.svg").size(px(HEADER_GLYPH)).text_color(theme::text_secondary()))
                        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.run(window, cx, |c| c.back()))),
                )
            })
            .when(shows_search && depth <= 1, |d| d.child(svg().path("icons/search.svg").size(px(HEADER_GLYPH)).flex_none().text_color(theme::text_secondary())))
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
                        .child(svg().path(if filter_open { "icons/chevron-up.svg" } else { "icons/chevron-down.svg" }).size(px(14.)).flex_none().text_color(if filter_open {
                            theme::text()
                        } else {
                            theme::text_dim()
                        }))
                        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.toggle_filter(&ToggleFilter, window, cx))),
                )
            })
    }

    /// What fills the space between the header and the footer for the current screen, and whether it runs under the
    /// footer (a list does, with its own inset).
    fn render_body(&self, screen: &Screen, cx: &mut Context<Self>) -> (AnyElement, bool) {
        let core_entity = self.core.clone();
        let core = self.core.read(cx);
        let model = core.model();
        let (empty_title, empty_desc, empty_icon) = core.empty_view();
        let item_count = model.vis.len();
        let detail = core.detail();
        let calc_preview = core.calc_preview();
        let mut underlaps = false;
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
            _ => {
                underlaps = true;
                self.render_list(model, cx)
            }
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
        (body, underlaps)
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
        let opacities = row_opacities(&self.list_state);
        let hover = self.hover.armed;
        let rows: AnyElement = list(self.list_state.clone(), move |ix, _window, cx| {
            let row = match &model.rows[ix] {
                DisplayRow::Header { title, subtitle } => header_row(title, subtitle, ix == 0),
                DisplayRow::Item(i) => {
                    let Some(item) = core_e.read(cx).item(*i) else { return div().into_any_element() };
                    item_row(ix, *i, item, RowLight { selected: *i == selected, hover }, split, this.clone(), cx)
                }
                DisplayRow::GridRow { start, len } => {
                    let (cw, ch, fit) = grid_cell.unwrap_or((112., 112., GridFit::Contain));
                    let (cw, ch) = match grid_fill {
                        Some(w) if titles_in_footer => (w, w),
                        _ => (cw, ch),
                    };
                    grid_row(&core_e, *start..start + len, (selected, hover), (cw, ch, fit), titles_in_footer, &this, cx)
                }
            };
            match opacities.get(&ix) {
                Some(&alpha) => div().opacity(alpha).child(row).into_any_element(),
                None => row,
            }
        })
        .size_full()
        .pt(px(theme::spacing::SM))
        .pb(px(LIST_BOTTOM_INSET))
        .into_any_element();
        if split {
            // the list on the left, the selected item's detail on the right
            let panel = item_detail_panel(item_detail.as_ref(), &link_handler(core_entity.clone()), cx);
            div()
                .size_full()
                .flex()
                .child(div().w(px(SPLIT_LIST_W)).flex_none().h_full().border_r_1().border_color(theme::separator()).child(rows))
                .child(div().flex_1().min_w_0().h_full().pb(px(LIST_BOTTOM_INSET)).child(panel))
                .into_any_element()
        } else {
            rows
        }
    }

    /// The footer, floating over the bottom of the body: on the left a pill with where we are ("Flux" on the root, the
    /// menu's name in a submenu) and the screen's footer title; on the right one with the error, what Enter does and
    /// the actions shortcut.
    fn render_footer(&self, screen: &Screen, cx: &mut Context<Self>) -> Div {
        let core = self.core.read(cx);
        let error = core.error().map(str::to_string);
        let primary = core.primary_action_title();
        let is_form = core.form().is_some();
        let footer_title = core.footer_title();
        let menu_name = match screen {
            Screen::Root => "Flux".to_string(),
            Screen::Loading { title, .. } | Screen::View { title, .. } => title.clone(),
        };
        let menu_icon = core.navigator().top().icon.clone();
        let enter_hint = match (screen, &primary) {
            (Screen::Loading { .. }, _) => None,
            (_, _) if is_form => Some(("Ctrl+↵", "Submit".to_string())),
            (Screen::Root, p) => Some(("↵", p.clone().unwrap_or_else(|| "Run".into()))),
            (_, Some(p)) => Some(("↵", p.to_string())),
            _ => None,
        };
        let has_actions = !matches!(screen, Screen::Loading { .. } | Screen::View { node: flux_api::ViewNode::Input(_), .. }) && (primary.is_some() || is_form);
        // floating surfaces: one capsule each, a hairline for an edge and no hand-made shadow
        let capsule = || div().h(px(theme::size::MENU_BUTTON)).flex().items_center().rounded_full().border_1().border_color(theme::hairline()).bg(theme::floating_surface());
        let where_we_are = capsule()
            .min_w_0()
            .pl(px(theme::spacing::LG))
            .pr(px(theme::spacing::XL))
            .gap(px(theme::spacing::MD))
            .when_some(menu_icon, |d, ic| d.child(div().flex_none().flex().items_center().child(render_icon(&ic, 16., theme::text_secondary().into(), cx))))
            .child(div().flex_none().font_weight(FontWeight::MEDIUM).text_color(theme::text_primary()).child(menu_name))
            .when_some(footer_title, |d, t| d.child(div().min_w_0().truncate().child(t)));
        let shows_hints = error.is_some() || enter_hint.is_some() || has_actions;
        // the primary action and Actions are buttons: a bare label at rest, a capsule of the row hover under the pointer
        let bar_button = |id: &'static str| {
            div()
                .id(id)
                .h(px(theme::size::BAR_BUTTON))
                .px(px(theme::spacing::MD))
                .flex()
                .flex_none()
                .items_center()
                .rounded_full()
                .cursor_pointer()
                .hover(|h| h.bg(theme::row_hover()))
        };
        let clickable_primary = !is_form;
        div()
            .absolute()
            .left(px(theme::spacing::MD))
            .right(px(theme::spacing::MD))
            .bottom(px(theme::spacing::MD))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(theme::spacing::XL))
            .text_size(px(13.))
            .text_color(theme::text_secondary())
            .child(where_we_are)
            .when(shows_hints, |d| {
                d.child(
                    capsule()
                        .flex_none()
                        .min_w_0()
                        .px(px(theme::spacing::XS))
                        .gap(px(theme::spacing::XXS))
                        .when_some(error, |d, e| d.child(div().min_w_0().px(px(theme::spacing::MD)).truncate().text_color(theme::error()).child(e)))
                        .when_some(enter_hint, |d, (key, label)| {
                            d.child(
                                bar_button("footer-primary")
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(theme::text_primary())
                                    .child(hint_item(key, label))
                                    .when(clickable_primary, |b| b.on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.confirm(&Confirm, window, cx)))),
                            )
                        })
                        .when(has_actions, |d| {
                            d.child(div().w(px(1.)).h(px(16.)).flex_none().bg(theme::separator())).child(
                                bar_button("footer-actions")
                                    .child(hint_item("Ctrl+K", "Actions".into()))
                                    .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.toggle_actions(&ToggleActions, window, cx))),
                            )
                        }),
                )
            })
    }

    /// The action panel (Ctrl+K), floating above the footer and lined up with the Actions button.
    fn render_action_panel(&self, cx: &mut App) -> Option<Div> {
        let p = self.core.read(cx).panel()?.clone();
        let rows = p.rows();
        let selected = p.selected_index();
        let rendered: Vec<AnyElement> = rows
            .into_iter()
            .map(|row| match row {
                PanelRow::Header(title) => menu_section_title(title),
                PanelRow::Action { index, entry } => {
                    let destructive = entry.style == ActionStyle::Destructive;
                    let ink: gpui::Hsla = if destructive { theme::destructive().into() } else { theme::text_primary().into() };
                    let glyph: gpui::Hsla = if destructive { theme::destructive().into() } else { theme::text_secondary().into() };
                    let keys = entry.shortcut.as_ref().map(|s| s.keys()).unwrap_or_default();
                    menu_row(index == selected)
                        .id(("panel-action", index))
                        .min_h(px(theme::size::MENU_ICON + theme::spacing::MD * 2.))
                        .py(px(theme::spacing::XS)) // rows with a description grow instead of squeezing the two lines
                        .child(menu_icon_slot(entry.icon.as_ref().map(|i| render_icon(i, 16., glyph, cx))))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .child(div().text_size(px(13.)).text_color(ink).truncate().child(entry.title.clone()))
                                .when_some(entry.description.clone(), |d, s| d.child(div().text_size(px(11.5)).text_color(theme::text_tertiary()).truncate().child(s))),
                        )
                        .when(!keys.is_empty(), |d| d.child(keycaps(&keys.iter().map(String::as_str).collect::<Vec<_>>(), KeyCapStyle::Outline)))
                        .into_any_element()
                }
            })
            .collect();
        Some(
            menu_panel(theme::size::MENU_WIDTH)
                .bottom(px(theme::spacing::MD + theme::size::MENU_BUTTON + theme::spacing::XS))
                .right(px(theme::spacing::MD))
                .max_h(px(320.))
                .child(
                    div()
                        .h(px(theme::size::MENU_ICON + theme::spacing::MD * 2.))
                        .flex_none()
                        .px(px(theme::spacing::MD * 2.))
                        .flex()
                        .items_center()
                        .text_size(px(13.))
                        .child(self.panel_input.clone()),
                )
                .child(div().id("panel-rows").flex_1().overflow_y_scroll().px(px(theme::spacing::SM)).pb(px(theme::spacing::SM)).children(rendered)),
        )
    }

    /// The header filter menu (Ctrl+F), hung under the filter button.
    fn render_filter_menu(&self, cx: &mut Context<Self>) -> Option<Div> {
        self.core.read(cx).filter_menu().map(|selected| {
            let rows = self.core.read(cx).filter_rows();
            menu_panel(theme::size::FILTER_MENU_WIDTH)
                .top(px(theme::size::HEADER + theme::size::HEADER_PADDING * 2. - theme::spacing::XS))
                .right(px(theme::spacing::MD * 2.))
                .occlude()
                .max_h(px(320.))
                .child(div().id("filter-rows").flex_1().overflow_y_scroll().p(px(theme::spacing::SM)).children(rows.into_iter().enumerate().map(|(i, (label, on))| {
                    menu_row(i == selected)
                        .id(("filter-row", i))
                        .h(px(theme::size::MENU_ICON + theme::spacing::MD * 2.))
                        .cursor_pointer()
                        .hover(|h| h.bg(theme::menu_hover()))
                        .text_size(px(13.))
                        .child(div().flex_1().truncate().child(label))
                        .child(menu_icon_slot(on.then(|| svg().path("icons/check.svg").size(px(14.)).text_color(theme::text_secondary()).into_any_element())))
                        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                            this.run(window, cx, |c| {
                                c.filter_menu_set(i);
                                c.filter_menu_select();
                                vec![]
                            })
                        }))
                })))
        })
    }

    /// The confirmation dialog over a dimmed launcher: a glyph tinted by its tone, the question, and two buttons
    /// (Cancel first, the action last and red when it destroys something). Enter confirms, Esc cancels.
    fn render_confirm(&self, cx: &mut Context<Self>) -> Option<Div> {
        let c = self.core.read(cx).confirmation().cloned()?;
        let tone: gpui::Hsla = if c.destructive { theme::destructive().into() } else { theme::text_secondary().into() };
        let glyph = if c.destructive { "icons/triangle-alert.svg" } else { "icons/circle-help.svg" };
        let button = |id: &'static str| {
            div()
                .id(id)
                .flex_1()
                .h(px(theme::size::DIALOG_BUTTON))
                .flex()
                .items_center()
                .justify_center()
                .gap(px(theme::spacing::SM))
                .rounded(px(theme::radius::ROW))
                .cursor_pointer()
                .text_size(px(13.))
                .font_weight(FontWeight::MEDIUM)
        };
        Some(
            div().absolute().size_full().flex().items_center().justify_center().bg(theme::scrim()).child(
                div()
                    .w(px(theme::size::DIALOG_WIDTH))
                    .max_w(relative(0.9))
                    .p(px(theme::spacing::DIALOG_INSET))
                    .rounded(px(theme::radius::DIALOG))
                    .border_1()
                    .border_color(theme::hairline())
                    .bg(theme::floating_surface())
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(theme::spacing::MD))
                    .child(svg().path(glyph).size(px(28.)).text_color(tone))
                    .child(div().text_size(px(15.)).font_weight(FontWeight::SEMIBOLD).text_color(theme::text_primary()).text_center().child(c.title.clone()))
                    .when_some(c.message.clone(), |d, m| d.child(div().text_size(px(13.)).text_color(theme::text_secondary()).text_center().child(m)))
                    .child(
                        div()
                            .w_full()
                            .mt(px(theme::spacing::MD))
                            .flex()
                            .gap(px(theme::spacing::MD))
                            .child(
                                button("confirm-cancel")
                                    .bg(theme::control_surface())
                                    .hover(|h| h.bg(theme::selection()))
                                    .text_color(theme::text_primary())
                                    .child("Cancel")
                                    .child(keycap("Esc", KeyCapStyle::Outline))
                                    .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.back(&Back, window, cx))),
                            )
                            .child(
                                button("confirm-ok")
                                    .bg(if c.destructive { theme::destructive() } else { theme::accent() })
                                    .hover(|h| h.opacity(0.9))
                                    .text_color(gpui::white())
                                    .child("Confirm")
                                    .child(div().text_size(px(12.)).text_color(gpui::white().opacity(0.8)).child("↵"))
                                    .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.confirm(&Confirm, window, cx))),
                            ),
                    ),
            ),
        )
    }
}
