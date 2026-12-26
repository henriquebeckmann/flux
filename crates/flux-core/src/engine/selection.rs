//! The search query and moving the selection through lists and grids.

use crate::*;

impl Core {
    /// The UI reports how many columns fit; the model re-lays out when it changes.
    pub fn set_grid_columns(&mut self, cols: usize) {
        let cols = cols.max(1);
        if cols != self.grid_cols {
            self.grid_cols = cols;
            self.dirty();
            self.resync_selection();
        }
    }

    pub(crate) fn bump(&mut self) {
        self.epoch += 1;
    }

    /// The user typed: update the search text of the current screen.
    pub fn set_query(&mut self, query: &str) {
        self.error = None;
        self.history_idx = None;
        let top = self.nav_mut().top_mut();
        top.query = query.to_string();
        top.selected = 0;
        top.selected_key = None;
        if self.nav.is_root() {
            self.refresh_root();
            self.track_calculation();
        }
        self.refresh_shell_view();
        self.refresh_clip_view();
        self.refresh_exec_view();
        self.resync_selection();
        if let Screen::View { view_id, node, .. } = self.screen()
            && node.events().is_some_and(|e| e.search_change) {
                let (view_id, text) = (*view_id, self.query().to_string());
                self.runtime.send(RuntimeRequest::SearchChanged { view_id, text });
            }
    }

    pub fn set_selected(&mut self, index: usize) {
        let n = self.item_count();
        let key = if n == 0 { None } else { self.key_at(index.min(n - 1)) };
        let top = self.nav_mut().top_mut();
        top.selected = if n == 0 { 0 } else { index.min(n - 1) };
        top.selected_key = key;
        self.report_selection();
    }

    /// After the visible set changed (typing, patch, relayout): keep the *same item* selected by
    /// key when it is still there, otherwise stay near the old position.
    pub(crate) fn resync_selection(&mut self) {
        self.drop_stale_filter();
        let n = self.item_count();
        let key = self.nav.top().selected_key.clone();
        let (selected, new_key) = match key.as_deref().and_then(|k| self.index_of_key(k)) {
            Some(i) => (i, key),
            None => {
                let i = if n == 0 { 0 } else { self.nav.top().selected.min(n - 1) };
                (i, if n == 0 { None } else { self.key_at(i) })
            }
        };
        let top = self.nav.top_mut();
        top.selected = selected;
        top.selected_key = new_key;
        self.report_selection();
    }

    /// Tells the extension when the selected item changed (only if it listens).
    fn report_selection(&mut self) {
        let Screen::View { view_id, node, .. } = self.screen() else { return };
        if !node.events().is_some_and(|e| e.selection_change) {
            return;
        }
        let (view_id, key) = (*view_id, self.nav.top().selected_key.clone());
        if self.nav.top().reported_key.as_ref() == Some(&key) {
            return;
        }
        self.nav.top_mut().reported_key = Some(key.clone());
        self.runtime.send(RuntimeRequest::SelectionChanged { view_id, key });
    }

    pub fn select_next(&mut self) {
        self.step(1);
    }

    pub fn select_prev(&mut self) {
        self.step(-1);
    }

    pub(crate) fn step(&mut self, delta: isize) {
        let len = self.item_count();
        if len > 0 {
            self.set_selected((self.selected() as isize + delta).rem_euclid(len as isize) as usize);
        }
    }

    pub fn select_first(&mut self) {
        self.set_selected(0);
    }

    pub fn select_last(&mut self) {
        let n = self.item_count();
        self.set_selected(n.saturating_sub(1));
    }

    /// Grid arrows (also used by lists: up/down = prev/next, left/right ignored).
    pub fn select_left(&mut self) {
        self.grid_move(|l, i| l.left(i));
    }

    pub fn select_right(&mut self) {
        self.grid_move(|l, i| l.right(i));
    }

    pub fn select_up(&mut self) {
        match self.model().layout.is_some() {
            true => self.grid_move(|l, i| l.up(i)),
            false => self.select_prev(),
        }
    }

    pub fn select_down(&mut self) {
        match self.model().layout.is_some() {
            true => self.grid_move(|l, i| l.down(i)),
            false => self.select_next(),
        }
    }

    fn grid_move(&mut self, f: impl Fn(&GridLayout, usize) -> usize) {
        let model = self.model();
        if let Some(layout) = &model.layout {
            let to = f(layout, self.selected());
            self.set_selected(to);
        }
    }
}
