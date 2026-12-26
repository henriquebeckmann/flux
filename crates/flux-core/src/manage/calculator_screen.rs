//! Calculator History.

use super::*;

/// The calculator history: `(expression, result, used_at in microseconds)`, newest first.
pub fn calculator_history(entries: &[(String, String, i64)], now_micros: i64) -> Native {
    let mut ids = Ids::new();
    let items = entries
        .iter()
        .map(|(expr, result, used_at)| {
            let edit = ids.action("Edit Expression", NativeAction::EditCalc(expr.clone()));
            let copy_result = ids.action("Copy Result", NativeAction::CopyAndClose(result.clone()));
            let mut cont = ids.action("Continue from Result", NativeAction::EditCalc(result.clone()));
            cont.shortcut = Some(Shortcut::new("r").ctrl());
            let copy_expr = ids.action("Copy Expression", NativeAction::CopyAndClose(expr.clone()));
            let copy_both = ids.action("Copy Expression and Result", NativeAction::CopyAndClose(format!("{expr} = {result}")));
            let delete = ids.action("Delete Entry", NativeAction::DeleteCalc(expr.clone()));
            let mut clear = ids.action("Clear History", NativeAction::ClearCalcHistory);
            clear.style = ActionStyle::Destructive;
            clear.confirm = Some(Confirm { title: "Clear the calculator history?".into(), message: Some("Every saved calculation is deleted.".into()) });
            ListItem {
                key: expr.clone(),
                title: result.clone(),
                subtitle: Some(expr.clone()),
                icon: Some(icon("calculator", "green")),
                accessories: vec![Accessory { text: Some(ago((now_micros - used_at) / 1_000_000)), ..Default::default() }],
                keywords: vec![],
                group: None,
                actions: vec![
                    ActionSection { title: None, actions: vec![edit, copy_result, cont, copy_expr, copy_both] },
                    ActionSection { title: None, actions: vec![delete, clear] },
                ],
                detail: None,
            }
        })
        .collect();
    let node = ViewNode::List(ListView {
        title: Some("Calculator History".into()),
        search_bar_placeholder: Some("Search calculations…".into()),
        empty: EmptyView {
            title: Some("No calculations yet".into()),
            description: Some("Type an expression such as 2*(3+4) in the launcher's search".into()),
            icon: Some(icon("calculator", "gray")),
        },
        sections: vec![Section { key: "all".into(), items, ..Default::default() }],
        ..Default::default()
    });
    Native { node, actions: ids.map }
}
