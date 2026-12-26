//! The Search Emojis grid.

use super::*;

/// The emoji picker: a grid of every emoji, one section per Unicode group. Skin-tone variants are left out
/// (they would multiply the grid by five); the default glyph is what gets copied. (The crate reports
/// that default as `SkinTone::Default`, not `None`, for every emoji that accepts a tone.) Cells are wide enough for
/// the name to wrap onto two lines.
pub fn emoji_grid() -> Native {
    let mut ids = Ids::new();
    let filter = ViewFilter {
        all_label: "All Categories".into(),
        options: emojis::Group::iter()
            .map(|g| FieldOption { value: format!("{g:?}"), title: emoji_group_title(g).into(), icon: None, section: None })
            .collect(),
    };
    let sections = emojis::Group::iter()
        .map(|group| {
            let items = group
                .emojis()
                .filter(|e| matches!(e.skin_tone(), None | Some(emojis::SkinTone::Default)))
                .map(|e| {
                    let mut actions = vec![ids.action("Copy Emoji", NativeAction::CopyAndClose(e.as_str().into()))];
                    if let Some(code) = e.shortcode() {
                        actions.push(ids.action("Copy Shortcode", NativeAction::CopyAndClose(format!(":{code}:"))));
                    }
                    GridItem {
                        key: e.as_str().into(),
                        content: GridContent::Text(e.as_str().into()),
                        title: Some(e.name().into()),
                        subtitle: None,
                        keywords: e.shortcodes().map(|c| c.replace('_', " ")).collect(),
                        group: None,
                        actions: vec![ActionSection { title: None, actions }],
                    }
                })
                .collect();
            Section { key: format!("{group:?}"), title: Some(emoji_group_title(group).into()), items, ..Default::default() }
        })
        .collect();
    let node = ViewNode::Grid(GridView {
        title: Some("Emojis".into()),
        search_bar_placeholder: Some("Search emojis…".into()),
        size: GridSize::Custom { width: 76., height: 76. },
        title_in_footer: true,
        empty: EmptyView { title: Some("No emojis found".into()), description: Some("Try another word, such as smile or heart".into()), icon: Some(icon("star", "gray")) },
        sections,
        filter: Some(filter),
        pin_scope: Some("builtin:emojis".into()),
        ..Default::default()
    });
    Native { node, actions: ids.map }
}

fn emoji_group_title(group: emojis::Group) -> &'static str {
    use emojis::Group::*;
    match group {
        SmileysAndEmotion => "Smileys & Emotion",
        PeopleAndBody => "People & Body",
        AnimalsAndNature => "Animals & Nature",
        FoodAndDrink => "Food & Drink",
        TravelAndPlaces => "Travel & Places",
        Activities => "Activities",
        Objects => "Objects",
        Symbols => "Symbols",
        Flags => "Flags",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emoji_grid_groups_emojis_and_copies_glyph_and_shortcode() {
        let n = emoji_grid();
        let ViewNode::Grid(g) = &n.node else { panic!() };
        assert_eq!(g.sections.len(), 9);
        let smile = g.items().find(|i| i.key == "😄").expect("smile is listed");
        assert_eq!(smile.title.as_deref(), Some("grinning face with smiling eyes"));
        assert_eq!(n.actions[&smile.actions[0].actions[0].id], NativeAction::CopyAndClose("😄".into()));
        assert_eq!(n.actions[&smile.actions[0].actions[1].id], NativeAction::CopyAndClose(":smile:".into()));
        assert!(g.items().all(|i| i.key != "👍🏽"), "skin tone variants are not listed");
        let mut keys: Vec<_> = g.items().map(|i| i.key.clone()).collect();
        keys.sort();
        keys.dedup();
        assert_eq!(keys.len(), g.items().count(), "keys are unique");
    }
}
