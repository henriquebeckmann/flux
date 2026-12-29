//! What the current screen shows, ready to draw: items, grid cells, detail panes, pins and the primary action.

use crate::*;

/// One visible list item, ready to draw.
#[derive(Debug, Clone, PartialEq)]
pub struct ItemData {
    pub key: String,
    pub title: String,
    pub subtitle: Option<String>,
    pub icon: Option<Icon>,
    pub accessories: Vec<Accessory>,
    /// Drawn as the calculator's expression → result card instead of a row (title = result, subtitle = expression).
    pub card: bool,
}

/// One visible grid cell, ready to draw.
#[derive(Debug, Clone, PartialEq)]
pub struct CellData {
    pub key: String,
    pub content: GridContent,
    pub title: Option<String>,
    pub subtitle: Option<String>,
}

/// What is shown for the current screen and search: the visible items and the display rows.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Model {
    pub vis: Visible,
    pub rows: Vec<DisplayRow>,
    pub layout: Option<GridLayout>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum DetailItem {
    Markdown(Vec<markdown::Block>),
    ProgressBar { value: Option<f32>, label: Option<String> },
    Loading { label: Option<String> },
    Image(Image),
    Swatch { color: String, label: Option<String> },
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct DetailModel {
    pub items: Vec<DetailItem>,
    pub metadata: Vec<MetaItem>,
}

/// The blocks of a detail screen or of a list item's detail, ready to draw (markdown parsed).
fn detail_items(blocks: &[DetailBlock]) -> Vec<DetailItem> {
    blocks
        .iter()
        .map(|b| match b {
            DetailBlock::Markdown(s) => DetailItem::Markdown(markdown::parse(s)),
            DetailBlock::ProgressBar { value, label } => DetailItem::ProgressBar { value: *value, label: label.clone() },
            DetailBlock::LoadingIndicator { label } => DetailItem::Loading { label: label.clone() },
            DetailBlock::Image(image) => DetailItem::Image(image.clone()),
            DetailBlock::Swatch { color, label } => DetailItem::Swatch { color: color.clone(), label: label.clone() },
        })
        .collect()
}

impl Core {
    fn build_model(&self) -> Model {
        let q = self.query();
        match self.screen() {
            Screen::Root if !self.root_sections.is_empty() => {
                // nothing typed: a titled section per group
                let (mut vis, mut rows, mut start) = (Visible::default(), vec![], 0);
                for (section, &(title, len)) in self.root_sections.iter().enumerate() {
                    vis.sections.push(VSection { section, pinned: false, start, len });
                    vis.items.extend((start..start + len).map(|item| VItem { section, item }));
                    rows.push(DisplayRow::Header { title: Some(title.into()), subtitle: None });
                    rows.extend((start..start + len).map(DisplayRow::Item));
                    start += len;
                }
                Model { rows, vis, layout: None }
            }
            Screen::Root => {
                let n = self.root_results.len();
                let vis = Visible {
                    items: (0..n).map(|i| VItem { section: 0, item: i }).collect(),
                    sections: if n > 0 { vec![VSection { section: 0, pinned: false, start: 0, len: n }] } else { vec![] },
                };
                let mut rows: Vec<DisplayRow> = (0..n).map(DisplayRow::Item).collect();
                // the calculator card is item 0; "Results (8)" heads the commands found, only while searching, and the
                // fallbacks close the list under their own header
                let cards = usize::from(self.calc_row.is_some());
                let results = n - cards - self.root_fallbacks;
                if self.root_fallbacks > 0 {
                    let title = format!("Use \u{201c}{}\u{201d} with\u{2026}", q.trim());
                    rows.insert(n - self.root_fallbacks, DisplayRow::Header { title: Some(title), subtitle: None });
                }
                if !q.trim().is_empty() && results > 0 {
                    rows.insert(cards, DisplayRow::Header { title: Some(format!("Results ({results})")), subtitle: None });
                }
                if self.calc_row.is_some() {
                    rows.insert(0, DisplayRow::Header { title: Some("Calculator".into()), subtitle: None });
                }
                Model { rows, vis, layout: None }
            }
            Screen::View { node: ViewNode::List(v), .. } => {
                let pins = self.pins_of(v.pin_scope.as_deref());
                let vis = visible::visible_list(v, q, self.core_filter(v.events.filter_change), &pins);
                Model { rows: visible::display_list(v, &vis, q), vis, layout: None }
            }
            Screen::View { node: ViewNode::Grid(v), .. } => {
                let pins = self.pins_of(v.pin_scope.as_deref());
                let vis = visible::visible_grid(v, q, self.core_filter(v.events.filter_change), &pins);
                let (layout, rows) = visible::display_grid(v, &vis, self.grid_columns(v), q);
                Model { rows, vis, layout: Some(layout) }
            }
            _ => Model::default(),
        }
    }

    /// Pinned keys of a view's scope, in pinning order (empty when the view is not pinnable).
    fn pins_of(&self, scope: Option<&str>) -> Vec<String> {
        scope.map(|s| self.db.pins(s)).unwrap_or_default()
    }

    /// The pin scope of the current view, if its items can be pinned.
    pub(crate) fn pin_scope(&self) -> Option<&str> {
        match self.screen().node()? {
            ViewNode::List(v) => v.pin_scope.as_deref(),
            ViewNode::Grid(v) => v.pin_scope.as_deref(),
            _ => None,
        }
    }

    /// `Some(pinned)` for the selected item of a pinnable view; `None` when nothing can be pinned here.
    pub fn selected_pinned(&self) -> Option<bool> {
        let key = self.selected_key()?;
        Some(self.db.pins(self.pin_scope()?).contains(&key))
    }

    /// Pins the selected item (or unpins it when it is pinned). Pinned items move to the "Pinned" section; the
    /// selection follows the item. Returns whether anything changed.
    pub fn toggle_pin(&mut self) -> bool {
        if matches!(self.screen(), Screen::Root) {
            // on the root, pinning is the Favorites
            let Some(entry) = self.root_panel().and_then(|p| p.entries().iter().find(|e| matches!(e.target, PanelTarget::ToggleFavorite(_))).cloned()) else { return false };
            self.run_panel_entry(entry);
            return true;
        }
        let (Some(scope), Some(key), Some(pinned)) = (self.pin_scope().map(String::from), self.selected_key(), self.selected_pinned()) else { return false };
        self.db.set_pinned(&scope, &key, !pinned);
        self.nav_mut().top_mut().selected_key = Some(key);
        self.resync_selection();
        self.bump();
        true
    }

    /// The filter the core applies itself (views without `on_filter_change`).
    fn core_filter(&self, handled_by_extension: bool) -> Option<&str> {
        if handled_by_extension { None } else { self.nav.top().filter.as_deref() }
    }

    fn grid_columns(&self, v: &GridView) -> usize {
        v.columns.map(|c| c as usize).unwrap_or(self.grid_cols).max(1)
    }

    /// Visible items and display rows (memoised until something changes).
    pub fn model(&self) -> Rc<Model> {
        if let Some((rev, cols, m)) = &*self.memo.borrow()
            && *rev == self.rev
            && *cols == self.grid_cols
        {
            return m.clone();
        }
        let m = Rc::new(self.build_model());
        *self.memo.borrow_mut() = Some((self.rev, self.grid_cols, m.clone()));
        m
    }

    pub fn item_count(&self) -> usize {
        self.model().vis.len()
    }

    /// `(expression, result)` of the selected entry while the Calculator History is on screen:
    /// the UI shows it in the card above the list.
    pub fn calc_preview(&self) -> Option<(String, String)> {
        let Screen::View { view_id, .. } = self.screen() else { return None };
        if self.calc_view != Some(*view_id) {
            return None;
        }
        let item = self.item(self.selected())?;
        Some((item.subtitle?, item.title))
    }

    /// The i-th visible item of the root, a list or (as text) anything else listable.
    pub fn item(&self, index: usize) -> Option<ItemData> {
        let model = self.model();
        let vi = *model.vis.items.get(index)?;
        match self.screen() {
            Screen::Root => self.root_results.get(vi.item).map(|c| {
                let quicklink = quicklinks::id_of(&c.id).and_then(|id| self.quicklinks.iter().find(|l| l.id == id));
                // what a row is, as a plain word; the calculator needs none
                let kind = match quicklink {
                    Some(l) if l.kind == quicklinks::Kind::Search => Some("Search"),
                    Some(_) => Some("Quicklink"),
                    None if c.id == CALC_RESULT => None,
                    None if c.id == SHELL_RUN => Some("Shell"),
                    None if c.id.starts_with(fallbacks::PREFIX) => None,
                    None if custom_commands::id_of(&c.id).is_some() => Some("Custom"),
                    None if snippets::file_of(&c.id).is_some() => Some("Snippet"),
                    None if c.id.starts_with(APP_PREFIX) => Some("Application"),
                    None => Some("Command"),
                };
                // the alias (a quicklink's keyword) as a tag before the kind, so the user sees what to type next time
                let snippet_keyword = || snippets::file_of(&c.id).and_then(|f| self.snippets.iter().find(|s| s.file == f)).map(|s| s.keyword.clone());
                let alias = self.aliases.get(&c.id).cloned().or_else(|| quicklink.map(|l| l.keyword.clone())).or_else(snippet_keyword).filter(|a| !a.is_empty());
                let alias = alias.map(|a| Accessory { tag: Some(Tag { text: a, color: None }), ..Default::default() });
                let accessories = alias.into_iter().chain(kind.map(|text| Accessory { text: Some(text.into()), ..Default::default() })).collect();
                ItemData {
                    key: c.id.clone(),
                    title: c.title.clone(),
                    // hidden unless asked for in Settings; the calculator card always needs it (the expression)
                    subtitle: if self.root_subtitles || c.id == CALC_RESULT { c.subtitle.clone() } else { None },
                    icon: match quicklink {
                        Some(l) => Some(quicklinks::icon(l)),
                        None => c.icon.as_deref().map(command_icon).map(|i| match category_tint(&c.id, c.icon.as_deref().unwrap_or("")) {
                            Some(tint) if !matches!(i.kind, IconKind::Image(_)) => Icon { tint: Some(tint.into()), ..i },
                            _ => i,
                        }),
                    },
                    accessories,
                    card: c.id == CALC_RESULT,
                }
            }),
            Screen::View { node: ViewNode::List(v), .. } => {
                let it = v.sections.get(vi.section)?.items.get(vi.item)?;
                Some(ItemData {
                    key: it.key.clone(),
                    title: it.title.clone(),
                    subtitle: it.subtitle.clone(),
                    icon: it.icon.clone(),
                    accessories: it.accessories.clone(),
                    card: false,
                })
            }
            _ => None,
        }
    }

    pub fn cell(&self, index: usize) -> Option<CellData> {
        let model = self.model();
        let vi = *model.vis.items.get(index)?;
        let Screen::View { node: ViewNode::Grid(v), .. } = self.screen() else { return None };
        let it = v.sections.get(vi.section)?.items.get(vi.item)?;
        Some(CellData { key: it.key.clone(), content: it.content.clone(), title: it.title.clone(), subtitle: it.subtitle.clone() })
    }

    pub(crate) fn key_at(&self, index: usize) -> Option<String> {
        let model = self.model();
        let vi = *model.vis.items.get(index)?;
        match self.screen() {
            Screen::Root => self.root_results.get(vi.item).map(|c| c.id.clone()),
            Screen::View { node: ViewNode::List(v), .. } => Some(v.sections.get(vi.section)?.items.get(vi.item)?.key.clone()),
            Screen::View { node: ViewNode::Grid(v), .. } => Some(v.sections.get(vi.section)?.items.get(vi.item)?.key.clone()),
            _ => None,
        }
    }

    pub(crate) fn index_of_key(&self, key: &str) -> Option<usize> {
        (0..self.item_count()).find(|i| self.key_at(*i).as_deref() == Some(key))
    }

    /// Key of the selected item.
    pub fn selected_key(&self) -> Option<String> {
        self.key_at(self.selected())
    }

    pub fn empty_view(&self) -> (String, Option<String>, Option<Icon>) {
        let from = |e: &EmptyView| (e.title.clone().unwrap_or_else(|| "No results".into()), e.description.clone(), e.icon.clone());
        match self.screen() {
            Screen::Loading { .. } => ("Loading…".into(), None, None),
            Screen::View { node: ViewNode::List(v), .. } => from(&v.empty),
            Screen::View { node: ViewNode::Grid(v), .. } => from(&v.empty),
            _ => ("No commands found".into(), None, None),
        }
    }

    /// Cell box (w, h) for the current grid, and its forced column count.
    pub fn grid_geometry(&self) -> Option<(f32, f32, Option<u32>, GridFit)> {
        match self.top_node() {
            Some(ViewNode::Grid(v)) => {
                let (w, h) = v.size.cell();
                Some((w, h, v.columns, v.fit))
            }
            _ => None,
        }
    }

    /// For grids that ask for it, the title of the selected cell (shown in the footer, not under the cells).
    pub fn footer_title(&self) -> Option<String> {
        match self.top_node() {
            Some(ViewNode::Grid(v)) if v.title_in_footer => self.cell(self.selected()).and_then(|c| c.title),
            _ => None,
        }
    }

    pub fn grid_titles_in_footer(&self) -> bool {
        matches!(self.top_node(), Some(ViewNode::Grid(v)) if v.title_in_footer)
    }

    pub fn detail(&self) -> Option<Rc<DetailModel>> {
        let Some(ViewNode::Detail(d)) = self.top_node() else { return None };
        if let Some((rev, m)) = &*self.detail_memo.borrow()
            && *rev == self.rev
        {
            return Some(m.clone());
        }
        let m = Rc::new(DetailModel { items: detail_items(&d.blocks), metadata: d.metadata.clone() });
        *self.detail_memo.borrow_mut() = Some((self.rev, m.clone()));
        Some(m)
    }

    /// Whether the list on screen is split with a detail panel (`is_showing_detail`).
    pub fn shows_item_detail(&self) -> bool {
        matches!(self.top_node(), Some(ViewNode::List(l)) if l.is_showing_detail)
    }

    /// The detail of the selected list item, to draw in the panel on the right while the list shows details.
    pub fn item_detail(&self) -> Option<DetailModel> {
        let Some(ViewNode::List(l)) = self.top_node() else { return None };
        if !l.is_showing_detail {
            return None;
        }
        let model = self.model();
        let vi = model.vis.items.get(self.selected())?;
        let d = l.sections.get(vi.section)?.items.get(vi.item)?.detail.as_ref()?;
        Some(DetailModel { items: detail_items(&d.blocks), metadata: d.metadata.clone() })
    }

    /// Title and shortcut of the primary action of the selected item (for the footer).
    pub fn primary_action_title(&self) -> Option<String> {
        match self.screen() {
            Screen::Root => self.root_results.get(self.selected()).map(|c| {
                if c.id.starts_with(APP_PREFIX) {
                    "Open"
                } else if c.id == CALC_RESULT {
                    "Copy"
                } else if c.id == SHELL_RUN {
                    "Run Command"
                } else if snippets::file_of(&c.id).is_some() {
                    "Paste"
                } else {
                    "Run"
                }
                .to_string()
            }),
            Screen::View { node: ViewNode::Input(_), .. } => Some("Save".into()),
            Screen::View { node: ViewNode::Form(_), .. } => Some("Submit".into()),
            Screen::View { .. } => {
                let (_, sections) = self.selected_sections()?;
                resolve_actions(&sections).first().map(|r| r.spec.title.clone())
            }
            Screen::Loading { .. } => None,
        }
    }

    /// Actions available for what is selected: the item's own, then the view's global ones.
    pub(crate) fn selected_sections(&self) -> Option<(u64, Vec<ActionSection>)> {
        let Screen::View { view_id, node, .. } = self.screen() else { return None };
        let model = self.model();
        let vi = model.vis.items.get(self.selected());
        let mut out = match (node, vi) {
            (ViewNode::List(v), Some(vi)) => v.sections.get(vi.section)?.items.get(vi.item)?.actions.clone(),
            (ViewNode::Grid(v), Some(vi)) => v.sections.get(vi.section)?.items.get(vi.item)?.actions.clone(),
            _ => vec![],
        };
        out.extend(node.global_actions().iter().cloned());
        Some((*view_id, out))
    }

    // ------------------------------------------------------------- input
}
