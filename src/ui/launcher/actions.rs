//! Key bindings and the handlers of the launcher's actions.

use super::*;

actions!(
    flux_launcher,
    [Confirm, Back, SelectNext, SelectPrev, SelectLeft, SelectRight, ToggleActions, ToggleFilter, TogglePin, HistoryPrev, HistoryNext, FocusNext, FocusPrev, PageUp, PageDown]
);

pub(super) const KEY_CONTEXT: &str = "Launcher";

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

impl Launcher {
    pub(super) fn confirm(&mut self, _: &Confirm, window: &mut Window, cx: &mut Context<Self>) {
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
        if !panel
            && !confirming
            && let Some(f) = self.form_ui(cx)
            && f.update(cx, |f, cx| f.key(FormKey::Enter, window, cx))
        {
            self.sync(window, cx);
            return;
        }
        self.run(window, cx, |c| if panel { c.run_panel_selected() } else { c.activate() });
    }

    pub(super) fn back(&mut self, _: &Back, window: &mut Window, cx: &mut Context<Self>) {
        let blocked = {
            let c = self.core.read(cx);
            c.panel().is_some() || c.confirmation().is_some() || c.filter_menu().is_some()
        };
        if !blocked
            && let Some(f) = self.form_ui(cx)
            && f.update(cx, |f, cx| f.close_popup(cx))
        {
            return;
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
                    if up {
                        c.form_focus_prev()
                    } else {
                        c.form_focus_next()
                    }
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
            if up {
                c.select_up()
            } else {
                c.select_down()
            }
            vec![]
        });
    }

    pub(super) fn select_next(&mut self, _: &SelectNext, window: &mut Window, cx: &mut Context<Self>) {
        self.vertical(false, window, cx);
    }

    pub(super) fn select_prev(&mut self, _: &SelectPrev, window: &mut Window, cx: &mut Context<Self>) {
        self.vertical(true, window, cx);
    }

    pub(super) fn select_left(&mut self, _: &SelectLeft, window: &mut Window, cx: &mut Context<Self>) {
        if self.core.read(cx).panel().is_none()
            && let Some(f) = self.form_ui(cx)
            && f.update(cx, |f, cx| f.key(FormKey::Left, window, cx))
        {
            return;
        }
        self.run(window, cx, |c| {
            c.select_left();
            vec![]
        });
    }

    pub(super) fn select_right(&mut self, _: &SelectRight, window: &mut Window, cx: &mut Context<Self>) {
        if self.core.read(cx).panel().is_none()
            && let Some(f) = self.form_ui(cx)
            && f.update(cx, |f, cx| f.key(FormKey::Right, window, cx))
        {
            return;
        }
        self.run(window, cx, |c| {
            c.select_right();
            vec![]
        });
    }

    pub(super) fn page(&mut self, down: bool, window: &mut Window, cx: &mut Context<Self>) {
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

    pub(super) fn page_up(&mut self, _: &PageUp, window: &mut Window, cx: &mut Context<Self>) {
        self.page(false, window, cx);
    }

    pub(super) fn page_down(&mut self, _: &PageDown, window: &mut Window, cx: &mut Context<Self>) {
        self.page(true, window, cx);
    }

    pub(super) fn focus_next(&mut self, _: &FocusNext, window: &mut Window, cx: &mut Context<Self>) {
        if self.core.read(cx).form().is_some() {
            self.run(window, cx, |c| {
                c.form_focus_next();
                vec![]
            });
            self.sync(window, cx);
        }
    }

    pub(super) fn focus_prev(&mut self, _: &FocusPrev, window: &mut Window, cx: &mut Context<Self>) {
        if self.core.read(cx).form().is_some() {
            self.run(window, cx, |c| {
                c.form_focus_prev();
                vec![]
            });
            self.sync(window, cx);
        }
    }

    pub(super) fn toggle_filter(&mut self, _: &ToggleFilter, window: &mut Window, cx: &mut Context<Self>) {
        self.run(window, cx, |c| {
            c.toggle_filter_menu();
            vec![]
        });
    }

    pub(super) fn toggle_pin(&mut self, _: &TogglePin, window: &mut Window, cx: &mut Context<Self>) {
        self.run(window, cx, |c| {
            c.toggle_pin();
            vec![]
        });
    }

    pub(super) fn toggle_actions(&mut self, _: &ToggleActions, window: &mut Window, cx: &mut Context<Self>) {
        self.run(window, cx, |c| {
            c.toggle_panel();
            vec![]
        });
    }

    pub(super) fn history_prev(&mut self, _: &HistoryPrev, window: &mut Window, cx: &mut Context<Self>) {
        self.run(window, cx, |c| {
            c.history_prev();
            vec![]
        });
    }

    pub(super) fn history_next(&mut self, _: &HistoryNext, window: &mut Window, cx: &mut Context<Self>) {
        self.run(window, cx, |c| {
            c.history_next();
            vec![]
        });
    }

    /// Item-level shortcuts (ctrl+enter, ctrl+shift+c, …): any chord that is not an editor binding.
    pub(super) fn on_key_down(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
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
