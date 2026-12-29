//! Which items of a list/grid are shown for the current search, in which order, and how they
//! are laid out as display rows (section headers interleaved). Pure and cheap to recompute.

use flux_api::{GridItem, GridView, ListItem, ListView};

use crate::{gridnav::GridLayout, search::fuzzy_score};

/// A visible item: indices into the view's `sections[section].items[item]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VItem {
    pub section: usize,
    pub item: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VSection {
    /// Index into the view's `sections`; meaningless for the "Pinned" section, which has no source section.
    pub section: usize,
    /// The synthetic "Pinned" section, listed first: its items come from every section.
    pub pinned: bool,
    /// Range in [`Visible::items`].
    pub start: usize,
    pub len: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Visible {
    pub items: Vec<VItem>,
    pub sections: Vec<VSection>,
}

impl Visible {
    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}

/// What a row of the display list is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DisplayRow {
    Header {
        title: Option<String>,
        subtitle: Option<String>,
    },
    /// A list item: index into [`Visible::items`].
    Item(usize),
    /// A grid line: items `start..start+len` of [`Visible::items`].
    GridRow {
        start: usize,
        len: usize,
    },
}

trait Searchable {
    fn texts(&self) -> (&str, Option<&str>, &[String]);
    fn group(&self) -> Option<&str>;
    fn key(&self) -> &str;
}

impl Searchable for ListItem {
    fn texts(&self) -> (&str, Option<&str>, &[String]) {
        (&self.title, self.subtitle.as_deref(), &self.keywords)
    }

    fn group(&self) -> Option<&str> {
        self.group.as_deref()
    }

    fn key(&self) -> &str {
        &self.key
    }
}

impl Searchable for GridItem {
    fn texts(&self) -> (&str, Option<&str>, &[String]) {
        (self.title.as_deref().unwrap_or(""), self.subtitle.as_deref(), &self.keywords)
    }

    fn group(&self) -> Option<&str> {
        self.group.as_deref()
    }

    fn key(&self) -> &str {
        &self.key
    }
}

fn score<T: Searchable>(q: &str, it: &T) -> Option<i32> {
    let (title, subtitle, keywords) = it.texts();
    let mut best = fuzzy_score(q, title);
    for other in subtitle.into_iter().chain(keywords.iter().map(String::as_str)) {
        best = best.max(fuzzy_score(q, other).map(|s| s - s / 5 - 1)); // title matches rank above the rest
    }
    best
}

/// Whether the header filter keeps an item: it names the item's section or the item's `group`.
fn in_filter<T: Searchable>(filter: Option<&str>, section_key: &str, it: &T) -> bool {
    filter.is_none_or(|f| f == section_key || it.group() == Some(f))
}

/// `pinned`: keys to list first, in this order, under a "Pinned" section (an item moves out of its own section).
/// They obey the search and the header filter like any other item.
fn build<T: Searchable>(sections: &[(usize, &str, &[T])], q: &str, filtering: bool, filter: Option<&str>, pinned: &[String]) -> Visible {
    let pin_at: std::collections::HashMap<&str, usize> = pinned.iter().enumerate().map(|(i, k)| (k.as_str(), i)).collect();
    let mut v = Visible::default();
    let mut pins: Vec<(usize, VItem)> = Vec::new();
    for (si, key, items) in sections {
        let mut scored: Vec<(i32, usize)> = items
            .iter()
            .enumerate()
            .filter(|(_, it)| in_filter(filter, key, *it))
            .filter_map(|(i, it)| if filtering && !q.is_empty() { score(q, it).map(|s| (s, i)) } else { Some((0, i)) })
            .collect();
        if filtering && !q.is_empty() {
            scored.sort_by_key(|a| std::cmp::Reverse(a.0)); // stable: ties keep the extension's order
        }
        scored.retain(|(_, i)| match pin_at.get(items[*i].key()) {
            Some(at) => {
                pins.push((*at, VItem { section: *si, item: *i }));
                false
            }
            None => true,
        });
        if scored.is_empty() {
            continue;
        }
        v.sections.push(VSection { section: *si, pinned: false, start: v.items.len(), len: scored.len() });
        v.items.extend(scored.into_iter().map(|(_, i)| VItem { section: *si, item: i }));
    }
    if pins.is_empty() {
        return v;
    }
    pins.sort_by_key(|(at, _)| *at);
    let n = pins.len();
    for s in &mut v.sections {
        s.start += n;
    }
    v.sections.insert(0, VSection { section: 0, pinned: true, start: 0, len: n });
    v.items.splice(0..0, pins.into_iter().map(|(_, it)| it));
    v
}

/// Items left out by the header filter (`section_filter` = the chosen option, matched against the
/// section keys and the items' `group`). Views that handle `on_filter_change` pass `None`: the extension filters.
pub fn visible_list(view: &ListView, query: &str, section_filter: Option<&str>, pinned: &[String]) -> Visible {
    let secs: Vec<(usize, &str, &[ListItem])> = view.sections.iter().enumerate().map(|(i, s)| (i, s.key.as_str(), s.items.as_slice())).collect();
    build(&secs, query, view.filtering, section_filter, pinned)
}

pub fn visible_grid(view: &GridView, query: &str, section_filter: Option<&str>, pinned: &[String]) -> Visible {
    let secs: Vec<(usize, &str, &[GridItem])> = view.sections.iter().enumerate().map(|(i, s)| (i, s.key.as_str(), s.items.as_slice())).collect();
    build(&secs, query, view.filtering, section_filter, pinned)
}

fn header_of(sec: &flux_api::Section<impl Sized>) -> Option<DisplayRow> {
    (sec.title.is_some() || sec.subtitle.is_some()).then(|| DisplayRow::Header { title: sec.title.clone(), subtitle: sec.subtitle.clone() })
}

/// What a header says when the section has no title of its own: "Results (8)" while searching, else how many
/// entries the screen lists ("8 entries").
fn untitled_header(query: &str, entries: usize) -> DisplayRow {
    let title = if query.trim().is_empty() { if entries == 1 { "1 entry".to_string() } else { format!("{entries} entries") } } else { format!("Results ({entries})") };
    DisplayRow::Header { title: Some(title), subtitle: None }
}

/// The header of the `at`-th visible section: "Pinned" for the synthetic one, else the view section's own. The first
/// section after "Pinned" (or the first of the screen) that has no title gets [`untitled_header`], which also counts
/// the untitled sections that follow it; `titled(i)` says whether visible section `i` has a title.
fn header_for(vis: &Visible, at: usize, sec: &flux_api::Section<impl Sized>, query: &str, titled: &dyn Fn(usize) -> bool) -> Option<DisplayRow> {
    if vis.sections[at].pinned {
        return Some(DisplayRow::Header { title: Some("Pinned".into()), subtitle: None });
    }
    header_of(sec).or_else(|| {
        let first = vis.sections.iter().position(|s| !s.pinned) == Some(at);
        first.then(|| {
            let entries = vis.sections[at..].iter().enumerate().take_while(|(i, _)| *i == 0 || !titled(at + i)).map(|(_, s)| s.len).sum();
            untitled_header(query, entries)
        })
    })
}

pub fn display_list(view: &ListView, vis: &Visible, query: &str) -> Vec<DisplayRow> {
    let titled = |i: usize| header_of(&view.sections[vis.sections[i].section]).is_some();
    let mut rows = Vec::with_capacity(vis.len() + vis.sections.len());
    for (at, s) in vis.sections.iter().enumerate() {
        rows.extend(header_for(vis, at, &view.sections[s.section], query, &titled));
        rows.extend((s.start..s.start + s.len).map(DisplayRow::Item));
    }
    rows
}

/// Layout of a grid for `cols` columns, plus its display rows (headers and grid lines).
pub fn display_grid(view: &GridView, vis: &Visible, cols: usize, query: &str) -> (GridLayout, Vec<DisplayRow>) {
    let titled = |i: usize| header_of(&view.sections[vis.sections[i].section]).is_some();
    let sizes: Vec<usize> = vis.sections.iter().map(|s| s.len).collect();
    let layout = GridLayout::new(&sizes, cols);
    let mut rows = Vec::new();
    for r in &layout.rows {
        if r.first_in_section {
            rows.extend(header_for(vis, r.section, &view.sections[vis.sections[r.section].section], query, &titled));
        }
        rows.push(DisplayRow::GridRow { start: r.start, len: r.len });
    }
    (layout, rows)
}

#[cfg(test)]
mod tests {
    use flux_api::Section;

    use super::*;

    fn item(key: &str, title: &str, kw: &[&str]) -> ListItem {
        ListItem { key: key.into(), title: title.into(), keywords: kw.iter().map(|s| s.to_string()).collect(), ..Default::default() }
    }

    fn view(filtering: bool) -> ListView {
        ListView {
            filtering,
            sections: vec![
                Section {
                    key: "a".into(),
                    title: Some("Apps".into()),
                    items: vec![item("1", "Firefox", &["browser"]), item("2", "Files", &[]), item("3", "Terminal", &[])],
                    ..Default::default()
                },
                Section { key: "b".into(), title: None, items: vec![item("4", "Fish shell", &["terminal"])], ..Default::default() },
            ],
            ..Default::default()
        }
    }

    #[test]
    fn no_query_shows_everything_in_order() {
        let v = visible_list(&view(true), "", None, &[]);
        assert_eq!(v.items.len(), 4);
        assert_eq!(v.sections, vec![VSection { section: 0, pinned: false, start: 0, len: 3 }, VSection { section: 1, pinned: false, start: 3, len: 1 }]);
    }

    #[test]
    fn fuzzy_filtering_drops_empty_sections_and_matches_keywords() {
        let vw = view(true);
        let v = visible_list(&vw, "brow", None, &[]);
        assert_eq!(v.items, vec![VItem { section: 0, item: 0 }], "matched through a keyword");
        assert_eq!(v.sections.len(), 1, "the other section is hidden");
        let none = visible_list(&vw, "zzzz", None, &[]);
        assert!(none.is_empty() && none.sections.is_empty());
        // title matches outrank keyword matches
        let t = visible_list(&vw, "term", None, &[]);
        assert_eq!(t.items[0], VItem { section: 0, item: 2 });
        assert_eq!(t.items[1], VItem { section: 1, item: 0 });
    }

    #[test]
    fn filtering_false_leaves_the_items_exactly_as_given() {
        let v = visible_list(&view(false), "zzzz", None, &[]);
        assert_eq!(v.items.len(), 4);
    }

    #[test]
    fn display_rows_interleave_headers_only_for_titled_sections() {
        let vw = view(true);
        let vis = visible_list(&vw, "", None, &[]);
        let rows = display_list(&vw, &vis, "");
        assert_eq!(rows[0], DisplayRow::Header { title: Some("Apps".into()), subtitle: None });
        assert_eq!(rows.len(), 1 + 3 + 1, "the untitled section has no header");
        assert_eq!(rows[4], DisplayRow::Item(3));
    }

    #[test]
    fn grid_rows_follow_columns() {
        let g = GridView {
            sections: vec![Section {
                key: "s".into(),
                title: Some("T".into()),
                items: (0..5).map(|i| GridItem { key: i.to_string(), title: Some(format!("n{i}")), ..Default::default() }).collect(),
                ..Default::default()
            }],
            ..Default::default()
        };
        let vis = visible_grid(&g, "", None, &[]);
        let (layout, rows) = display_grid(&g, &vis, 2, "");
        assert_eq!(layout.rows.len(), 3);
        assert_eq!(rows[0], DisplayRow::Header { title: Some("T".into()), subtitle: None });
        assert_eq!(rows[3], DisplayRow::GridRow { start: 4, len: 1 });
        let q = visible_grid(&g, "n3", None, &[]);
        assert_eq!(q.items, vec![VItem { section: 0, item: 3 }]);
    }

    #[test]
    fn the_filter_matches_a_section_key_or_an_item_group() {
        let item = |k: &str, g: Option<&str>| ListItem { key: k.into(), title: k.into(), group: g.map(Into::into), ..Default::default() };
        let v = ListView {
            sections: vec![Section { key: "s".into(), items: vec![item("a", Some("x")), item("b", Some("y")), item("c", None)], ..Default::default() }],
            ..Default::default()
        };
        let keys = |f: Option<&str>| visible_list(&v, "", f, &[]).items.iter().map(|i| i.item).collect::<Vec<_>>();
        assert_eq!(keys(None), [0, 1, 2]);
        assert_eq!(keys(Some("x")), [0], "an item group");
        assert_eq!(keys(Some("s")), [0, 1, 2], "the section key keeps all its items");
        assert!(keys(Some("zzz")).is_empty());
    }

    #[test]
    fn pinned_items_lead_in_pin_order_and_still_obey_the_search_and_the_filter() {
        let it = |k: &str, g: &str| ListItem { key: k.into(), title: k.into(), group: Some(g.into()), ..Default::default() };
        let v = ListView {
            sections: vec![
                Section { key: "s1".into(), title: Some("One".into()), items: vec![it("a", "x"), it("b", "x"), it("c", "y")], ..Default::default() },
                Section { key: "s2".into(), title: Some("Two".into()), items: vec![it("d", "y"), it("e", "x")], ..Default::default() },
            ],
            ..Default::default()
        };
        let pins = ["e".to_string(), "b".to_string(), "gone".to_string()];
        let keys = |vis: &Visible| vis.items.iter().map(|i| v.sections[i.section].items[i.item].key.clone()).collect::<Vec<_>>();

        let vis = visible_list(&v, "", None, &pins);
        assert_eq!(keys(&vis), ["e", "b", "a", "c", "d"], "pinned first, in pin order, out of their own sections");
        assert_eq!(vis.sections.iter().map(|s| (s.pinned, s.start, s.len)).collect::<Vec<_>>(), [(true, 0, 2), (false, 2, 2), (false, 4, 1)]);
        let rows = display_list(&v, &vis, "");
        assert_eq!(rows[0], DisplayRow::Header { title: Some("Pinned".into()), subtitle: None });
        assert_eq!(rows[3], DisplayRow::Header { title: Some("One".into()), subtitle: None });

        let untitled = ListView { sections: vec![Section { key: "s".into(), items: vec![it("a", "x"), it("b", "x")], ..Default::default() }], ..Default::default() };
        let header = |rows: &[DisplayRow], at: usize| match &rows[at] {
            DisplayRow::Header { title, .. } => title.clone(),
            other => panic!("not a header: {other:?}"),
        };
        let pinned = ["b".to_string()];
        let rows = display_list(&untitled, &visible_list(&untitled, "", None, &pinned), "");
        assert_eq!(header(&rows, 2).as_deref(), Some("1 entry"), "untitled after Pinned: how many entries, when idle");
        let rows = display_list(&untitled, &visible_list(&untitled, "a", None, &pinned), "a");
        assert_eq!(header(&rows, 0).as_deref(), Some("Results (1)"), "or Results while searching, with how many");
        let rows = display_list(&untitled, &visible_list(&untitled, "", None, &[]), "");
        assert_eq!(header(&rows, 0).as_deref(), Some("2 entries"), "the count also heads a screen without pins");
        assert_eq!(rows.len(), 3);
    }
}
