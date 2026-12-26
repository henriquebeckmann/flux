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
