//! The launcher window. It renders [`Core`] state and forwards user input to it; every rule
//! (navigation, actions, search, history, panel, forms, grids, confirmation) lives in `flux-core`.

use std::{collections::HashMap, rc::Rc, time::Duration};

use flux_api::{Accessory, ActionStyle, GridContent, GridFit, KeyInput};
use flux_core::{Core, DetailItem, DisplayRow, Effect, PanelRow, Screen, columns_for};
use gpui::{
    Animation, AnimationExt, AnyElement, App, ClickEvent, Context, Div, Entity, FocusHandle, Focusable, FontWeight, IntoElement, KeyBinding, KeyDownEvent, ListAlignment,
    ListState, ObjectFit, Render, ScrollHandle, Subscription, Window, actions, div, list, point, prelude::*, px, relative, svg,
};

use super::{
    form_ui::{FormKey, FormUi},
    icons::{named_color, render_icon, render_image, render_tile},
    markdown_view, reduce_motion, shell,
    text_input::{self, TextInput, TextInputEvent},
    theme,
};

mod actions;
mod detail;
mod render;
mod rows;
mod widgets;

pub use actions::bind_keys;
use actions::*;
use detail::*;
use widgets::*;

/// Where a list row's content starts: the list's inset plus the row's own.
const ROW_INSET: f32 = theme::spacing::MD * 2.;
/// The search glyph (and the back chevron) is centred on the rows' icon column; the query starts on their titles.
const HEADER_GLYPH: f32 = 20.;
const HEADER_GLYPH_LEFT: f32 = ROW_INSET + (theme::size::RESULT_ROW_ICON - HEADER_GLYPH) / 2.;
const HEADER_GAP: f32 = ROW_INSET + theme::size::RESULT_ROW_ICON + theme::spacing::LG - HEADER_GLYPH_LEFT - HEADER_GLYPH;
/// The list runs under the floating footer by this much.
const LIST_BOTTOM_INSET: f32 = theme::size::BOTTOM_BAR + theme::spacing::XS;
const ROW_H: f32 = 52.;
/// A row with no second line (no subtitle).
const ROW_H_COMPACT: f32 = 40.;
const CALC_CARD_H: f32 = 112.;
const GRID_GAP: f32 = 8.;
/// Body width available to a grid (window minus its horizontal padding).
/// Horizontal space the grid does not get (the window's padding).
const GRID_MARGIN: f32 = 32.;
/// Width of the list while a detail panel is shown next to it.
const SPLIT_LIST_W: f32 = 270.;

/// Pointer travel, in pixels, that arms the hover again.
const HOVER_SLOP: f32 = 3.;

#[derive(Default)]
struct HoverArming {
    armed: bool,
    /// Where the pointer was first seen since the hover was disarmed.
    anchor: Option<gpui::Point<gpui::Pixels>>,
}

impl HoverArming {
    fn disarm(&mut self) {
        self.armed = false;
        self.anchor = None;
    }

    /// The pointer moved to `at`; true when that arms the hover.
    fn moved(&mut self, at: gpui::Point<gpui::Pixels>) -> bool {
        if self.armed {
            return false;
        }
        match self.anchor {
            None => {
                self.anchor = Some(at);
                false
            }
            Some(a) => {
                let (dx, dy) = (f32::from(at.x - a.x), f32::from(at.y - a.y));
                self.armed = dx.hypot(dy) > HOVER_SLOP;
                self.armed
            }
        }
    }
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
    /// Hover lights rows only once the pointer has moved: a launcher shown under a resting pointer, or a row that
    /// slides under it as the keys or the wheel move the list, lights nothing.
    hover: HoverArming,
    _subs: Vec<Subscription>,
}

impl Launcher {
    pub fn new(core: Entity<Core>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| TextInput::new("Search for apps and commands…", cx));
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
            hover: HoverArming::default(),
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
        if is_form
            && let Some(id) = screen_id
            && !self.forms.contains_key(&id)
        {
            let core = self.core.clone();
            let f = cx.new(|cx| FormUi::new(core, window, cx));
            self.forms.insert(id, f);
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
            self.hover.disarm();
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
}

impl Focusable for Launcher {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.input.read(cx).focus_handle(cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hover_arms_only_after_the_pointer_travels_past_the_slop() {
        let mut h = HoverArming::default();
        assert!(!h.moved(point(px(100.), px(100.)))); // first sight: the anchor
        assert!(!h.moved(point(px(102.), px(101.))));
        assert!(h.moved(point(px(105.), px(100.))));
        assert!(h.armed);
        h.disarm();
        assert!(!h.armed && h.anchor.is_none());
    }
}
