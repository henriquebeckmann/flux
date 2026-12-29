use std::{
    path::Path,
    sync::Mutex,
    time::{SystemTime, UNIX_EPOCH},
};

use flux_api::Storage;

use crate::clipboard::{ClipEntry, ClipKind};
use crate::custom_commands::{CustomCommand, Output};
use crate::quicklinks::{Kind, Quicklink};
use rusqlite::{Connection, OptionalExtension, params};

/// Flux's SQLite database: command history and extension storage
/// (always isolated by extension name).
pub struct Db {
    conn: Mutex<Connection>,
}

fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// Microseconds, so two searches recorded within the same second still order correctly.
fn now_micros() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_micros() as i64).unwrap_or(0)
}

impl Db {
    pub fn open(path: &Path) -> anyhow::Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        Self::init(Connection::open(path)?)
    }

    pub fn open_in_memory() -> anyhow::Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> anyhow::Result<Self> {
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS history (
                 command_id TEXT PRIMARY KEY, count INTEGER NOT NULL, last_used INTEGER NOT NULL);
             CREATE TABLE IF NOT EXISTS calc_history (
                 expr TEXT PRIMARY KEY, result TEXT NOT NULL, used_at INTEGER NOT NULL);
             CREATE TABLE IF NOT EXISTS clipboard_history (
                 id INTEGER PRIMARY KEY AUTOINCREMENT, kind TEXT NOT NULL, content TEXT NOT NULL,
                 hash TEXT NOT NULL UNIQUE, info TEXT NOT NULL DEFAULT '', app TEXT NOT NULL DEFAULT '',
                 times INTEGER NOT NULL DEFAULT 1, first_at INTEGER NOT NULL, used_at INTEGER NOT NULL);
             CREATE TABLE IF NOT EXISTS quicklinks (
                 id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, url TEXT NOT NULL,
                 keyword TEXT NOT NULL DEFAULT '', kind TEXT NOT NULL DEFAULT 'link', created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL);
             CREATE TABLE IF NOT EXISTS settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS hidden_apps (app_id TEXT PRIMARY KEY);
             CREATE TABLE IF NOT EXISTS aliases (command_id TEXT PRIMARY KEY, alias TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS custom_commands (
                 id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, command TEXT NOT NULL,
                 args TEXT NOT NULL DEFAULT '', output TEXT NOT NULL DEFAULT 'show',
                 created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL);
             CREATE TABLE IF NOT EXISTS command_state (command_id TEXT PRIMARY KEY, enabled INTEGER NOT NULL);
             CREATE TABLE IF NOT EXISTS pins (
                 scope TEXT NOT NULL, key TEXT NOT NULL, pinned_at INTEGER NOT NULL, PRIMARY KEY (scope, key));
             CREATE TABLE IF NOT EXISTS kv (
                 ext TEXT NOT NULL, key TEXT NOT NULL, value TEXT NOT NULL, PRIMARY KEY (ext, key));
             CREATE TABLE IF NOT EXISTS prefs (
                 ext TEXT NOT NULL, name TEXT NOT NULL, value TEXT NOT NULL, PRIMARY KEY (ext, name));
             CREATE TABLE IF NOT EXISTS search_history (
                 query TEXT PRIMARY KEY, count INTEGER NOT NULL, last_used INTEGER NOT NULL);
             CREATE TABLE IF NOT EXISTS extension_state (
                 name TEXT PRIMARY KEY, enabled INTEGER NOT NULL DEFAULT 1, version TEXT,
                 installed_at INTEGER, source TEXT);
             CREATE TABLE IF NOT EXISTS cache (
                 ext TEXT NOT NULL, key TEXT NOT NULL, value TEXT NOT NULL, expires_at INTEGER NOT NULL,
                 PRIMARY KEY (ext, key));",
        )?;
        // quicklinks saved before they had a kind
        let _ = conn.execute("ALTER TABLE quicklinks ADD COLUMN kind TEXT NOT NULL DEFAULT 'link'", []);
        Ok(Self { conn: Mutex::new(conn) })
    }

    fn with<T>(&self, f: impl FnOnce(&Connection) -> rusqlite::Result<T>) -> Option<T> {
        let conn = self.conn.lock().ok()?;
        f(&conn).map_err(|e| log::error!("sqlite: {e}")).ok()
    }

    // ----------------------------------------------------- extension state

    pub fn set_extension_enabled(&self, name: &str, enabled: bool) {
        self.with(|c| {
            c.execute(
                "INSERT INTO extension_state (name, enabled) VALUES (?1, ?2)
                 ON CONFLICT(name) DO UPDATE SET enabled = ?2",
                params![name, enabled as i64],
            )
        });
    }

    pub fn extension_enabled(&self, name: &str) -> bool {
        self.with(|c| c.query_row("SELECT enabled FROM extension_state WHERE name = ?1", params![name], |r| r.get::<_, i64>(0)).optional())
            .flatten()
            .map(|v| v != 0)
            .unwrap_or(true)
    }

    pub fn disabled_extensions(&self) -> std::collections::HashSet<String> {
        self.with(|c| {
            let mut st = c.prepare("SELECT name FROM extension_state WHERE enabled = 0")?;
            let rows = st.query_map([], |r| r.get::<_, String>(0))?;
            rows.collect::<rusqlite::Result<_>>()
        })
        .unwrap_or_default()
    }

    pub fn record_install(&self, name: &str, version: &str, source: &str) {
        self.with(|c| {
            c.execute(
                "INSERT INTO extension_state (name, enabled, version, installed_at, source) VALUES (?1, 1, ?2, ?3, ?4)
                 ON CONFLICT(name) DO UPDATE SET version = ?2, installed_at = ?3, source = ?4",
                params![name, version, now(), source],
            )
        });
    }

    /// Forgets an extension's management row and, with `purge`, everything it stored.
    pub fn forget_extension(&self, name: &str, purge: bool) {
        self.with(|c| {
            c.execute("DELETE FROM extension_state WHERE name = ?1", params![name])?;
            if purge {
                for table in ["kv", "prefs", "cache"] {
                    c.execute(&format!("DELETE FROM {table} WHERE ext = ?1"), params![name])?;
                }
            }
            Ok(())
        });
    }

    pub fn record_use(&self, command_id: &str) {
        self.with(|c| {
            c.execute(
                "INSERT INTO history (command_id, count, last_used) VALUES (?1, 1, ?2)
                 ON CONFLICT(command_id) DO UPDATE SET count = count + 1, last_used = ?2",
                params![command_id, now()],
            )?;
            age_history(c)
        });
    }

    /// Remembers a calculation (the same expression moves to the top); keeps the latest
    /// [`CALC_HISTORY_LIMIT`].
    pub fn record_calc(&self, expr: &str, result: &str) {
        self.with(|c| {
            c.execute(
                "INSERT INTO calc_history (expr, result, used_at) VALUES (?1, ?2, ?3)
                 ON CONFLICT(expr) DO UPDATE SET result = ?2, used_at = ?3",
                params![expr, result, now_micros()],
            )?;
            c.execute(
                "DELETE FROM calc_history WHERE expr NOT IN
                 (SELECT expr FROM calc_history ORDER BY used_at DESC LIMIT ?1)",
                params![CALC_HISTORY_LIMIT as i64],
            )
        });
    }

    /// `(expression, result, used_at in microseconds)`, newest first.
    pub fn calc_history(&self, limit: usize) -> Vec<(String, String, i64)> {
        self.with(|c| {
            let mut st = c.prepare("SELECT expr, result, used_at FROM calc_history ORDER BY used_at DESC LIMIT ?1")?;
            st.query_map(params![limit as i64], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect()
        })
        .unwrap_or_default()
    }

    pub fn delete_calc(&self, expr: &str) {
        self.with(|c| c.execute("DELETE FROM calc_history WHERE expr = ?1", params![expr]));
    }

    pub fn clear_calc_history(&self) {
        self.with(|c| c.execute("DELETE FROM calc_history", []));
    }

    /// Remembers something copied. The same content (same hash) moves to the top and counts one more copy; the
    /// oldest entries past `limit` go. Returns the saved images that are no longer referenced.
    pub fn record_clip(&self, kind: ClipKind, content: &str, hash: &str, info: &str, app: &str, limit: usize) -> Vec<String> {
        let t = now_micros();
        self.with(|c| {
            c.execute(
                "INSERT INTO clipboard_history (kind, content, hash, info, app, first_at, used_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)
                 ON CONFLICT(hash) DO UPDATE SET times = times + 1, used_at = ?6, app = CASE WHEN ?5 = '' THEN app ELSE ?5 END",
                params![kind.as_str(), content, hash, info, app, t],
            )?;
            trim_clips(c, limit)
        })
        .unwrap_or_default()
    }

    /// Forgets the oldest entries past `limit` (the limit was lowered); returns the saved images to delete.
    pub fn trim_clips(&self, limit: usize) -> Vec<String> {
        self.with(|c| trim_clips(c, limit)).unwrap_or_default()
    }

    /// The clipboard history, newest first.
    pub fn clip_history(&self, limit: usize) -> Vec<ClipEntry> {
        self.with(|c| {
            let mut st = c.prepare("SELECT id, kind, content, hash, info, app, times, first_at, used_at FROM clipboard_history ORDER BY used_at DESC LIMIT ?1")?;
            st.query_map(params![limit as i64], |r| {
                let (kind, content): (String, String) = (r.get(1)?, r.get(2)?);
                // text saved before a kind existed (e-mail addresses) is told apart again now
                let kind = match ClipKind::parse(&kind) {
                    ClipKind::Text => crate::clipboard::classify("text", &content),
                    other => other,
                };
                Ok(ClipEntry { id: r.get(0)?, kind, content, hash: r.get(3)?, info: r.get(4)?, app: r.get(5)?, times: r.get(6)?, first_at: r.get(7)?, used_at: r.get(8)? })
            })?
            .collect()
        })
        .unwrap_or_default()
    }

    /// Removes one entry; returns its saved image, if it had one, so the caller can delete the file.
    pub fn delete_clip(&self, id: i64) -> Vec<String> {
        self.with(|c| {
            let gone = images_where(c, "id = ?1", params![id])?;
            c.execute("DELETE FROM clipboard_history WHERE id = ?1", params![id])?;
            Ok(gone)
        })
        .unwrap_or_default()
    }

    /// Empties the clipboard history; returns the saved images to delete.
    pub fn clear_clips(&self) -> Vec<String> {
        self.with(|c| {
            let gone = images_where(c, "1 = 1", [])?;
            c.execute("DELETE FROM clipboard_history", [])?;
            Ok(gone)
        })
        .unwrap_or_default()
    }

    /// The quicklinks, in the order they were created.
    pub fn quicklinks(&self) -> Vec<Quicklink> {
        self.with(|c| {
            let mut st = c.prepare("SELECT id, name, url, keyword, kind FROM quicklinks ORDER BY id")?;
            st.query_map([], |r| Ok(Quicklink { id: r.get(0)?, name: r.get(1)?, url: r.get(2)?, keyword: r.get(3)?, kind: Kind::parse(&r.get::<_, String>(4)?) }))?.collect()
        })
        .unwrap_or_default()
    }

    /// Creates a quicklink (`link.id` is ignored) or, with `id`, changes that one. Returns its id.
    pub fn save_quicklink(&self, id: Option<i64>, link: &Quicklink) -> Option<i64> {
        let t = now();
        self.with(|c| match id {
            Some(id) => {
                c.execute(
                    "UPDATE quicklinks SET name = ?2, url = ?3, keyword = ?4, kind = ?6, updated_at = ?5 WHERE id = ?1",
                    params![id, link.name, link.url, link.keyword, t, link.kind.as_str()],
                )?;
                Ok(id)
            }
            None => {
                c.execute(
                    "INSERT INTO quicklinks (name, url, keyword, kind, created_at, updated_at) VALUES (?1, ?2, ?3, ?5, ?4, ?4)",
                    params![link.name, link.url, link.keyword, t, link.kind.as_str()],
                )?;
                Ok(c.last_insert_rowid())
            }
        })
    }

    pub fn delete_quicklink(&self, id: i64) {
        self.with(|c| c.execute("DELETE FROM quicklinks WHERE id = ?1", params![id]));
    }

    pub fn custom_commands(&self) -> Vec<CustomCommand> {
        self.with(|c| {
            let mut st = c.prepare("SELECT id, name, command, args, output FROM custom_commands ORDER BY id")?;
            st.query_map([], |r| {
                let args: String = r.get(3)?;
                Ok(CustomCommand {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    command: r.get(2)?,
                    args: args.split('\n').filter(|a| !a.is_empty()).map(String::from).collect(),
                    output: Output::parse(&r.get::<_, String>(4)?),
                })
            })?
            .collect()
        })
        .unwrap_or_default()
    }

    /// Creates a custom command (`cmd.id` is ignored) or, with `id`, changes that one. Returns its id.
    pub fn save_custom_command(&self, id: Option<i64>, cmd: &CustomCommand) -> Option<i64> {
        let t = now();
        let args = cmd.args.join("\n");
        self.with(|c| match id {
            Some(id) => {
                c.execute(
                    "UPDATE custom_commands SET name = ?2, command = ?3, args = ?4, output = ?5, updated_at = ?6 WHERE id = ?1",
                    params![id, cmd.name, cmd.command, args, cmd.output.as_str(), t],
                )?;
                Ok(id)
            }
            None => {
                c.execute(
                    "INSERT INTO custom_commands (name, command, args, output, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?5)",
                    params![cmd.name, cmd.command, args, cmd.output.as_str(), t],
                )?;
                Ok(c.last_insert_rowid())
            }
        })
    }

    pub fn delete_custom_command(&self, id: i64) {
        self.with(|c| c.execute("DELETE FROM custom_commands WHERE id = ?1", params![id]));
    }

    /// A launcher setting (not an extension's storage).
    pub fn setting(&self, key: &str) -> Option<String> {
        self.with(|c| c.query_row("SELECT value FROM settings WHERE key = ?1", params![key], |r| r.get(0)).optional()).flatten()
    }

    pub fn set_setting(&self, key: &str, value: &str) {
        self.with(|c| c.execute("INSERT OR REPLACE INTO settings (key, value) VALUES (?1, ?2)", params![key, value]));
    }

    /// Forgets every use count and recent search (the ranking starts from scratch).
    pub fn clear_history(&self) {
        self.with(|c| {
            c.execute("DELETE FROM history", [])?;
            c.execute("DELETE FROM search_history", [])
        });
    }

    /// The pinned keys of a scope, in the order they were pinned.
    pub fn pins(&self, scope: &str) -> Vec<String> {
        self.with(|c| {
            let mut st = c.prepare("SELECT key FROM pins WHERE scope = ?1 ORDER BY pinned_at, rowid")?;
            st.query_map(params![scope], |r| r.get::<_, String>(0))?.collect::<rusqlite::Result<_>>()
        })
        .unwrap_or_default()
    }

    pub fn set_pinned(&self, scope: &str, key: &str, pinned: bool) {
        self.with(|c| {
            if pinned {
                c.execute("INSERT OR IGNORE INTO pins (scope, key, pinned_at) VALUES (?1, ?2, ?3)", params![scope, key, now_micros()])
            } else {
                c.execute("DELETE FROM pins WHERE scope = ?1 AND key = ?2", params![scope, key])
            }
        });
    }

    /// Moves a pinned key `delta` places in its scope's order (negative = earlier); stops at either end.
    pub fn move_pin(&self, scope: &str, key: &str, delta: isize) {
        self.with(|c| {
            let tx = c.unchecked_transaction()?;
            let rows: Vec<(String, i64)> = {
                let mut st = tx.prepare("SELECT key, pinned_at FROM pins WHERE scope = ?1 ORDER BY pinned_at, rowid")?;
                st.query_map(params![scope], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?
            };
            let Some(from) = rows.iter().position(|(k, _)| k == key) else { return Ok(()) };
            let to = from.saturating_add_signed(delta).min(rows.len() - 1);
            let mut keys: Vec<&str> = rows.iter().map(|(k, _)| k.as_str()).collect();
            let moved = keys.remove(from);
            keys.insert(to, moved);
            // renumber in the new order from the oldest stamp: pins made later still sort after these
            let base = rows.iter().map(|(_, t)| *t).min().unwrap_or(0);
            for (i, k) in keys.iter().enumerate() {
                tx.execute("UPDATE pins SET pinned_at = ?3 WHERE scope = ?1 AND key = ?2", params![scope, k, base + i as i64])?;
            }
            tx.commit()
        });
    }

    /// The aliases the user gave to commands and applications: command id → alias.
    pub fn aliases(&self) -> std::collections::HashMap<String, String> {
        self.with(|c| {
            let mut st = c.prepare("SELECT command_id, alias FROM aliases")?;
            st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?.collect::<rusqlite::Result<_>>()
        })
        .unwrap_or_default()
    }

    /// Gives a command an alias; an empty one removes it.
    pub fn set_alias(&self, command_id: &str, alias: &str) {
        self.with(|c| {
            if alias.is_empty() {
                c.execute("DELETE FROM aliases WHERE command_id = ?1", params![command_id])
            } else {
                c.execute("INSERT OR REPLACE INTO aliases (command_id, alias) VALUES (?1, ?2)", params![command_id, alias])
            }
        });
    }

    /// What the user chose for commands: `true` = enabled, `false` = disabled. Commands never touched are absent.
    pub fn command_overrides(&self) -> std::collections::HashMap<String, bool> {
        self.with(|c| {
            let mut st = c.prepare("SELECT command_id, enabled FROM command_state")?;
            let rows = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)? != 0)))?;
            rows.collect::<rusqlite::Result<_>>()
        })
        .unwrap_or_default()
    }

    pub fn set_command_enabled(&self, command_id: &str, enabled: bool) {
        self.with(|c| c.execute("INSERT OR REPLACE INTO command_state (command_id, enabled) VALUES (?1, ?2)", params![command_id, enabled as i64]));
    }

    pub fn hidden_apps(&self) -> std::collections::HashSet<String> {
        self.with(|c| {
            let mut st = c.prepare("SELECT app_id FROM hidden_apps")?;
            st.query_map([], |r| r.get::<_, String>(0))?.collect::<rusqlite::Result<_>>()
        })
        .unwrap_or_default()
    }

    pub fn set_app_hidden(&self, app_id: &str, hidden: bool) {
        self.with(|c| {
            if hidden {
                c.execute("INSERT OR IGNORE INTO hidden_apps (app_id) VALUES (?1)", params![app_id])
            } else {
                c.execute("DELETE FROM hidden_apps WHERE app_id = ?1", params![app_id])
            }
        });
    }

    pub fn record_search(&self, query: &str) {
        let q = query.trim();
        if q.is_empty() {
            return;
        }
        self.with(|c| {
            c.execute(
                "INSERT INTO search_history (query, count, last_used) VALUES (?1, 1, ?2)
                 ON CONFLICT(query) DO UPDATE SET count = count + 1, last_used = ?2",
                params![q, now_micros()],
            )
        });
    }

    /// Most recent searches first.
    pub fn recent_searches(&self, limit: usize) -> Vec<String> {
        self.with(|c| {
            let mut stmt = c.prepare("SELECT query FROM search_history ORDER BY last_used DESC, rowid DESC LIMIT ?1")?;
            stmt.query_map(params![limit as i64], |r| r.get(0))?.collect()
        })
        .unwrap_or_default()
    }

    /// `(command_id, count, last_used)`; the count turns fractional once the history has aged.
    pub fn history(&self) -> Vec<(String, f64, i64)> {
        self.with(|c| {
            let mut stmt = c.prepare("SELECT command_id, count, last_used FROM history")?;
            stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect()
        })
        .unwrap_or_default()
    }
}

/// How many calculations the calculator remembers.
pub const CALC_HISTORY_LIMIT: usize = 100;
/// How many clipboard entries are kept unless the user chose another number.
pub const CLIPBOARD_LIMIT: usize = 200;
/// The numbers Settings offers for it.
pub const CLIPBOARD_LIMITS: [usize; 5] = [50, 100, 200, 500, 1000];
/// What a custom limit may be.
pub const CLIPBOARD_LIMIT_RANGE: std::ops::RangeInclusive<usize> = 10..=10_000;

fn trim_clips(c: &Connection, limit: usize) -> rusqlite::Result<Vec<String>> {
    let keep = "id NOT IN (SELECT id FROM clipboard_history ORDER BY used_at DESC LIMIT ?1)";
    let gone = images_where(c, keep, params![limit as i64])?;
    c.execute(&format!("DELETE FROM clipboard_history WHERE {keep}"), params![limit as i64])?;
    Ok(gone)
}

/// The saved image files of the clipboard rows matching `cond`.
fn images_where(c: &Connection, cond: &str, p: impl rusqlite::Params) -> rusqlite::Result<Vec<String>> {
    let mut st = c.prepare(&format!("SELECT content FROM clipboard_history WHERE kind = 'image' AND {cond}"))?;
    st.query_map(p, |r| r.get(0))?.collect()
}

/// Total score above which the history is aged (zoxide's `_ZO_MAXAGE`).
const MAX_AGE: f64 = 10_000.0;

/// Like zoxide: when the scores add up to more than [`MAX_AGE`], every score shrinks by 10 % and
/// the entries that fall below 1 are forgotten, so the history never grows without bound.
fn age_history(c: &Connection) -> rusqlite::Result<usize> {
    let total: f64 = c.query_row("SELECT COALESCE(SUM(count), 0) FROM history", [], |r| r.get(0))?;
    if total <= MAX_AGE {
        return Ok(0);
    }
    c.execute("UPDATE history SET count = count * 0.9", [])?;
    c.execute("DELETE FROM history WHERE count < 1", [])
}

impl Storage for Db {
    fn local_get(&self, ext: &str, key: &str) -> Option<String> {
        self.with(|c| c.query_row("SELECT value FROM kv WHERE ext=?1 AND key=?2", params![ext, key], |r| r.get(0)).optional()).flatten()
    }
    fn local_set(&self, ext: &str, key: &str, json: &str) {
        self.with(|c| c.execute("INSERT OR REPLACE INTO kv (ext, key, value) VALUES (?1, ?2, ?3)", params![ext, key, json]));
    }
    fn local_remove(&self, ext: &str, key: &str) {
        self.with(|c| c.execute("DELETE FROM kv WHERE ext=?1 AND key=?2", params![ext, key]));
    }
    fn local_clear(&self, ext: &str) {
        self.with(|c| c.execute("DELETE FROM kv WHERE ext=?1", params![ext]));
    }

    fn pref_get(&self, ext: &str, name: &str) -> Option<String> {
        self.with(|c| c.query_row("SELECT value FROM prefs WHERE ext=?1 AND name=?2", params![ext, name], |r| r.get(0)).optional()).flatten()
    }
    fn pref_set(&self, ext: &str, name: &str, json: &str) {
        self.with(|c| c.execute("INSERT OR REPLACE INTO prefs (ext, name, value) VALUES (?1, ?2, ?3)", params![ext, name, json]));
    }

    fn cache_get(&self, ext: &str, key: &str) -> Option<String> {
        self.with(|c| {
            c.execute("DELETE FROM cache WHERE expires_at <= ?1", params![now()])?;
            c.query_row("SELECT value FROM cache WHERE ext=?1 AND key=?2", params![ext, key], |r| r.get(0)).optional()
        })
        .flatten()
    }
    fn cache_set(&self, ext: &str, key: &str, json: &str, ttl_secs: u64) {
        self.with(|c| c.execute("INSERT OR REPLACE INTO cache (ext, key, value, expires_at) VALUES (?1, ?2, ?3, ?4)", params![ext, key, json, now() + ttl_secs as i64]));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aliases_are_set_replaced_and_removed() {
        let db = Db::open_in_memory().unwrap();
        db.set_alias("app:firefox", "ff");
        db.set_alias("builtin:clipboard", "cb");
        db.set_alias("app:firefox", "fx");
        assert_eq!(db.aliases().get("app:firefox").map(String::as_str), Some("fx"));
        db.set_alias("app:firefox", "");
        assert_eq!(db.aliases().len(), 1);
    }

    #[test]
    fn storage_is_isolated_per_extension() {
        let db = Db::open_in_memory().unwrap();
        db.local_set("a", "k", "1");
        db.local_set("b", "k", "2");
        assert_eq!(db.local_get("a", "k").as_deref(), Some("1"));
        db.local_clear("a");
        assert_eq!(db.local_get("a", "k"), None);
        assert_eq!(db.local_get("b", "k").as_deref(), Some("2"));
    }

    #[test]
    fn quicklinks_are_created_changed_deleted_and_survive_a_reopen() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("flux.db");
        let link = |name: &str, kw: &str| Quicklink { id: 0, name: name.into(), url: format!("https://{name}.dev"), keyword: kw.into(), kind: Kind::Link };
        let (a, b) = {
            let db = Db::open(&path).unwrap();
            let a = db.save_quicklink(None, &link("a", "x")).unwrap();
            let b = db.save_quicklink(None, &link("b", "")).unwrap();
            db.save_quicklink(Some(a), &link("a2", "y"));
            (a, b)
        };
        let db = Db::open(&path).unwrap();
        let all = db.quicklinks();
        assert_eq!(all.iter().map(|l| (l.id, l.name.as_str(), l.keyword.as_str())).collect::<Vec<_>>(), [(a, "a2", "y"), (b, "b", "")]);
        db.delete_quicklink(a);
        assert_eq!(db.quicklinks().len(), 1);
        assert!(db.save_quicklink(None, &link("c", "")).unwrap() > b, "ids are not reused");
    }

    #[test]
    fn cache_expires() {
        let db = Db::open_in_memory().unwrap();
        db.cache_set("a", "k", "1", 100);
        assert_eq!(db.cache_get("a", "k").as_deref(), Some("1"));
        db.cache_set("a", "k", "1", 0);
        assert_eq!(db.cache_get("a", "k"), None);
    }

    #[test]
    fn preferences_persist_across_reopen_and_are_scoped_per_extension() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("flux.db");
        {
            let db = Db::open(&path).unwrap();
            db.pref_set("a", "theme", "\"dark\"");
            db.pref_set("b", "theme", "\"light\"");
            db.pref_set("a", "theme", "\"solar\""); // overwrite
        }
        let db = Db::open(&path).unwrap();
        assert_eq!(db.pref_get("a", "theme").as_deref(), Some("\"solar\""));
        assert_eq!(db.pref_get("b", "theme").as_deref(), Some("\"light\""));
        assert_eq!(db.pref_get("c", "theme"), None);
    }

    #[test]
    fn search_history_is_recent_first_deduplicated_and_ignores_blanks() {
        let db = Db::open_in_memory().unwrap();
        for q in ["foo", "bar", "  ", "foo", "baz"] {
            db.record_search(q);
        }
        assert_eq!(db.recent_searches(10), ["baz", "foo", "bar"]);
        assert_eq!(db.recent_searches(2), ["baz", "foo"]);
    }

    #[test]
    fn pins_keep_the_order_they_were_made_in_and_are_scoped() {
        let db = Db::open_in_memory().unwrap();
        db.set_pinned("a", "x", true);
        db.set_pinned("a", "y", true);
        db.set_pinned("b", "z", true);
        db.set_pinned("a", "x", true); // pinning twice changes nothing
        assert_eq!(db.pins("a"), ["x", "y"]);
        db.set_pinned("a", "x", false);
        assert_eq!(db.pins("a"), ["y"]);
        assert_eq!(db.pins("b"), ["z"]);
        assert!(db.pins("none").is_empty());
        db.set_pinned("a", "x", true);
        db.set_pinned("a", "w", true);
        assert_eq!(db.pins("a"), ["y", "x", "w"]);
        db.move_pin("a", "w", -1);
        assert_eq!(db.pins("a"), ["y", "w", "x"]);
        db.move_pin("a", "y", -1);
        assert_eq!(db.pins("a"), ["y", "w", "x"], "the first stays first");
        db.move_pin("a", "y", 5);
        assert_eq!(db.pins("a"), ["w", "x", "y"], "and moving past the end stops there");
        assert_eq!(db.pins("b"), ["z"], "other scopes are untouched");
        db.set_pinned("a", "v", true);
        assert_eq!(db.pins("a").last().map(String::as_str), Some("v"), "a new pin still goes last");
    }

    #[test]
    fn history_counts_uses() {
        let db = Db::open_in_memory().unwrap();
        db.record_use("x:y");
        db.record_use("x:y");
        assert_eq!(db.history()[0].1, 2.0);
    }

    #[test]
    fn history_ages_past_the_limit_and_forgets_the_rarely_used() {
        let db = Db::open_in_memory().unwrap();
        db.with(|c| c.execute("INSERT INTO history VALUES ('big', 10000, 0), ('tiny', 1, 0)", []));
        db.record_use("big"); // 10001 + 1 > MAX_AGE
        let h: std::collections::HashMap<_, _> = db.history().into_iter().map(|(id, n, _)| (id, n)).collect();
        assert!((h["big"] - 9000.9).abs() < 1e-6, "{h:?}");
        assert!(!h.contains_key("tiny"), "0.9 < 1 is dropped");
    }

    #[test]
    fn command_choices_persist() {
        let db = Db::open_in_memory().unwrap();
        db.set_command_enabled("t:a", true);
        db.set_command_enabled("t:b", false);
        db.set_command_enabled("t:a", false);
        let o = db.command_overrides();
        assert_eq!((o.get("t:a"), o.get("t:b"), o.get("t:c")), (Some(&false), Some(&false), None));
    }

    #[test]
    fn hidden_apps_persist() {
        let db = Db::open_in_memory().unwrap();
        db.set_app_hidden("a.desktop", true);
        db.set_app_hidden("b.desktop", true);
        db.set_app_hidden("a.desktop", false);
        assert_eq!(db.hidden_apps().into_iter().collect::<Vec<_>>(), ["b.desktop"]);
    }

    #[test]
    fn clearing_the_history_forgets_uses_and_searches() {
        let db = Db::open_in_memory().unwrap();
        db.record_use("a");
        db.record_search("vol");
        db.clear_history();
        assert!(db.history().is_empty());
        assert!(db.recent_searches(10).is_empty());
    }

    #[test]
    fn settings_round_trip() {
        let db = Db::open_in_memory().unwrap();
        assert_eq!(db.setting("history"), None);
        db.set_setting("history", "off");
        assert_eq!(db.setting("history").as_deref(), Some("off"));
    }

    #[test]
    fn calc_history_moves_repeats_to_the_top_and_is_capped() {
        let db = Db::open_in_memory().unwrap();
        db.record_calc("1+1", "2");
        db.record_calc("2+2", "4");
        db.record_calc("1+1", "2");
        let exprs: Vec<_> = db.calc_history(10).into_iter().map(|(e, ..)| e).collect();
        assert_eq!(exprs, ["1+1", "2+2"]);
        for i in 0..(CALC_HISTORY_LIMIT + 5) {
            db.record_calc(&format!("{i}+1"), "x");
        }
        let all = db.calc_history(1000);
        assert_eq!(all.len(), CALC_HISTORY_LIMIT);
        assert_eq!(all[0].0, format!("{}+1", CALC_HISTORY_LIMIT + 4));
        db.delete_calc(&all[0].0);
        assert_eq!(db.calc_history(1000).len(), CALC_HISTORY_LIMIT - 1);
        db.clear_calc_history();
        assert!(db.calc_history(10).is_empty());
    }

    #[test]
    fn clipboard_history_counts_repeats_moves_them_up_and_forgets_the_oldest() {
        let db = Db::open_in_memory().unwrap();
        db.record_clip(ClipKind::Text, "a", "ha", "", "firefox", CLIPBOARD_LIMIT);
        db.record_clip(ClipKind::Image, "/c/b.png", "hb", "2\u{d7}2", "", CLIPBOARD_LIMIT);
        db.record_clip(ClipKind::Text, "a", "ha", "", "", CLIPBOARD_LIMIT);
        let all = db.clip_history(10);
        assert_eq!(all.iter().map(|e| e.content.as_str()).collect::<Vec<_>>(), ["a", "/c/b.png"]);
        assert_eq!((all[0].times, all[0].app.as_str()), (2, "firefox"), "an unknown app keeps the known one");
        assert!(all[0].first_at <= all[0].used_at && all[1].times == 1);
        db.record_clip(ClipKind::Text, "me@example.com", "he", "", "", CLIPBOARD_LIMIT); // saved as text before e-mail existed
        assert_eq!(db.clip_history(1)[0].kind, ClipKind::Email, "old text rows are classified again on read");
        db.delete_clip(db.clip_history(1)[0].id);
        assert_eq!(db.delete_clip(all[1].id), ["/c/b.png"], "the image to delete comes back");
        assert_eq!(db.clip_history(10).len(), 1);

        db.record_clip(ClipKind::Image, "/c/old.png", "hold", "", "", CLIPBOARD_LIMIT);
        let mut evicted = vec![];
        for i in 0..CLIPBOARD_LIMIT {
            evicted.extend(db.record_clip(ClipKind::Text, &format!("t{i}"), &format!("h{i}"), "", "", CLIPBOARD_LIMIT));
        }
        assert_eq!(db.clip_history(1000).len(), CLIPBOARD_LIMIT);
        assert_eq!(evicted, ["/c/old.png"], "the oldest image went and is reported");
        db.record_clip(ClipKind::Image, "/c/new.png", "hnew", "", "", CLIPBOARD_LIMIT);
        assert_eq!(db.trim_clips(CLIPBOARD_LIMIT - 1), Vec::<String>::new(), "the oldest of the rest is text");
        assert_eq!(db.clip_history(1000).len(), CLIPBOARD_LIMIT - 1);
        assert_eq!(db.clear_clips(), ["/c/new.png"]);
        assert!(db.clip_history(10).is_empty());
    }
}
