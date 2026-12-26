//! Remembered searches (Up/Down in the search field), command usage and calculator history.

use crate::*;

impl Core {
    /// Ctrl+Up: previous (older) search; the text must be reloaded from [`Core::query`].
    pub fn history_prev(&mut self) -> bool {
        if !self.nav.is_root() {
            return false;
        }
        if self.history_idx.is_none() {
            self.history = if self.history_enabled { self.db.recent_searches(HISTORY_LIMIT) } else { vec![] };
        }
        if self.history.is_empty() {
            return false;
        }
        let idx = self.history_idx.map(|i| (i + 1).min(self.history.len() - 1)).unwrap_or(0);
        self.apply_history(Some(idx));
        true
    }

    /// Ctrl+Down: newer search, ending at an empty box.
    pub fn history_next(&mut self) -> bool {
        let Some(i) = self.history_idx else { return false };
        self.apply_history(i.checked_sub(1));
        true
    }

    fn apply_history(&mut self, idx: Option<usize>) {
        let text = idx.map(|i| self.history[i].clone()).unwrap_or_default();
        let top = self.nav_mut().top_mut();
        top.query = text;
        top.selected = 0;
        top.selected_key = None;
        self.history_idx = idx;
        self.refresh_root();
        self.bump();
    }

    // ----------------------------------------------------------- running

    /// Follows the calculation being typed without saving it yet: the history only gets the
    /// *final* one. While the search stays the same calculation (growing, shrinking, or briefly
    /// incomplete such as `10 * 10 +`) the pending one is just replaced; once the search is about
    /// something else (another calculation, other text, or empty) the pending one is saved.
    pub(crate) fn track_calculation(&mut self) {
        let q = self.query().trim().to_string();
        let related = |pending: &str| !q.is_empty() && (q.starts_with(pending) || pending.starts_with(&q));
        if self.calc_pending.as_ref().is_some_and(|(p, _)| !related(p)) {
            self.flush_calc();
        }
        if let Some(row) = self.calc_row.clone()
            && self.history_enabled {
                self.calc_pending = Some(row);
            }
    }

    /// Saves the pending calculation (when the history is on) and forgets it.
    pub(crate) fn flush_calc(&mut self) {
        let Some((expr, result)) = self.calc_pending.take() else { return };
        if self.history_enabled {
            self.db.record_calc(&expr, &result);
            self.refresh_calc_history();
        }
    }

    pub(crate) fn record_use(&self, id: &str) {
        if self.history_enabled {
            self.db.record_use(id);
        }
    }

    pub(crate) fn record_search(&self, query: &str) {
        if self.history_enabled {
            self.db.record_search(query);
        }
    }
}
