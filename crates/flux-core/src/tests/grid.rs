//! Grids: movement in two dimensions, columns and the emoji grid.

use super::*;

fn grid(n: usize) -> ViewNode {
    ViewNode::Grid(GridView {
        columns: Some(3),
        sections: vec![Section {
            key: "g".into(),
            title: Some("Pics".into()),
            items: (0..n)
                .map(|i| GridItem {
                    key: i.to_string(),
                    title: Some(format!("p{i}")),
                    actions: vec![ActionSection { title: None, actions: vec![act(i as u64 + 1, "Open", None)] }],
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }],
        ..Default::default()
    })
}

#[test]
fn grid_arrows_move_in_two_dimensions_and_actions_follow_the_cell() {
    let mut t = T::new(60);
    open_list(&mut t);
    t.core.on_event(RuntimeEvent::Nav(NavEvent::Replace { old_view_id: 1, view_id: 2, view: grid(8) }));
    let m = t.core.model();
    assert_eq!(m.layout.as_ref().unwrap().cols, 3, "forced columns win over the measured width");
    assert!(matches!(m.rows[0], DisplayRow::Header { .. }) && matches!(m.rows[1], DisplayRow::GridRow { start: 0, len: 3 }));
    t.core.set_grid_columns(5);
    assert_eq!(t.core.model().layout.as_ref().unwrap().cols, 3);
    t.core.select_right();
    t.core.select_down();
    assert_eq!(t.core.selected(), 4);
    t.core.select_down();
    assert_eq!(t.core.selected(), 7, "short last row clamps to its last cell");
    t.core.select_up();
    t.core.select_left();
    assert_eq!(t.core.selected(), 3);
    assert_eq!(t.core.cell(3).unwrap().title.as_deref(), Some("p3"));
    t.sent();
    t.core.activate();
    assert!(matches!(t.sent()[0], RuntimeRequest::InvokeAction { view_id: 2, action_id: 4 }), "enter runs the primary action of the selected cell");
    t.core.select_first();
    t.core.select_last();
    assert_eq!(t.core.selected(), 7);
}

#[test]
fn grid_columns_follow_the_measured_width_when_not_forced() {
    let mut t = T::new(60);
    open_list(&mut t);
    let ViewNode::Grid(mut g) = grid(10) else { panic!() };
    g.columns = None;
    t.core.on_event(RuntimeEvent::Nav(NavEvent::Replace { old_view_id: 1, view_id: 2, view: ViewNode::Grid(g) }));
    t.core.set_grid_columns(4);
    assert_eq!(t.core.model().layout.as_ref().unwrap().cols, 4);
    t.core.set_selected(5);
    t.core.set_grid_columns(2);
    assert_eq!(t.core.selected_key().as_deref(), Some("5"), "the same cell stays selected after a relayout");
}

#[test]
fn emoji_grid_opens_filters_and_copies() {
    let mut t = T::new(60);
    t.select("Search Emojis");
    t.core.activate();
    assert!(t.core.grid_geometry().is_some(), "the emoji picker is a grid");
    let all = t.core.item_count();
    assert!(all > 1000);
    t.core.set_query("heart eyes");
    assert!(t.core.item_count() < all);
    let cell = t.core.cell(0).expect("a match");
    assert!(cell.title.as_deref().unwrap_or_default().contains("heart"));
    let glyph = match &cell.content {
        GridContent::Text(g) => g.clone(),
        other => panic!("emojis are text cells, got {other:?}"),
    };
    assert_eq!(t.core.activate(), [Effect::CopyText(glyph), Effect::Hide]);
}

#[test]
fn emoji_grid_lists_people_emojis_by_their_default_tone() {
    let mut t = T::new(60);
    t.select("Search Emojis");
    t.core.activate();
    t.core.set_query("man technologist");
    assert!(t.core.item_count() > 0, "👨‍💻 is findable");
    assert_eq!(t.core.cell(0).map(|c| c.key), Some("👨‍💻".to_string()));
}
