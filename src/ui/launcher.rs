//! The launcher window. It renders [`Core`] state and forwards user input to it; every rule
//! (navigation, actions, search, history, panel, forms, grids, confirmation) lives in `flux-core`.

use std::{collections::HashMap, rc::Rc, time::Duration};

use flux_api::{ActionStyle, Accessory, GridContent, GridFit, KeyInput};
use flux_core::{Core, DetailItem, DisplayRow, Effect, PanelRow, Screen, columns_for};
use gpui::{
    Animation, AnimationExt, AnyElement, App, ClickEvent, Context, Div, Entity, FocusHandle, Focusable, FontWeight, IntoElement, KeyBinding, KeyDownEvent, ListAlignment,
    ListState, ObjectFit, Render, ScrollHandle, Subscription, Window, actions, div, linear_color_stop, linear_gradient, list, point, prelude::*, px, relative, svg,
};

use super::{
    form_ui::{FormKey, FormUi},
    icons::{named_color, render_icon, render_image, render_tile},
    markdown_view, shell, theme,
    text_input::{TextInput, TextInputEvent},
};

actions!(
    flux_launcher,
    [Confirm, Back, SelectNext, SelectPrev, SelectLeft, SelectRight, ToggleActions, ToggleFilter, TogglePin, HistoryPrev, HistoryNext, FocusNext, FocusPrev, PageUp, PageDown]
);

const KEY_CONTEXT: &str = "Launcher";
fn emoji_font(base: &'static str) -> gpui::Font {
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
const ROW_H: f32 = 52.;
const HEADER_H: f32 = 30.;
const CALC_CARD_H: f32 = 112.;
const GRID_GAP: f32 = 8.;
/// Body width available to a grid (window minus its horizontal padding).
/// Horizontal space the grid does not get (the window's padding).
const GRID_MARGIN: f32 = 32.;
/// Width of the list while a detail panel is shown next to it.
const SPLIT_LIST_W: f32 = 270.;

pub fn bind_keys(cx: &mut App) {
    let c = Some(KEY_CONTEXT);
    cx.bind_keys([
        KeyBinding::new("enter", Confirm, c),
        KeyBinding::new("escape", Back, c),
        KeyBinding::new("down", SelectNext, c),
        KeyBinding::new("up", SelectPrev, c),
        KeyBinding::new("left", SelectLeft, c),
        KeyBinding::new("right", SelectRight, c),
        KeyBinding::new("ctrl-h", SelectLeft, c),
        KeyBinding::new("ctrl-l", SelectRight, c),
        KeyBinding::new("ctrl-n", SelectNext, c),
        KeyBinding::new("ctrl-p", SelectPrev, c),
        KeyBinding::new("ctrl-k", ToggleActions, c),
        KeyBinding::new("ctrl-f", ToggleFilter, c),
        KeyBinding::new("ctrl-shift-p", TogglePin, c),
        KeyBinding::new("ctrl-up", HistoryPrev, c),
        KeyBinding::new("ctrl-down", HistoryNext, c),
        KeyBinding::new("tab", FocusNext, c),
        KeyBinding::new("shift-tab", FocusPrev, c),
        KeyBinding::new("pageup", PageUp, c),
        KeyBinding::new("pagedown", PageDown, c),
    ]);
}

pub struct Launcher {
    core: Entity<Core>,
    input: Entity<TextInput>,
    panel_input: Entity<TextInput>,
    list_state: ListState,
    /// (view id, display rows, columns) the list state was built for.
    list_sig: (Option<u64>, usize, usize),
    forms: HashMap<u64, Entity<FormUi>>,
    detail_scroll: ScrollHandle,
    /// Cell side that makes the columns fill the row exactly (grids that show titles in the footer).
    grid_fill: Option<f32>,
    /// Focus target for screens without a text field (detail pages), so keys still reach the launcher.
    root_focus: FocusHandle,
    seen_epoch: u64,
    seen_selected: usize,
    panel_open: bool,
    _subs: Vec<Subscription>,
}

impl Launcher {
    pub fn new(core: Entity<Core>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| TextInput::new("Search commands…", cx));
        let panel_input = cx.new(|cx| TextInput::new("Search actions…", cx));

        let mut subs = Vec::new();
        subs.push(cx.subscribe_in(&input, window, |this, input, event: &TextInputEvent, window, cx| {
            if matches!(event, TextInputEvent::BackspaceOnEmpty) {
                // like Esc, but never closes the launcher from the root
                if this.core.read(cx).navigator().depth() > 1 {
                    this.back(&Back, window, cx);
                }
                return;
            }
            let text = input.read(cx).text().to_string();
            this.core.update(cx, |core, cx| {
                core.set_query(&text);
                cx.notify();
            });
        }));
        subs.push(cx.subscribe_in(&panel_input, window, |this, input, _: &TextInputEvent, _, cx| {
            let text = input.read(cx).text().to_string();
            this.core.update(cx, |core, cx| {
                if let Some(p) = core.panel_mut() {
                    p.set_filter(&text);
                }
                cx.notify();
            });
        }));
        subs.push(cx.observe_in(&core, window, |this, _, window, cx| this.sync(window, cx)));
        theme::set_appearance(window.appearance());
        subs.push(cx.observe_window_appearance(window, |_, window, cx| {
            theme::set_appearance(window.appearance());
            cx.notify();
        }));

        let mut this = Self {
            core,
            input,
            panel_input,
            list_state: ListState::new(0, ListAlignment::Top, px(300.)),
            list_sig: (None, 0, 0),
            forms: HashMap::new(),
            detail_scroll: ScrollHandle::new(),
            grid_fill: None,
            root_focus: cx.focus_handle(),
            seen_epoch: u64::MAX,
            seen_selected: usize::MAX,
            panel_open: false,
            _subs: subs,
        };
        // The search field has focus when the launcher opens; screens without one (a form being
        // shown again after the file chooser, a detail page) focus their own widget in `sync`.
        if this.core.read(cx).shows_search_field() {
            window.focus(&this.input.read(cx).focus_handle(cx), cx);
        }
        this.sync(window, cx);
        this
    }

    fn form_ui(&self, cx: &App) -> Option<Entity<FormUi>> {
        let id = self.core.read(cx).screen().view_id()?;
        self.forms.get(&id).cloned()
    }

    /// Pulls state that the *core* changed into the widgets (text, placeholder, focus, scroll).
    fn sync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (epoch, query, placeholder, secure, panel_open, selected, is_input, is_grid, cols_cell, screen_id, is_form) = {
            let c = self.core.read(cx);
            (
                c.epoch(),
                c.query().to_string(),
                c.placeholder(),
                c.is_secure_input(),
                c.panel().is_some(),
                c.selected(),
                matches!(c.screen(), Screen::View { node: flux_api::ViewNode::Input(_), .. }),
                c.grid_geometry().is_some(),
                c.grid_geometry(),
                c.screen().view_id(),
                c.form().is_some(),
            )
        };

        if let Some((cell_w, _, forced, _)) = cols_cell {
            let avail = f32::from(window.viewport_size().width) - GRID_MARGIN;
            let cols = columns_for(avail, cell_w, GRID_GAP, forced);
            self.grid_fill = Some(((avail - GRID_GAP * (cols as f32 - 1.)) / cols as f32).floor());
            self.core.update(cx, |c, _| c.set_grid_columns(cols));
        }

        // forms: one widget tree per open form screen; drop those no longer on the stack
        if is_form {
            if let Some(id) = screen_id {
                if !self.forms.contains_key(&id) {
                    let core = self.core.clone();
                    let f = cx.new(|cx| FormUi::new(core, window, cx));
                    self.forms.insert(id, f);
                }
            }
        }
        let alive: Vec<u64> = self.core.read(cx).navigator_view_ids();
        self.forms.retain(|id, _| alive.contains(id));
        if let Some(f) = self.form_ui(cx) {
            f.update(cx, |f, cx| f.sync(window, cx));
        }

        if epoch != self.seen_epoch {
            self.seen_epoch = epoch;
            let editing_value = is_input && !query.is_empty();
            self.input.update(cx, |i, cx| {
                i.set_text(&query, cx);
                if editing_value {
                    i.select_all_text(cx); // typing replaces the current value
                }
            });
        }
        self.input.update(cx, |i, cx| {
            i.set_placeholder(&placeholder, cx);
            i.set_secure(secure, cx);
            i.set_arrows_navigate(is_grid, cx);
        });
        if panel_open != self.panel_open {
            self.panel_open = panel_open;
            if panel_open {
                self.panel_input.update(cx, |i, cx| i.set_text("", cx));
                window.focus(&self.panel_input.read(cx).focus_handle(cx), cx);
            } else if is_form {
                if let Some(f) = self.form_ui(cx) {
                    f.update(cx, |f, cx| f.sync(window, cx));
                }
            } else {
                window.focus(&self.input.read(cx).focus_handle(cx), cx);
            }
        }
        if !is_form && !panel_open && !self.core.read(cx).shows_search_field() {
            if !self.root_focus.is_focused(window) {
                window.focus(&self.root_focus, cx);
            }
        } else if !is_form && !panel_open && self.core.read(cx).shows_search_field() {
            // leaving a form (or the panel) gives the search field its focus back
            let h = self.input.read(cx).focus_handle(cx);
            if !h.is_focused(window) && self.forms.is_empty() {
                window.focus(&h, cx);
            }
        }

        // keep the list state in step with the display rows, and the selection visible
        let model = self.core.read(cx).model();
        let sig = (screen_id, model.rows.len(), model.layout.as_ref().map(|l| l.cols).unwrap_or(0));
        if sig != self.list_sig {
            self.list_sig = sig;
            self.list_state.reset(model.rows.len());
        }
        if selected != self.seen_selected || sig != self.list_sig {
            self.seen_selected = selected;
            if let Some(ix) = model.rows.iter().position(|r| match r {
                DisplayRow::Item(i) => *i == selected,
                DisplayRow::GridRow { start, len } => selected >= *start && selected < start + len,
                DisplayRow::Header { .. } => false,
            }) {
                self.list_state.scroll_to_reveal_item(ix);
            }
        }
        cx.notify();
    }

    fn apply(&mut self, effects: Vec<Effect>, window: &mut Window, cx: &mut Context<Self>) {
        for effect in effects {
            match effect {
                Effect::Hide => shell::hide_from_window(&self.core, window, cx),
                Effect::Quit => shell::quit(cx),
                Effect::ResizeLauncher(w, h) => window.resize(super::window::card_size(cx, (w, h))),
                other => shell::apply_one(other, cx),
            }
        }
    }

    fn run(&mut self, window: &mut Window, cx: &mut Context<Self>, f: impl FnOnce(&mut Core) -> Vec<Effect>) {
        let effects = self.core.update(cx, |core, cx| {
            let mut e = f(core);
            e.extend(core.take_effects());
            cx.notify();
            e
        });
        self.apply(effects, window, cx);
    }

    // ------------------------------------------------------------ actions

    fn confirm(&mut self, _: &Confirm, window: &mut Window, cx: &mut Context<Self>) {
        let (panel, confirming, filtering) = {
            let c = self.core.read(cx);
            (c.panel().is_some(), c.confirmation().is_some(), c.filter_menu().is_some())
        };
        if filtering {
            self.run(window, cx, |c| {
                c.filter_menu_select();
                vec![]
            });
            return;
        }
        if !panel && !confirming {
            if let Some(f) = self.form_ui(cx) {
                if f.update(cx, |f, cx| f.key(FormKey::Enter, window, cx)) {
                    self.sync(window, cx);
                    return;
                }
            }
        }
        self.run(window, cx, |c| if panel { c.run_panel_selected() } else { c.activate() });
    }

    fn back(&mut self, _: &Back, window: &mut Window, cx: &mut Context<Self>) {
        let blocked = {
            let c = self.core.read(cx);
            c.panel().is_some() || c.confirmation().is_some() || c.filter_menu().is_some()
        };
        if !blocked {
            if let Some(f) = self.form_ui(cx) {
                if f.update(cx, |f, cx| f.close_popup(cx)) {
                    return;
                }
            }
        }
        self.run(window, cx, |c| c.back());
    }

    fn vertical(&mut self, up: bool, window: &mut Window, cx: &mut Context<Self>) {
        let (panel, confirming, is_form, is_detail) = {
            let c = self.core.read(cx);
            (c.panel().is_some(), c.confirmation().is_some(), c.form().is_some(), c.detail().is_some())
        };
        if confirming {
            return;
        }
        if self.core.read(cx).filter_menu().is_some() {
            self.run(window, cx, |c| {
                c.filter_menu_move(if up { -1 } else { 1 });
                vec![]
            });
            return;
        }
        if panel {
            self.run(window, cx, |c| {
                if let Some(p) = c.panel_mut() {
                    if up { p.select_prev() } else { p.select_next() }
                }
                vec![]
            });
            return;
        }
        if is_form {
            let used = self.form_ui(cx).is_some_and(|f| f.update(cx, |f, cx| f.key(if up { FormKey::Up } else { FormKey::Down }, window, cx)));
            if !used {
                self.run(window, cx, |c| {
                    if up { c.form_focus_prev() } else { c.form_focus_next() }
                    vec![]
                });
                self.sync(window, cx);
            }
            return;
        }
        if is_detail {
            let h = self.detail_scroll.clone();
            let max = h.max_offset().y;
            let y = (h.offset().y + px(if up { 48. } else { -48. })).clamp(-max, px(0.));
            h.set_offset(point(h.offset().x, y));
            cx.notify();
            return;
        }
        self.run(window, cx, |c| {
            if up { c.select_up() } else { c.select_down() }
            vec![]
        });
    }

    fn select_next(&mut self, _: &SelectNext, window: &mut Window, cx: &mut Context<Self>) {
        self.vertical(false, window, cx);
    }

    fn select_prev(&mut self, _: &SelectPrev, window: &mut Window, cx: &mut Context<Self>) {
        self.vertical(true, window, cx);
    }

    fn select_left(&mut self, _: &SelectLeft, window: &mut Window, cx: &mut Context<Self>) {
        if self.core.read(cx).panel().is_none() {
            if let Some(f) = self.form_ui(cx) {
                if f.update(cx, |f, cx| f.key(FormKey::Left, window, cx)) {
                    return;
                }
            }
        }
        self.run(window, cx, |c| {
            c.select_left();
            vec![]
        });
    }

    fn select_right(&mut self, _: &SelectRight, window: &mut Window, cx: &mut Context<Self>) {
        if self.core.read(cx).panel().is_none() {
            if let Some(f) = self.form_ui(cx) {
                if f.update(cx, |f, cx| f.key(FormKey::Right, window, cx)) {
                    return;
                }
            }
        }
        self.run(window, cx, |c| {
            c.select_right();
            vec![]
        });
    }

    fn page(&mut self, down: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.core.read(cx).detail().is_some() {
            let h = self.detail_scroll.clone();
            let max = h.max_offset().y;
            let y = (h.offset().y + px(if down { -280. } else { 280. })).clamp(-max, px(0.));
            h.set_offset(point(h.offset().x, y));
            cx.notify();
            return;
        }
        for _ in 0..6 {
            self.vertical(!down, window, cx);
        }
    }

    fn page_up(&mut self, _: &PageUp, window: &mut Window, cx: &mut Context<Self>) {
        self.page(false, window, cx);
    }

    fn page_down(&mut self, _: &PageDown, window: &mut Window, cx: &mut Context<Self>) {
        self.page(true, window, cx);
    }

    fn focus_next(&mut self, _: &FocusNext, window: &mut Window, cx: &mut Context<Self>) {
        if self.core.read(cx).form().is_some() {
            self.run(window, cx, |c| {
                c.form_focus_next();
                vec![]
            });
            self.sync(window, cx);
        }
    }

    fn focus_prev(&mut self, _: &FocusPrev, window: &mut Window, cx: &mut Context<Self>) {
        if self.core.read(cx).form().is_some() {
            self.run(window, cx, |c| {
                c.form_focus_prev();
                vec![]
            });
            self.sync(window, cx);
        }
    }

    fn toggle_filter(&mut self, _: &ToggleFilter, window: &mut Window, cx: &mut Context<Self>) {
        self.run(window, cx, |c| {
            c.toggle_filter_menu();
            vec![]
        });
    }

    fn toggle_pin(&mut self, _: &TogglePin, window: &mut Window, cx: &mut Context<Self>) {
        self.run(window, cx, |c| {
            c.toggle_pin();
            vec![]
        });
    }

    fn toggle_actions(&mut self, _: &ToggleActions, window: &mut Window, cx: &mut Context<Self>) {
        self.run(window, cx, |c| {
            c.toggle_panel();
            vec![]
        });
    }

    fn history_prev(&mut self, _: &HistoryPrev, window: &mut Window, cx: &mut Context<Self>) {
        self.run(window, cx, |c| {
            c.history_prev();
            vec![]
        });
    }

    fn history_next(&mut self, _: &HistoryNext, window: &mut Window, cx: &mut Context<Self>) {
        self.run(window, cx, |c| {
            c.history_next();
            vec![]
        });
    }

    /// Item-level shortcuts (ctrl+enter, ctrl+shift+c, …): any chord that is not an editor binding.
    fn on_key_down(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let m = &ev.keystroke.modifiers;
        if !(m.control || m.alt || m.platform) {
            return;
        }
        let input = KeyInput { key: ev.keystroke.key.clone(), ctrl: m.control, alt: m.alt, shift: m.shift, meta: m.platform };
        let (hit, effects) = self.core.update(cx, |c, cx| {
            let hit = c.panel().is_none() && c.confirmation().is_none() && c.trigger_shortcut(&input);
            let e = c.take_effects();
            cx.notify();
            (hit, e)
        });
        if hit {
            cx.stop_propagation();
        }
        self.apply(effects, window, cx);
    }
}

impl Focusable for Launcher {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.input.read(cx).focus_handle(cx)
    }
}

// ------------------------------------------------------------------- rows

fn key_badge(key: &str) -> Div {
    div().h(px(18.)).min_w(px(18.)).px_1p5().flex().items_center().justify_center().rounded(px(5.)).bg(theme::chip()).text_size(px(11.)).text_color(theme::text_dim()).child(key.to_string())
}

/// A footer hint: what it does followed by its key badge (just the text when there is no key).
fn hint_item(key: &str, label: String) -> Div {
    let item = div().flex().flex_none().items_center().gap_1p5().child(label);
    if key.is_empty() { item } else { item.child(key_badge(key)) }
}

fn accessory(a: &Accessory, selected: bool, cx: &mut App) -> AnyElement {
    // On the blue selection bar the dim greys are unreadable, so the plain bits turn translucent white.
    let dim: gpui::Hsla = if selected { gpui::white().opacity(0.85) } else { theme::text_faint().into() };
    let mut row = div().flex().items_center().gap_1p5().flex_none();
    if let Some(i) = &a.icon {
        row = row.child(render_icon(i, 14., if selected { dim } else { theme::text_dim().into() }, cx));
    }
    if let Some(p) = a.progress {
        row = row.child(
            div()
                .w(px(56.))
                .h(px(5.))
                .rounded_full()
                .bg(theme::chip())
                .child(div().h_full().w(relative(p.clamp(0., 1.))).rounded_full().bg(theme::accent())),
        );
    }
    if let Some(t) = &a.text {
        row = row.child(div().text_size(px(11.5)).text_color(dim).child(t.clone()));
    }
    if let Some(tag) = &a.tag {
        let color = tag.color.as_deref().map(named_color).unwrap_or_else(|| dim);
        row = row.child(
            div()
                .px_1p5()
                .py_0p5()
                .rounded_full()
                .border_1()
                .border_color(color.opacity(0.5))
                .bg(color.opacity(0.14))
                .text_size(px(11.))
                .text_color(color)
                .child(tag.text.clone()),
        );
    }
    row.into_any_element()
}

/// A section title. Between sections the text sits low, so the space above separates the groups. The first one
/// has the list's own 8 px padding above it, so its text sits a little higher in the row: that padding plus the
/// gap above the text then equals the gap below it.
fn header_row(title: &Option<String>, subtitle: &Option<String>, first: bool) -> AnyElement {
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
fn calc_card(expression: &str, result: &str, caption: &str, selected: bool) -> Div {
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

// ----------------------------------------------------------------- render

impl Render for Launcher {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let core_entity = self.core.clone();
        let core = self.core.read(cx);
        super::text_input::set_error_sound(core.error_sound());
        let screen = core.screen().clone();
        let model = core.model();
        let error = core.error().map(str::to_string);
        let primary = core.primary_action_title();
        let depth = core.navigator().depth();
        let loading = core.is_loading();
        let shows_search = core.shows_search_field();
        let confirmation = core.confirmation().cloned();
        let is_form = core.form().is_some();
        let (empty_title, empty_desc, empty_icon) = core.empty_view();
        let item_count = model.vis.len();
        let detail = core.detail();
        let grid = core.grid_geometry();
        let titles_in_footer = core.grid_titles_in_footer();
        let footer_title = core.footer_title();
        let calc_preview = core.calc_preview();
        let split = core.shows_item_detail();
        let item_detail = core.item_detail();

        let body: AnyElement = match &screen {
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
                let selected = core.selected();
                let this = cx.entity();
                let model2 = model.clone();
                let core_e = core_entity.clone();
                let grid_fill = self.grid_fill;
                let grid_cell = grid.map(|(w, h, _, fit)| (w, h, fit));
                let rows: AnyElement = list(self.list_state.clone(), move |ix, _window, cx| match &model2.rows[ix] {
                    DisplayRow::Header { title, subtitle } => header_row(title, subtitle, ix == 0),
                    DisplayRow::Item(i) => {
                        let Some(item) = core_e.read(cx).item(*i) else { return div().into_any_element() };
                        let is_selected = *i == selected;
                        let on_accent: gpui::Rgba = gpui::white().into();
                        let idx = *i;
                        let this = this.clone();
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
                        div()
                            .id(("row", ix))
                            .group("row")
                            .h(px(ROW_H))
                            .px_2()
                            .child(
                                div()
                                    .size_full()
                                    .px_3()
                                    .rounded(px(theme::RADIUS_ROW))
                                    .flex()
                                    .items_center()
                                    .gap_3()
                                    .when(is_selected, |d| {
                                        let a: gpui::Hsla = theme::accent().into();
                                        d.bg(linear_gradient(180., linear_color_stop(gpui::Hsla { l: (a.l + 0.04).min(1.), ..a }, 0.), linear_color_stop(gpui::Hsla { l: (a.l - 0.03).max(0.), ..a }, 1.)))
                                            .border_1()
                                            .border_color(gpui::white().opacity(0.18))
                                    })
                                    .when(!is_selected, |d| d.group_hover("row", |h| h.bg(theme::hover())))
                                    .child(div().w(px(28.)).flex_none().flex().justify_center().child(match &icon {
                                        Some(ic) => render_tile(ic, 28., cx),
                                        None => div()
                                            .size(px(28.))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .rounded(px(theme::RADIUS_ICON))
                                            .bg(theme::chip())
                                            .text_size(px(15.))
                                            .text_color(if is_selected { on_accent } else { theme::text_dim() })
                                            .child(fallback_letter)
                                            .into_any_element(),
                                    }))
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .flex()
                                            .flex_col()
                                            .child(div().font_weight(FontWeight::MEDIUM).text_color(if is_selected { on_accent } else { theme::text() }).truncate().child(item.title.clone()))
                                            .when_some(item.subtitle.clone(), |d, s| d.child(div().text_size(px(12.)).text_color(if is_selected { gpui::Rgba { a: 0.78, ..on_accent } } else { theme::text_faint() }).truncate().child(s))),
                                    )
                                    .children(item.accessories.iter().filter(|_| !split).map(|a| accessory(a, is_selected, cx))),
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
                    DisplayRow::GridRow { start, len } => {
                        let (cw, ch, fit) = grid_cell.unwrap_or((112., 112., GridFit::Contain));
                        let (cw, ch) = match grid_fill {
                            Some(w) if titles_in_footer => (w, w),
                            _ => (cw, ch),
                        };
                        let mut row = div().px_4().py(px(GRID_GAP / 2.)).flex().gap(px(GRID_GAP));
                        for i in *start..start + len {
                            let Some(cell) = core_e.read(cx).cell(i) else { continue };
                            let is_selected = i == selected;
                            let this = this.clone();
                            let fit = if fit == GridFit::Fill { ObjectFit::Cover } else { ObjectFit::Contain };
                            let content: AnyElement = match &cell.content {
                                GridContent::Image(img) => render_image(img, cw, ch, fit, theme::text_dim().into(), cx),
                                GridContent::Icon(ic) => div().w(px(cw)).h(px(ch)).flex().items_center().justify_center().child(render_icon(ic, (cw.min(ch) * 0.5).clamp(16., 64.), theme::text_dim().into(), cx)).into_any_element(),
                                GridContent::Text(t) => div().w(px(cw)).h(px(ch)).flex().items_center().justify_center().when_some(theme::emoji_base_font(), |d, base| d.font(emoji_font(base))).text_size(px((cw.min(ch) * if titles_in_footer { 0.5 } else { 0.4 }).clamp(14., 48.))).text_color(theme::text()).child(t.clone()).into_any_element(),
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
                                    .when(!is_selected, |d| d.hover(|h| h.bg(theme::hover())))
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

        // left: the name of the menu we are in; right: what Enter does, then the actions shortcut
        let menu_name = match &screen {
            Screen::Root => "Flux".to_string(),
            Screen::Loading { title, .. } | Screen::View { title, .. } => title.clone(),
        };
        let menu_icon = core_entity.read(cx).navigator().top().icon.clone();
        let enter_hint = match (&screen, &primary) {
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

        let filter_label = self.core.read(cx).filter_label();
        let filter_open = self.core.read(cx).filter_menu().is_some();
        let panel = self.core.read(cx).panel().map(|p| {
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
        });

        let filter_menu = self.core.read(cx).filter_menu().map(|selected| {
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
        });

        let confirm_overlay = confirmation.map(|c| {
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
        });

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
            .child(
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
                    .when(!shows_search, |d| d.child(div().text_color(theme::text()).child(screen_title(&screen))))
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
                    }),
            )
            .child(loading_bar(loading))
            .child(div().flex_1().min_h_0().py_2().child(body))
            .child(div().h(px(1.)).bg(theme::divider()))
            .child(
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
                    ),
            )
            .children(panel)
            .children(filter_menu)
            .children(confirm_overlay)
    }
}

fn screen_title(screen: &Screen) -> String {
    match screen {
        Screen::View { title, .. } => title.clone(),
        _ => String::new(),
    }
}

fn centered(title: &str, desc: Option<&str>, icon: Option<&flux_api::Icon>, cx: &mut App) -> AnyElement {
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
fn loading_bar(loading: bool) -> AnyElement {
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

fn progress_block(value: Option<f32>, label: Option<&str>) -> AnyElement {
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
        .when_some(label.map(String::from), |d, l| d.child(div().flex().justify_between().text_size(px(12.)).text_color(theme::text_dim()).child(l).when_some(value, |d, v| d.child(format!("{:.0}%", v * 100.)))))
        .child(bar)
        .into_any_element()
}

/// Opens the links of markdown and metadata through the core, which only lets `http(s)` and `mailto` through.
fn link_handler(core: Entity<Core>) -> markdown_view::LinkHandler {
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
fn detail_content(model: &flux_core::DetailModel, on_link: &markdown_view::LinkHandler, cx: &mut App) -> gpui::Div {
    let mut content = div().flex().flex_col().gap_3();
    for item in &model.items {
        content = content.child(match item {
            DetailItem::Markdown(blocks) => markdown_view::render(blocks, on_link),
            DetailItem::ProgressBar { value, label } => progress_block(*value, label.as_deref()),
            DetailItem::Loading { label } => progress_block(None, label.as_deref().or(Some("Loading…"))),
            DetailItem::Image(image) => div().w_full().flex().justify_center().child(render_image(image, 320., 220., ObjectFit::Contain, theme::text_dim().into(), cx)).into_any_element(),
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
fn item_detail_panel(model: Option<&flux_core::DetailModel>, on_link: &markdown_view::LinkHandler, cx: &mut App) -> AnyElement {
    let content = model.map(|m| detail_content(m, on_link, cx)).unwrap_or_else(|| div());
    let meta = model.filter(|m| !m.metadata.is_empty()).map(|m| div().flex_none().border_t_1().border_color(theme::divider()).px_4().py_3().child(metadata_column(&m.metadata, on_link, MetaLayout::Inline, cx)));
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
fn metadata_panel(items: &[flux_api::MetaItem], on_link: &markdown_view::LinkHandler, cx: &mut App) -> AnyElement {
    div().w(px(220.)).flex_none().h_full().border_l_1().border_color(theme::divider()).px_4().py_3().overflow_hidden().child(metadata_column(items, on_link, MetaLayout::Stacked, cx)).into_any_element()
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
                        div().px_1p5().py_0p5().rounded_full().border_1().border_color(color.opacity(0.5)).bg(color.opacity(0.14)).text_size(px(11.)).text_color(color).child(t.text.clone())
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
