//! What the keys do in the widgets of a form (dropdown, tag picker, calendar, file chips), without GPUI:
//! [`Pickers`] holds which option is highlighted and which popup is open, and each key returns what the
//! form widget has to do with it. [`super::form_ui`] is the glue that draws this state and writes the values.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

use flux_api::{Field, FieldKind, FieldOption, FieldValue};
use flux_core::{
    FormState,
    dates::{Date, DateTime},
};

/// Keys the launcher routes to the focused form field (they are bound as actions there).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormKey {
    Enter,
    Up,
    Down,
    Left,
    Right,
}

/// Calendar popup state of one date field.
#[derive(Debug, Clone, PartialEq)]
pub struct Calendar {
    pub cursor: Date,
    pub hour: u32,
    pub minute: u32,
    /// `Some(0)` = editing the hour, `Some(1)` = the minute (datetime fields, after picking a day).
    pub time_stage: Option<usize>,
}

/// What a key asks the form to do.
#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    /// The field does not use the key.
    Ignored,
    /// The field used the key (moved a cursor, opened or closed a popup).
    Used,
    /// The field used the key and its value becomes this.
    Set(FieldValue),
    /// Enter in a text field: focus the next field, or submit on the last one.
    AdvanceOrSubmit,
    /// Enter in a file field: add the typed path, or open the file chooser when nothing is typed.
    FileEnter,
}

/// The interactive state of a form's pickers.
#[derive(Debug, Default)]
pub struct Pickers {
    /// Highlighted option of dropdowns / tag pickers / file chips.
    pub cursor: HashMap<String, usize>,
    /// The field whose popup (dropdown list, calendar) is open.
    pub open: Option<String>,
    pub calendars: HashMap<String, Calendar>,
}

impl Pickers {
    pub fn is_open(&self, id: &str) -> bool {
        self.open.as_deref() == Some(id)
    }

    /// Opens the calendar of a date field on its value (or on `today`; 09:00 for a new date and time).
    pub fn open_calendar(&mut self, id: &str, include_time: bool, current: &str, today: Date) {
        let (date, hour, minute) = if include_time {
            DateTime::parse(current).map(|d| (d.date, d.hour, d.minute)).unwrap_or((today, 9, 0))
        } else {
            (Date::parse(current).unwrap_or(today), 0, 0)
        };
        self.calendars.insert(id.to_string(), Calendar { cursor: date, hour, minute, time_stage: None });
        self.open = Some(id.to_string());
    }

    /// Enter/Up/Down/Left/Right on the focused field.
    pub fn key(&mut self, field: &Field, state: &FormState, key: FormKey, today: Date) -> Outcome {
        let id = field.id.as_str();
        let is_open = self.is_open(id);
        if matches!(key, FormKey::Left | FormKey::Right) {
            let named = if key == FormKey::Left { "left" } else { "right" };
            let handled = matches!(field.kind, FieldKind::TagPicker { .. } | FieldKind::FilePicker { .. }) || (matches!(field.kind, FieldKind::DatePicker { .. }) && is_open);
            if !handled {
                return Outcome::Ignored;
            }
            return match self.field_key(field, state, named, None, today) {
                Some(v) => Outcome::Set(v),
                None => Outcome::Used,
            };
        }
        match (&field.kind, key) {
            (FieldKind::Checkbox { .. }, FormKey::Enter) => Outcome::Set(FieldValue::Bool(!state.bool(id))),
            (FieldKind::Dropdown { options }, k) => self.dropdown_key(id, options, state, k, is_open),
            (FieldKind::TagPicker { options }, k) => self.tags_key(id, options, state, k),
            (FieldKind::DatePicker { include_time, min, max }, k) => self.date_key(id, *include_time, min.as_deref(), max.as_deref(), state, k, is_open, today),
            (FieldKind::FilePicker { .. }, FormKey::Enter) => Outcome::FileEnter,
            (FieldKind::Text | FieldKind::Password, FormKey::Enter) => Outcome::AdvanceOrSubmit,
            _ => Outcome::Ignored,
        }
    }

    fn dropdown_key(&mut self, id: &str, options: &[FieldOption], state: &FormState, key: FormKey, is_open: bool) -> Outcome {
        let sel = options.iter().position(|o| o.value == state.text(id)).unwrap_or(0);
        match (key, is_open) {
            (FormKey::Enter | FormKey::Down, false) => {
                self.open = Some(id.to_string());
                self.cursor.insert(id.to_string(), sel);
                Outcome::Used
            }
            (FormKey::Up, false) => Outcome::Ignored,
            (FormKey::Up, true) | (FormKey::Down, true) => {
                let c = self.cursor.get(id).copied().unwrap_or(sel) as isize + if key == FormKey::Down { 1 } else { -1 };
                self.cursor.insert(id.to_string(), c.rem_euclid(options.len().max(1) as isize) as usize);
                Outcome::Used
            }
            (FormKey::Enter, true) => {
                let c = self.cursor.get(id).copied().unwrap_or(sel);
                self.open = None;
                match options.get(c) {
                    Some(o) => Outcome::Set(FieldValue::Text(o.value.clone())),
                    None => Outcome::Used,
                }
            }
            _ => Outcome::Ignored,
        }
    }

    fn tags_key(&mut self, id: &str, options: &[FieldOption], state: &FormState, key: FormKey) -> Outcome {
        if options.is_empty() {
            return Outcome::Ignored;
        }
        match key {
            FormKey::Enter => {
                let c = self.cursor.get(id).copied().unwrap_or(0).min(options.len() - 1);
                Outcome::Set(toggled(state, id, &options[c].value))
            }
            _ => Outcome::Ignored,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn date_key(&mut self, id: &str, include_time: bool, min: Option<&str>, max: Option<&str>, state: &FormState, key: FormKey, is_open: bool, today: Date) -> Outcome {
        match (key, is_open) {
            (FormKey::Enter | FormKey::Down, false) => {
                self.open_calendar(id, include_time, state.text(id), today);
                Outcome::Used
            }
            (FormKey::Up, false) => Outcome::Ignored,
            (k, true) => {
                let Some(cal) = self.calendars.get_mut(id) else { return Outcome::Ignored };
                match (k, cal.time_stage) {
                    (FormKey::Up | FormKey::Down, None) => cal.cursor = cal.cursor.add_days(if k == FormKey::Down { 7 } else { -7 }),
                    (FormKey::Up | FormKey::Down, Some(stage)) => {
                        let d = if k == FormKey::Up { 1 } else { -1 };
                        if stage == 0 {
                            cal.hour = (cal.hour as i32 + d).rem_euclid(24) as u32;
                        } else {
                            cal.minute = (cal.minute as i32 + d * 5).rem_euclid(60) as u32;
                        }
                    }
                    (FormKey::Enter, None) => {
                        if !in_bounds(cal.cursor, min, max) {
                            return Outcome::Used; // outside min/max: not selectable
                        }
                        if include_time {
                            cal.time_stage = Some(0);
                        } else {
                            let iso = cal.cursor.iso();
                            self.open = None;
                            return Outcome::Set(FieldValue::Text(iso));
                        }
                    }
                    (FormKey::Enter, Some(0)) => cal.time_stage = Some(1),
                    (FormKey::Enter, Some(_)) => {
                        let v = DateTime { date: cal.cursor, hour: cal.hour, minute: cal.minute }.iso();
                        self.open = None;
                        return Outcome::Set(FieldValue::Text(v));
                    }
                    _ => {}
                }
                Outcome::Used
            }
            _ => Outcome::Ignored,
        }
    }

    /// Keys that are not actions in the launcher: characters, arrows, space, page keys. `k` is the key's
    /// name (`"space"`, `"left"`, `"pageup"`…), `key_char` what it types. Returns the field's new value, if any.
    pub fn field_key(&mut self, field: &Field, state: &FormState, k: &str, key_char: Option<&str>, today: Date) -> Option<FieldValue> {
        let id = field.id.as_str();
        let is_open = self.is_open(id);
        match &field.kind {
            FieldKind::Checkbox { .. } if k == "space" => return Some(FieldValue::Bool(!state.bool(id))),
            FieldKind::Dropdown { options } => {
                if k == "space" && !is_open {
                    self.open = Some(id.to_string());
                    let sel = options.iter().position(|o| o.value == state.text(id)).unwrap_or(0);
                    self.cursor.insert(id.to_string(), sel);
                } else if is_open {
                    // type-ahead: jump to the first option starting with the typed letter
                    if let Some(ch) = key_char.filter(|c| c.chars().count() == 1 && c.trim() != "") {
                        let ch = ch.to_lowercase();
                        if let Some(i) = options.iter().position(|o| o.title.to_lowercase().starts_with(&ch)) {
                            self.cursor.insert(id.to_string(), i);
                        }
                    }
                }
            }
            FieldKind::TagPicker { options } if !options.is_empty() => {
                let c = self.cursor.get(id).copied().unwrap_or(0);
                match k {
                    "left" => {
                        self.cursor.insert(id.to_string(), c.saturating_sub(1));
                    }
                    "right" => {
                        self.cursor.insert(id.to_string(), (c + 1).min(options.len() - 1));
                    }
                    "space" => return Some(toggled(state, id, &options[c.min(options.len() - 1)].value)),
                    _ => {}
                }
            }
            FieldKind::DatePicker { include_time, .. } => {
                if is_open {
                    if let Some(cal) = self.calendars.get_mut(id) {
                        match (k, cal.time_stage) {
                            ("left", None) => cal.cursor = cal.cursor.add_days(-1),
                            ("right", None) => cal.cursor = cal.cursor.add_days(1),
                            ("pageup", None) => cal.cursor = cal.cursor.add_months(-1),
                            ("pagedown", None) => cal.cursor = cal.cursor.add_months(1),
                            ("home", None) => cal.cursor = today,
                            ("left", Some(_)) => cal.time_stage = Some(0),
                            ("right", Some(_)) => cal.time_stage = Some(1),
                            _ => {}
                        }
                    }
                } else if k == "space" {
                    // open like Enter does
                    self.open_calendar(id, *include_time, state.text(id), today);
                } else if k == "backspace" || k == "delete" {
                    return Some(FieldValue::Text(String::new()));
                }
            }
            FieldKind::FilePicker { .. } => {
                let files = state.list(id);
                let c = self.cursor.get(id).copied().unwrap_or(0);
                match k {
                    "left" => {
                        self.cursor.insert(id.to_string(), c.saturating_sub(1));
                    }
                    "right" if !files.is_empty() => {
                        self.cursor.insert(id.to_string(), (c + 1).min(files.len() - 1));
                    }
                    "delete" | "backspace" if !files.is_empty() => {
                        let mut f = files.to_vec();
                        f.remove(c.min(f.len() - 1));
                        return Some(FieldValue::List(f));
                    }
                    _ => {}
                }
            }
            _ => {}
        }
        None
    }
}

/// The tags of field `id` with `value` added, or removed when it is already there.
pub fn toggled(state: &FormState, id: &str, value: &str) -> FieldValue {
    let mut list: Vec<String> = state.list(id).to_vec();
    match list.iter().position(|x| x == value) {
        Some(p) => {
            list.remove(p);
        }
        None => list.push(value.to_string()),
    }
    FieldValue::List(list)
}

/// Whether a day is inside the field's `min`/`max` (compared by their date part).
fn in_bounds(d: Date, min: Option<&str>, max: Option<&str>) -> bool {
    let iso = d.iso();
    let (lo, hi) = (min.map(|m| &m[..10.min(m.len())]), max.map(|m| &m[..10.min(m.len())]));
    lo.is_none_or(|m| iso.as_str() >= m) && hi.is_none_or(|m| iso.as_str() <= m)
}

/// A path typed in a file field: the field's new list of paths, or why it is refused (shown under the field).
/// `~/` expands to `home`; `current` is the field's list, kept when the field takes several paths.
pub fn typed_path(typed: &str, home: Option<&Path>, multiple: bool, directories: bool, files: bool, current: &[String]) -> Result<Vec<String>, String> {
    let expanded: PathBuf = match typed.strip_prefix("~/") {
        Some(rest) => home.map(|h| h.join(rest)).unwrap_or_else(|| typed.into()),
        None => typed.into(),
    };
    if !expanded.is_absolute() {
        return Err("Use an absolute path".into());
    } else if expanded.is_dir() && !directories {
        return Err("That is a folder; this field takes files".into());
    } else if expanded.is_file() && !files {
        return Err("That is a file; this field takes folders".into());
    } else if !expanded.exists() {
        return Err("No such file or folder".into());
    }
    let p = expanded.to_string_lossy().into_owned();
    let mut list = if multiple { current.to_vec() } else { vec![] };
    if !list.contains(&p) {
        list.push(p);
    }
    Ok(list)
}

#[cfg(test)]
mod tests {
    use flux_api::FormView;

    use super::*;

    const TODAY: Date = Date { year: 2026, month: 12, day: 26 };

    fn opt(value: &str, title: &str) -> FieldOption {
        FieldOption { value: value.into(), title: title.into(), icon: None, section: None }
    }

    fn field(kind: FieldKind, value: Option<FieldValue>) -> Field {
        Field { default: value, ..Field::new("f", kind) }
    }

    fn state(f: &Field) -> FormState {
        FormState::new(&FormView { fields: vec![f.clone()], ..Default::default() })
    }

    fn fruits() -> Field {
        field(FieldKind::Dropdown { options: vec![opt("a", "Apple"), opt("b", "Banana"), opt("c", "cherry")] }, Some(FieldValue::Text("b".into())))
    }

    fn text(s: &str) -> FieldValue {
        FieldValue::Text(s.into())
    }

    fn list(items: &[&str]) -> FieldValue {
        FieldValue::List(items.iter().map(|s| s.to_string()).collect())
    }

    #[test]
    fn a_dropdown_opens_on_its_value_wraps_around_and_enter_picks_and_closes() {
        let (f, mut p) = (fruits(), Pickers::default());
        let st = state(&f);
        assert_eq!(p.key(&f, &st, FormKey::Up, TODAY), Outcome::Ignored, "Up on a closed dropdown leaves the key to the form");
        assert_eq!(p.key(&f, &st, FormKey::Down, TODAY), Outcome::Used);
        assert!(p.is_open("f"));
        assert_eq!(p.cursor["f"], 1, "opens on the current value");
        p.key(&f, &st, FormKey::Down, TODAY);
        p.key(&f, &st, FormKey::Down, TODAY);
        assert_eq!(p.cursor["f"], 0, "Down past the last option wraps to the first");
        p.key(&f, &st, FormKey::Up, TODAY);
        assert_eq!(p.cursor["f"], 2, "Up past the first wraps to the last");
        assert_eq!(p.key(&f, &st, FormKey::Enter, TODAY), Outcome::Set(text("c")));
        assert!(!p.is_open("f"));
    }

    #[test]
    fn space_opens_a_dropdown_and_typing_a_letter_jumps_to_the_first_option_with_it() {
        let (f, mut p) = (fruits(), Pickers::default());
        let st = state(&f);
        assert_eq!(p.field_key(&f, &st, "c", Some("c"), TODAY), None);
        assert!(p.cursor.is_empty(), "typing does nothing while the list is closed");
        p.field_key(&f, &st, "space", Some(" "), TODAY);
        assert!(p.is_open("f"));
        p.field_key(&f, &st, "c", Some("C"), TODAY);
        assert_eq!(p.cursor["f"], 2, "type-ahead ignores case");
        p.field_key(&f, &st, "z", Some("z"), TODAY);
        assert_eq!(p.cursor["f"], 2, "a letter no option starts with keeps the cursor");
    }

    #[test]
    fn a_tag_picker_toggles_the_tag_under_the_cursor_and_the_cursor_stops_at_the_ends() {
        let f = field(FieldKind::TagPicker { options: vec![opt("x", "X"), opt("y", "Y")] }, Some(list(&["y"])));
        let (st, mut p) = (state(&f), Pickers::default());
        assert_eq!(p.key(&f, &st, FormKey::Enter, TODAY), Outcome::Set(list(&["y", "x"])), "Enter adds the tag under the cursor");
        assert_eq!(p.key(&f, &st, FormKey::Left, TODAY), Outcome::Used);
        assert_eq!(p.cursor["f"], 0);
        p.key(&f, &st, FormKey::Right, TODAY);
        p.key(&f, &st, FormKey::Right, TODAY);
        assert_eq!(p.cursor["f"], 1, "Right stops at the last tag");
        assert_eq!(p.field_key(&f, &st, "space", None, TODAY), Some(list(&[])), "space removes a tag that is on");
        let empty = field(FieldKind::TagPicker { options: vec![] }, None);
        assert_eq!(p.key(&empty, &state(&empty), FormKey::Enter, TODAY), Outcome::Ignored);
    }

    fn date(value: &str, min: Option<&str>, max: Option<&str>, include_time: bool) -> Field {
        let v = (!value.is_empty()).then(|| text(value));
        field(FieldKind::DatePicker { include_time, min: min.map(String::from), max: max.map(String::from) }, v)
    }

    #[test]
    fn a_calendar_opens_on_the_value_or_today_and_moves_by_day_week_and_month() {
        let mut p = Pickers::default();
        let empty = date("", None, None, false);
        p.key(&empty, &state(&empty), FormKey::Enter, TODAY);
        assert_eq!(p.calendars["f"].cursor, TODAY, "an empty field opens on today");

        let f = date("2026-01-31", None, None, false);
        let st = state(&f);
        let mut p = Pickers::default();
        assert_eq!(p.key(&f, &st, FormKey::Up, TODAY), Outcome::Ignored);
        assert_eq!(p.key(&f, &st, FormKey::Left, TODAY), Outcome::Ignored, "arrows sideways only move a calendar that is open");
        p.key(&f, &st, FormKey::Down, TODAY);
        let at = |p: &Pickers| p.calendars["f"].cursor.iso();
        assert_eq!(at(&p), "2026-01-31");
        p.key(&f, &st, FormKey::Down, TODAY);
        assert_eq!(at(&p), "2026-02-07", "Down is a week later");
        p.key(&f, &st, FormKey::Left, TODAY);
        assert_eq!(at(&p), "2026-02-06");
        p.field_key(&f, &st, "pageup", None, TODAY);
        assert_eq!(at(&p), "2026-01-06");
        p.field_key(&f, &st, "pagedown", None, TODAY);
        p.field_key(&f, &st, "right", None, TODAY);
        assert_eq!(at(&p), "2026-02-07");
        p.field_key(&f, &st, "home", None, TODAY);
        assert_eq!(p.calendars["f"].cursor, TODAY);
        assert_eq!(p.key(&f, &st, FormKey::Enter, TODAY), Outcome::Set(text("2026-12-26")));
        assert!(!p.is_open("f"), "picking a day closes a date-only calendar");
    }

    #[test]
    fn days_outside_min_and_max_cannot_be_picked() {
        let f = date("2026-03-10", Some("2026-03-05"), Some("2026-03-12T18:00"), false);
        let (st, mut p) = (state(&f), Pickers::default());
        p.key(&f, &st, FormKey::Enter, TODAY);
        p.key(&f, &st, FormKey::Down, TODAY); // 03-17, after max
        assert_eq!(p.key(&f, &st, FormKey::Enter, TODAY), Outcome::Used);
        assert!(p.is_open("f"), "the calendar stays open");
        p.key(&f, &st, FormKey::Up, TODAY);
        p.key(&f, &st, FormKey::Up, TODAY); // 03-03, before min
        assert_eq!(p.key(&f, &st, FormKey::Enter, TODAY), Outcome::Used);
        p.key(&f, &st, FormKey::Right, TODAY);
        p.key(&f, &st, FormKey::Right, TODAY); // 03-05, the min itself
        assert_eq!(p.key(&f, &st, FormKey::Enter, TODAY), Outcome::Set(text("2026-03-05")));
    }

    #[test]
    fn a_date_and_time_goes_through_the_hour_and_the_minute_before_it_is_set() {
        let empty = date("", None, None, true);
        let mut p = Pickers::default();
        p.key(&empty, &state(&empty), FormKey::Enter, TODAY);
        assert_eq!((p.calendars["f"].hour, p.calendars["f"].minute), (9, 0), "a new date and time starts at 09:00");

        let f = date("2026-05-01T23:55", None, None, true);
        let (st, mut p) = (state(&f), Pickers::default());
        p.key(&f, &st, FormKey::Enter, TODAY);
        assert_eq!(p.key(&f, &st, FormKey::Enter, TODAY), Outcome::Used, "picking the day moves on to the hour");
        assert_eq!(p.calendars["f"].time_stage, Some(0));
        p.key(&f, &st, FormKey::Up, TODAY);
        assert_eq!(p.calendars["f"].hour, 0, "the hour wraps around 24");
        p.key(&f, &st, FormKey::Right, TODAY);
        assert_eq!(p.calendars["f"].time_stage, Some(1), "Right goes to the minute");
        p.key(&f, &st, FormKey::Up, TODAY);
        assert_eq!(p.calendars["f"].minute, 0, "the minute moves by 5 and wraps around 60");
        p.key(&f, &st, FormKey::Down, TODAY);
        assert_eq!(p.calendars["f"].minute, 55);
        assert_eq!(p.key(&f, &st, FormKey::Enter, TODAY), Outcome::Set(text("2026-05-01T00:55")));
        assert!(!p.is_open("f"));
    }

    #[test]
    fn space_opens_a_closed_calendar_and_backspace_clears_the_date() {
        let f = date("2026-02-02", None, None, false);
        let (st, mut p) = (state(&f), Pickers::default());
        assert_eq!(p.field_key(&f, &st, "backspace", None, TODAY), Some(text("")));
        assert_eq!(p.field_key(&f, &st, "space", None, TODAY), None);
        assert_eq!(p.calendars["f"].cursor.iso(), "2026-02-02");
        assert_eq!(p.field_key(&f, &st, "backspace", None, TODAY), None, "keys go to the open calendar");
    }

    #[test]
    fn enter_and_space_toggle_a_checkbox_and_enter_in_a_text_field_moves_on() {
        let f = field(FieldKind::Checkbox { label: "On".into() }, Some(FieldValue::Bool(true)));
        let (st, mut p) = (state(&f), Pickers::default());
        assert_eq!(p.key(&f, &st, FormKey::Enter, TODAY), Outcome::Set(FieldValue::Bool(false)));
        assert_eq!(p.field_key(&f, &st, "space", None, TODAY), Some(FieldValue::Bool(false)));
        let t = field(FieldKind::Text, None);
        assert_eq!(p.key(&t, &state(&t), FormKey::Enter, TODAY), Outcome::AdvanceOrSubmit);
        assert_eq!(p.key(&t, &state(&t), FormKey::Down, TODAY), Outcome::Ignored);
    }

    #[test]
    fn file_chips_move_between_the_ends_and_delete_removes_the_one_under_the_cursor() {
        let f = field(FieldKind::FilePicker { multiple: true, directories: false, files: true }, Some(list(&["/a", "/b", "/c"])));
        let (st, mut p) = (state(&f), Pickers::default());
        assert_eq!(p.key(&f, &st, FormKey::Enter, TODAY), Outcome::FileEnter);
        for _ in 0..5 {
            p.key(&f, &st, FormKey::Right, TODAY);
        }
        assert_eq!(p.cursor["f"], 2, "Right stops at the last chip");
        p.key(&f, &st, FormKey::Left, TODAY);
        assert_eq!(p.field_key(&f, &st, "delete", None, TODAY), Some(list(&["/a", "/c"])));
        let none = field(FieldKind::FilePicker { multiple: true, directories: false, files: true }, None);
        assert_eq!(p.field_key(&none, &state(&none), "delete", None, TODAY), None);
    }

    #[test]
    fn a_typed_path_must_exist_be_absolute_and_match_what_the_field_takes() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("notes.txt");
        std::fs::write(&file, "x").unwrap();
        let (d, f) = (dir.path().to_string_lossy().into_owned(), file.to_string_lossy().into_owned());

        assert_eq!(typed_path("notes.txt", None, true, true, true, &[]), Err("Use an absolute path".into()));
        assert_eq!(typed_path(&d, None, false, false, true, &[]), Err("That is a folder; this field takes files".into()));
        assert_eq!(typed_path(&f, None, false, true, false, &[]), Err("That is a file; this field takes folders".into()));
        assert_eq!(typed_path(&format!("{d}/missing"), None, false, true, true, &[]), Err("No such file or folder".into()));
        assert_eq!(typed_path("~/notes.txt", Some(dir.path()), false, false, true, &[]), Ok(vec![f.clone()]), "~/ expands to the home folder");
        assert_eq!(typed_path("~/notes.txt", None, false, false, true, &[]), Err("Use an absolute path".into()), "without a home ~/ stays relative");

        let before = vec!["/other".to_string()];
        assert_eq!(typed_path(&f, None, true, false, true, &before), Ok(vec!["/other".into(), f.clone()]), "a multiple field adds the path");
        assert_eq!(typed_path(&f, None, true, false, true, std::slice::from_ref(&f)), Ok(vec![f.clone()]), "without duplicates");
        assert_eq!(typed_path(&f, None, false, false, true, &before), Ok(vec![f.clone()]), "a single field replaces its path");
    }
}
