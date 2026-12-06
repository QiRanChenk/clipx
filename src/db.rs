use std::collections::HashSet;
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result};
use rusqlite::{Connection, OptionalExtension, params, params_from_iter, types::Value};
use serde::{Deserialize, Serialize};

use crate::model::*;

pub struct Db {
    conn: Connection,
    pub dir: PathBuf,
}

const SCHEMA: &str = r#"
PRAGMA journal_mode = WAL;
PRAGMA synchronous = NORMAL;
PRAGMA foreign_keys = OFF;

CREATE TABLE IF NOT EXISTS apps(
  id INTEGER PRIMARY KEY,
  key TEXT NOT NULL UNIQUE,
  name TEXT NOT NULL,
  path TEXT NOT NULL DEFAULT '',
  icon TEXT
);

CREATE TABLE IF NOT EXISTS entries(
  id INTEGER PRIMARY KEY,
  kind INTEGER NOT NULL,
  hash TEXT NOT NULL UNIQUE,
  text TEXT NOT NULL DEFAULT '',
  html TEXT,
  rtf TEXT,
  image TEXT,
  thumb TEXT,
  width INTEGER NOT NULL DEFAULT 0,
  height INTEGER NOT NULL DEFAULT 0,
  size INTEGER NOT NULL DEFAULT 0,
  chars INTEGER NOT NULL DEFAULT 0,
  lines INTEGER NOT NULL DEFAULT 0,
  app_id INTEGER,
  created INTEGER NOT NULL,
  updated INTEGER NOT NULL,
  paste_count INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS entries_updated ON entries(updated DESC);
CREATE INDEX IF NOT EXISTS entries_app ON entries(app_id);

CREATE VIRTUAL TABLE IF NOT EXISTS entries_fts USING fts5(text, content='', contentless_delete=1, tokenize='trigram');
CREATE TRIGGER IF NOT EXISTS entries_ai AFTER INSERT ON entries BEGIN
  INSERT INTO entries_fts(rowid, text) VALUES (new.id, substr(new.text, 1, 20000));
END;
CREATE TRIGGER IF NOT EXISTS entries_ad AFTER DELETE ON entries BEGIN
  DELETE FROM entries_fts WHERE rowid = old.id;
END;

CREATE TABLE IF NOT EXISTS groups(
  id INTEGER PRIMARY KEY,
  name TEXT NOT NULL,
  color INTEGER NOT NULL DEFAULT 0,
  sort INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS favorites(
  id INTEGER PRIMARY KEY,
  kind INTEGER NOT NULL,
  hash TEXT NOT NULL,
  title TEXT,
  text TEXT NOT NULL DEFAULT '',
  html TEXT,
  rtf TEXT,
  image TEXT,
  thumb TEXT,
  width INTEGER NOT NULL DEFAULT 0,
  height INTEGER NOT NULL DEFAULT 0,
  size INTEGER NOT NULL DEFAULT 0,
  chars INTEGER NOT NULL DEFAULT 0,
  lines INTEGER NOT NULL DEFAULT 0,
  app_id INTEGER,
  group_id INTEGER,
  tags TEXT NOT NULL DEFAULT '',
  sort REAL NOT NULL DEFAULT 0,
  created INTEGER NOT NULL,
  paste_count INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS favorites_hash ON favorites(hash);

CREATE VIRTUAL TABLE IF NOT EXISTS favorites_fts USING fts5(body, content='', contentless_delete=1, tokenize='trigram');
CREATE TRIGGER IF NOT EXISTS favorites_ai AFTER INSERT ON favorites BEGIN
  INSERT INTO favorites_fts(rowid, body) VALUES (new.id, coalesce(new.title,'') || ' ' || new.tags || ' ' || substr(new.text, 1, 20000));
END;
CREATE TRIGGER IF NOT EXISTS favorites_ad AFTER DELETE ON favorites BEGIN
  DELETE FROM favorites_fts WHERE rowid = old.id;
END;
CREATE TRIGGER IF NOT EXISTS favorites_au AFTER UPDATE OF title, tags, text ON favorites BEGIN
  DELETE FROM favorites_fts WHERE rowid = old.id;
  INSERT INTO favorites_fts(rowid, body) VALUES (new.id, coalesce(new.title,'') || ' ' || new.tags || ' ' || substr(new.text, 1, 20000));
END;
"#;

pub fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

fn escape_like(s: &str) -> String {
    s.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_")
}

fn fts_phrase(s: &str) -> String {
    format!("\"{}\"", s.replace('"', "\"\""))
}

/// Collapse a text to one display line and, when searching, center on the first hit.
pub fn snippet(text: &str, terms: &[String], max: usize) -> String {
    let mut out = String::with_capacity(max.min(text.len()));
    let mut last_space = false;
    for ch in text.chars() {
        let c = if ch.is_whitespace() { ' ' } else { ch };
        if c == ' ' {
            if last_space || out.is_empty() {
                continue;
            }
            last_space = true;
        } else {
            last_space = false;
        }
        out.push(c);
        if out.len() > max * 4 {
            break;
        }
    }
    let flat = out.trim_end().to_string();
    if let Some(t) = terms.first().filter(|_| flat.contains(' ')) {
        let lower = flat.to_lowercase();
        if let Some(pos) = lower.find(&t.to_lowercase()) {
            let char_pos = lower[..pos].chars().count();
            if char_pos > 24 {
                let start = char_pos - 12;
                let s: String = flat.chars().skip(start).take(max).collect();
                return format!("…{s}");
            }
        }
    }
    flat.chars().take(max).collect()
}

#[derive(Serialize, Deserialize)]
struct ExportApp {
    key: String,
    name: String,
    path: String,
}

#[derive(Serialize, Deserialize)]
struct ExportItem {
    kind: i64,
    hash: String,
    title: Option<String>,
    text: String,
    html: Option<String>,
    rtf: Option<String>,
    image: Option<String>,
    thumb: Option<String>,
    width: i64,
    height: i64,
    size: i64,
    app: Option<String>,
    group: Option<String>,
    tags: String,
    created: i64,
    updated: i64,
    paste_count: i64,
}

#[derive(Serialize, Deserialize)]
struct ExportFile {
    version: u32,
    apps: Vec<ExportApp>,
    groups: Vec<(String, i64)>,
    entries: Vec<ExportItem>,
    favorites: Vec<ExportItem>,
}

pub struct ImportStats {
    pub entries: usize,
    pub favorites: usize,
}

impl Db {
    pub fn open(dir: &Path) -> Result<Self> {
        std::fs::create_dir_all(dir.join("images"))?;
        std::fs::create_dir_all(dir.join("thumbs"))?;
        std::fs::create_dir_all(dir.join("icons"))?;
        let conn = Connection::open(dir.join("clipx.db")).context("open database")?;
        conn.execute_batch(SCHEMA).context("create schema")?;
        Ok(Self { conn, dir: dir.to_path_buf() })
    }

    pub fn images_dir(&self) -> PathBuf {
        self.dir.join("images")
    }
    pub fn thumbs_dir(&self) -> PathBuf {
        self.dir.join("thumbs")
    }
    pub fn icons_dir(&self) -> PathBuf {
        self.dir.join("icons")
    }

    // ---------- apps ----------

    pub fn upsert_app(&self, app: &CapturedApp) -> Result<i64> {
        let existing: Option<(i64, Option<String>)> = self
            .conn
            .query_row("SELECT id, icon FROM apps WHERE key = ?1", [&app.key], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?;
        if let Some((id, icon)) = existing {
            let icon = app.icon.clone().or(icon);
            self.conn.execute(
                "UPDATE apps SET name = ?1, path = ?2, icon = ?3 WHERE id = ?4",
                params![app.name, app.path, icon, id],
            )?;
            Ok(id)
        } else {
            self.conn.execute(
                "INSERT INTO apps(key, name, path, icon) VALUES (?1, ?2, ?3, ?4)",
                params![app.key, app.name, app.path, app.icon],
            )?;
            Ok(self.conn.last_insert_rowid())
        }
    }

    pub fn app_has_icon(&self, key: &str) -> bool {
        self.conn
            .query_row("SELECT icon FROM apps WHERE key = ?1", [key], |r| r.get::<_, Option<String>>(0))
            .optional()
            .ok()
            .flatten()
            .flatten()
            .map(|i| self.icons_dir().join(i).exists())
            .unwrap_or(false)
    }

    /// All apps, with how many history entries each produced (for the filter menu).
    pub fn apps(&self) -> Result<Vec<AppInfo>> {
        let mut st = self.conn.prepare(
            "SELECT a.id, a.key, a.name, a.icon, (SELECT count(*) FROM entries e WHERE e.app_id = a.id) AS c
             FROM apps a ORDER BY c DESC, a.name",
        )?;
        let rows = st.query_map([], |r| {
            Ok(AppInfo { id: r.get(0)?, key: r.get(1)?, name: r.get(2)?, icon: r.get(3)?, count: r.get(4)? })
        })?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    // ---------- capture ----------

    /// Insert a new capture, or bump the existing entry with the same hash.
    pub fn insert_capture(&self, c: &Capture) -> Result<i64> {
        let app_id = match &c.app {
            Some(a) => Some(self.upsert_app(a)?),
            None => None,
        };
        let now = now_ms();
        let existing: Option<i64> =
            self.conn.query_row("SELECT id FROM entries WHERE hash = ?1", [&c.hash], |r| r.get(0)).optional()?;
        if let Some(id) = existing {
            self.conn.execute(
                "UPDATE entries SET updated = ?1, app_id = coalesce(?2, app_id) WHERE id = ?3",
                params![now, app_id, id],
            )?;
            return Ok(id);
        }
        self.conn.execute(
            "INSERT INTO entries(kind, hash, text, html, rtf, image, thumb, width, height, size, chars, lines, app_id, created, updated)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?14)",
            params![
                c.kind as i64,
                c.hash,
                c.text,
                c.html,
                c.rtf,
                c.image,
                c.thumb,
                c.width,
                c.height,
                c.size,
                c.text.chars().count() as i64,
                count_lines(&c.text),
                app_id,
                now
            ],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn content_hash_exists(&self, hash: &str) -> bool {
        let n: i64 = self
            .conn
            .query_row(
                "SELECT (SELECT count(*) FROM entries WHERE hash = ?1) + (SELECT count(*) FROM favorites WHERE hash = ?1)",
                [hash],
                |r| r.get(0),
            )
            .unwrap_or(0);
        n > 0
    }

    pub fn recent_previews(&self, n: usize) -> Vec<(i64, Kind, String)> {
        let Ok(mut st) = self.conn.prepare(
            "SELECT id, kind, substr(text, 1, 200), width, height FROM entries ORDER BY updated DESC LIMIT ?1",
        ) else {
            return vec![];
        };
        st.query_map([n as i64], |r| {
            let kind = Kind::from_i64(r.get(1)?);
            let text: String = r.get(2)?;
            let label = if kind == Kind::Image {
                format!("{} {}×{}", crate::tr!("图片", "Image"), r.get::<_, i64>(3)?, r.get::<_, i64>(4)?)
            } else {
                snippet(&text, &[], 34)
            };
            Ok((r.get(0)?, kind, label))
        })
        .map(|it| it.filter_map(|r| r.ok()).collect())
        .unwrap_or_default()
    }

    // ---------- query ----------

    pub fn query(&self, q: &Query) -> Result<Vec<Row>> {
        let terms: Vec<String> = q.text.split_whitespace().map(|s| s.to_string()).collect();
        let searching = !terms.is_empty();
        let mut sql = String::new();
        let mut args: Vec<Value> = Vec::new();
        let preview_len = if searching { 4000 } else { 400 };
        if q.fav {
            sql.push_str(&format!(
                "SELECT f.id, f.kind, f.hash, f.title, substr(f.text, 1, {preview_len}), f.app_id, f.created, f.size, f.chars, f.lines,
                        f.width, f.height, f.thumb, f.image, 1, f.tags, f.group_id, f.paste_count
                 FROM favorites f WHERE 1=1"
            ));
        } else {
            sql.push_str(&format!(
                "SELECT e.id, e.kind, e.hash, NULL, substr(e.text, 1, {preview_len}), e.app_id, e.updated, e.size, e.chars, e.lines,
                        e.width, e.height, e.thumb, e.image,
                        EXISTS(SELECT 1 FROM favorites f WHERE f.hash = e.hash), '', NULL, e.paste_count
                 FROM entries e WHERE 1=1"
            ));
        }
        let alias = if q.fav { "f" } else { "e" };
        if let Some(id) = q.id {
            sql.push_str(&format!(" AND {alias}.id = ?"));
            args.push(Value::Integer(id));
        }
        let kinds = q.types.kinds();
        if !kinds.is_empty() {
            sql.push_str(&format!(
                " AND {alias}.kind IN ({})",
                kinds.iter().map(|k| k.to_string()).collect::<Vec<_>>().join(",")
            ));
        }
        if !q.apps.is_empty() {
            sql.push_str(&format!(
                " AND {alias}.app_id IN ({})",
                q.apps.iter().map(|k| k.to_string()).collect::<Vec<_>>().join(",")
            ));
        }
        if q.fav {
            match q.group {
                GroupSel::All => {}
                GroupSel::Ungrouped => sql.push_str(" AND f.group_id IS NULL"),
                GroupSel::Id(g) => {
                    sql.push_str(" AND f.group_id = ?");
                    args.push(Value::Integer(g));
                }
            }
        }
        let fts_terms: Vec<&String> = terms.iter().filter(|t| t.chars().count() >= 3).collect();
        if !fts_terms.is_empty() {
            let expr = fts_terms.iter().map(|t| fts_phrase(t)).collect::<Vec<_>>().join(" AND ");
            if q.fav {
                sql.push_str(" AND f.id IN (SELECT rowid FROM favorites_fts WHERE favorites_fts MATCH ?)");
            } else {
                sql.push_str(" AND e.id IN (SELECT rowid FROM entries_fts WHERE entries_fts MATCH ?)");
            }
            args.push(Value::Text(expr));
        }
        for t in terms.iter().filter(|t| t.chars().count() < 3) {
            if q.fav {
                sql.push_str(
                    " AND (f.text LIKE ? ESCAPE '\\' OR coalesce(f.title,'') LIKE ? ESCAPE '\\' OR f.tags LIKE ? ESCAPE '\\')",
                );
                let p = format!("%{}%", escape_like(t));
                args.push(Value::Text(p.clone()));
                args.push(Value::Text(p.clone()));
                args.push(Value::Text(p));
            } else {
                sql.push_str(" AND e.text LIKE ? ESCAPE '\\'");
                args.push(Value::Text(format!("%{}%", escape_like(t))));
            }
        }
        if q.fav {
            sql.push_str(" ORDER BY f.sort ASC, f.id DESC LIMIT 5000");
        } else {
            sql.push_str(" ORDER BY e.updated DESC LIMIT 5000");
        }
        let mut st = self.conn.prepare(&sql)?;
        let fav = q.fav;
        let rows = st.query_map(params_from_iter(args.iter()), |r| {
            let kind = Kind::from_i64(r.get(1)?);
            let text: String = r.get(4)?;
            let tags: String = r.get(15)?;
            Ok(Row {
                id: r.get(0)?,
                fav,
                kind,
                hash: r.get(2)?,
                title: r.get::<_, Option<String>>(3)?.filter(|t| !t.trim().is_empty()),
                preview: snippet(&text, &terms, 160),
                app_id: r.get(5)?,
                ts: r.get(6)?,
                size: r.get(7)?,
                chars: r.get(8)?,
                lines: r.get(9)?,
                width: r.get(10)?,
                height: r.get(11)?,
                thumb: r.get(12)?,
                image: r.get(13)?,
                starred: r.get::<_, i64>(14)? != 0,
                tags: tags.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect(),
                group_id: r.get(16)?,
                paste_count: r.get(17)?,
            })
        })?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    pub fn row(&self, id: i64, fav: bool) -> Option<Row> {
        self.query(&Query { id: Some(id), fav, ..Default::default() }).ok()?.into_iter().next()
    }

    pub fn content(&self, id: i64, fav: bool) -> Result<Content> {
        let table = if fav { "favorites" } else { "entries" };
        Ok(self.conn.query_row(
            &format!("SELECT text, html, rtf, image FROM {table} WHERE id = ?1"),
            [id],
            |r| Ok(Content { text: r.get(0)?, html: r.get(1)?, rtf: r.get(2)?, image: r.get(3)? }),
        )?)
    }

    pub fn mark_pasted(&self, id: i64, fav: bool, move_to_top: bool) -> Result<()> {
        if fav {
            self.conn.execute("UPDATE favorites SET paste_count = paste_count + 1 WHERE id = ?1", [id])?;
            if move_to_top {
                self.conn.execute(
                    "UPDATE entries SET updated = ?1 WHERE hash = (SELECT hash FROM favorites WHERE id = ?2)",
                    params![now_ms(), id],
                )?;
            }
        } else if move_to_top {
            self.conn.execute(
                "UPDATE entries SET paste_count = paste_count + 1, updated = ?1 WHERE id = ?2",
                params![now_ms(), id],
            )?;
        } else {
            self.conn.execute("UPDATE entries SET paste_count = paste_count + 1 WHERE id = ?1", [id])?;
        }
        Ok(())
    }

    // ---------- deletion & retention ----------

    fn referenced_files(&self) -> Result<HashSet<String>> {
        let mut set = HashSet::new();
        for table in ["entries", "favorites"] {
            let mut st = self.conn.prepare(&format!(
                "SELECT image, thumb FROM {table} WHERE image IS NOT NULL OR thumb IS NOT NULL"
            ))?;
            let rows = st.query_map([], |r| Ok((r.get::<_, Option<String>>(0)?, r.get::<_, Option<String>>(1)?)))?;
            for (a, b) in rows.flatten() {
                set.extend(a);
                set.extend(b);
            }
        }
        Ok(set)
    }

    fn delete_where(&self, table: &str, cond: &str, args: &[Value]) -> Result<usize> {
        let mut st =
            self.conn.prepare(&format!("SELECT image, thumb FROM {table} WHERE {cond}"))?;
        let files: Vec<(Option<String>, Option<String>)> = st
            .query_map(params_from_iter(args.iter()), |r| Ok((r.get(0)?, r.get(1)?)))?
            .filter_map(|r| r.ok())
            .collect();
        let n = self.conn.execute(&format!("DELETE FROM {table} WHERE {cond}"), params_from_iter(args.iter()))?;
        if files.iter().any(|(a, b)| a.is_some() || b.is_some()) {
            let keep = self.referenced_files()?;
            for (img, th) in files {
                if let Some(i) = img.filter(|i| !keep.contains(i)) {
                    let _ = std::fs::remove_file(self.images_dir().join(i));
                }
                if let Some(t) = th.filter(|t| !keep.contains(t)) {
                    let _ = std::fs::remove_file(self.thumbs_dir().join(t));
                }
            }
        }
        Ok(n)
    }

    pub fn delete(&self, ids: &[i64], fav: bool) -> Result<usize> {
        if ids.is_empty() {
            return Ok(0);
        }
        let table = if fav { "favorites" } else { "entries" };
        let list = ids.iter().map(|i| i.to_string()).collect::<Vec<_>>().join(",");
        self.delete_where(table, &format!("id IN ({list})"), &[])
    }

    pub fn clear_history(&self) -> Result<usize> {
        self.delete_where("entries", "1=1", &[])
    }

    pub fn enforce_retention(&self, max_items: u32, max_days: u32) -> Result<usize> {
        let mut n = 0;
        if max_days > 0 {
            let cutoff = now_ms() - max_days as i64 * 86_400_000;
            n += self.delete_where("entries", "updated < ?", &[Value::Integer(cutoff)])?;
        }
        if max_items > 0 {
            n += self.delete_where(
                "entries",
                "id IN (SELECT id FROM entries ORDER BY updated DESC LIMIT -1 OFFSET ?)",
                &[Value::Integer(max_items as i64)],
            )?;
        }
        Ok(n)
    }

    pub fn history_count(&self) -> i64 {
        self.conn.query_row("SELECT count(*) FROM entries", [], |r| r.get(0)).unwrap_or(0)
    }

    pub fn favorites_count(&self) -> i64 {
        self.conn.query_row("SELECT count(*) FROM favorites", [], |r| r.get(0)).unwrap_or(0)
    }

    pub fn text_bytes(&self) -> i64 {
        self.conn
            .query_row(
                "SELECT coalesce(sum(length(text) + coalesce(length(html),0) + coalesce(length(rtf),0)),0) FROM entries",
                [],
                |r| r.get(0),
            )
            .unwrap_or(0)
    }

    // ---------- favorites ----------

    pub fn favorite_for_hash(&self, hash: &str) -> Option<i64> {
        self.conn.query_row("SELECT id FROM favorites WHERE hash = ?1", [hash], |r| r.get(0)).optional().ok().flatten()
    }

    pub fn add_favorite(&self, entry_id: i64, group: Option<i64>) -> Result<i64> {
        let hash: String = self.conn.query_row("SELECT hash FROM entries WHERE id = ?1", [entry_id], |r| r.get(0))?;
        if let Some(id) = self.favorite_for_hash(&hash) {
            return Ok(id);
        }
        let min_sort: f64 =
            self.conn.query_row("SELECT coalesce(min(sort), 0) FROM favorites", [], |r| r.get(0)).unwrap_or(0.0);
        self.conn.execute(
            "INSERT INTO favorites(kind, hash, title, text, html, rtf, image, thumb, width, height, size, chars, lines, app_id, group_id, tags, sort, created)
             SELECT kind, hash, NULL, text, html, rtf, image, thumb, width, height, size, chars, lines, app_id, ?2, '', ?3, ?4
             FROM entries WHERE id = ?1",
            params![entry_id, group, min_sort - 1.0, now_ms()],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    /// Toggle the star for a history row. Returns the favorite id when it was added.
    pub fn toggle_favorite_for_entry(&self, entry_id: i64) -> Result<Option<i64>> {
        let hash: String = self.conn.query_row("SELECT hash FROM entries WHERE id = ?1", [entry_id], |r| r.get(0))?;
        if let Some(id) = self.favorite_for_hash(&hash) {
            self.delete(&[id], true)?;
            Ok(None)
        } else {
            Ok(Some(self.add_favorite(entry_id, None)?))
        }
    }

    pub fn favorite_editable(&self, id: i64) -> Result<(Option<String>, String, Option<i64>, String, Kind)> {
        Ok(self.conn.query_row(
            "SELECT title, text, group_id, tags, kind FROM favorites WHERE id = ?1",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, Kind::from_i64(r.get(4)?))),
        )?)
    }

    pub fn update_favorite(
        &self,
        id: i64,
        title: &str,
        text: Option<&str>,
        group: Option<i64>,
        tags: &[String],
    ) -> Result<()> {
        let title = title.trim();
        let title = if title.is_empty() { None } else { Some(title) };
        let tags = tags.join(",");
        if let Some(text) = text {
            let old: String = self.conn.query_row("SELECT text FROM favorites WHERE id = ?1", [id], |r| r.get(0))?;
            if old != text {
                // Edited text becomes the favorite's own version: drop rich formats that no longer match.
                let kind = if looks_like_link(text) {
                    Kind::Link
                } else if looks_like_code(text) {
                    Kind::Code
                } else {
                    Kind::Text
                };
                self.conn.execute(
                    "UPDATE favorites SET text = ?1, html = NULL, rtf = NULL, kind = ?2, chars = ?3, lines = ?4, size = ?5 WHERE id = ?6",
                    params![text, kind as i64, text.chars().count() as i64, count_lines(text), text.len() as i64, id],
                )?;
            }
        }
        self.conn.execute(
            "UPDATE favorites SET title = ?1, group_id = ?2, tags = ?3 WHERE id = ?4",
            params![title, group, tags, id],
        )?;
        Ok(())
    }

    pub fn set_favorite_group(&self, ids: &[i64], group: Option<i64>) -> Result<()> {
        for id in ids {
            self.conn.execute("UPDATE favorites SET group_id = ?1 WHERE id = ?2", params![group, id])?;
        }
        Ok(())
    }

    /// Move `id` to sit right before `before` (or to the end), then renumber.
    pub fn move_favorite(&self, id: i64, before: Option<i64>) -> Result<()> {
        let mut st = self.conn.prepare("SELECT id FROM favorites ORDER BY sort ASC, id DESC")?;
        let mut ids: Vec<i64> = st.query_map([], |r| r.get(0))?.filter_map(|r| r.ok()).collect();
        ids.retain(|&x| x != id);
        let pos = before.and_then(|b| ids.iter().position(|&x| x == b)).unwrap_or(ids.len());
        ids.insert(pos, id);
        let tx = self.conn.unchecked_transaction()?;
        for (i, fid) in ids.iter().enumerate() {
            tx.execute("UPDATE favorites SET sort = ?1 WHERE id = ?2", params![i as f64, fid])?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn all_tags(&self) -> Vec<String> {
        let mut set = std::collections::BTreeSet::new();
        if let Ok(mut st) = self.conn.prepare("SELECT tags FROM favorites WHERE tags != ''") {
            if let Ok(rows) = st.query_map([], |r| r.get::<_, String>(0)) {
                for t in rows.flatten() {
                    for s in t.split(',') {
                        let s = s.trim();
                        if !s.is_empty() {
                            set.insert(s.to_string());
                        }
                    }
                }
            }
        }
        set.into_iter().collect()
    }

    // ---------- groups ----------

    pub fn groups(&self) -> Result<Vec<Group>> {
        let mut st = self.conn.prepare(
            "SELECT g.id, g.name, g.color, (SELECT count(*) FROM favorites f WHERE f.group_id = g.id)
             FROM groups g ORDER BY g.sort, g.id",
        )?;
        let rows = st.query_map([], |r| Ok(Group { id: r.get(0)?, name: r.get(1)?, color: r.get(2)?, count: r.get(3)? }))?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    pub fn create_group(&self, name: &str) -> Result<i64> {
        let (sort, n): (i64, i64) =
            self.conn.query_row("SELECT coalesce(max(sort), 0) + 1, count(*) FROM groups", [], |r| Ok((r.get(0)?, r.get(1)?)))?;
        self.conn.execute(
            "INSERT INTO groups(name, color, sort) VALUES (?1, ?2, ?3)",
            params![name.trim(), n % crate::theme::GROUP_COLORS as i64, sort],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn rename_group(&self, id: i64, name: &str) -> Result<()> {
        self.conn.execute("UPDATE groups SET name = ?1 WHERE id = ?2", params![name.trim(), id])?;
        Ok(())
    }

    pub fn set_group_color(&self, id: i64, color: i64) -> Result<()> {
        self.conn.execute("UPDATE groups SET color = ?1 WHERE id = ?2", params![color, id])?;
        Ok(())
    }

    pub fn delete_group(&self, id: i64) -> Result<()> {
        self.conn.execute("UPDATE favorites SET group_id = NULL WHERE group_id = ?1", [id])?;
        self.conn.execute("DELETE FROM groups WHERE id = ?1", [id])?;
        Ok(())
    }

    /// Shift a group one step left (-1) or right (+1).
    pub fn shift_group(&self, id: i64, dir: i32) -> Result<()> {
        let groups = self.groups()?;
        let Some(pos) = groups.iter().position(|g| g.id == id) else { return Ok(()) };
        let target = pos as i32 + dir;
        if target < 0 || target as usize >= groups.len() {
            return Ok(());
        }
        let mut ids: Vec<i64> = groups.iter().map(|g| g.id).collect();
        ids.swap(pos, target as usize);
        for (i, gid) in ids.iter().enumerate() {
            self.conn.execute("UPDATE groups SET sort = ?1 WHERE id = ?2", params![i as i64, gid])?;
        }
        Ok(())
    }

    // ---------- export / import ----------

    fn export_items(&self, fav: bool) -> Result<Vec<ExportItem>> {
        let sql = if fav {
            "SELECT f.kind, f.hash, f.title, f.text, f.html, f.rtf, f.image, f.thumb, f.width, f.height, f.size,
                    a.key, g.name, f.tags, f.created, f.created, f.paste_count
             FROM favorites f LEFT JOIN apps a ON a.id = f.app_id LEFT JOIN groups g ON g.id = f.group_id ORDER BY f.sort"
        } else {
            "SELECT e.kind, e.hash, NULL, e.text, e.html, e.rtf, e.image, e.thumb, e.width, e.height, e.size,
                    a.key, NULL, '', e.created, e.updated, e.paste_count
             FROM entries e LEFT JOIN apps a ON a.id = e.app_id ORDER BY e.updated"
        };
        let mut st = self.conn.prepare(sql)?;
        let rows = st.query_map([], |r| {
            Ok(ExportItem {
                kind: r.get(0)?,
                hash: r.get(1)?,
                title: r.get(2)?,
                text: r.get(3)?,
                html: r.get(4)?,
                rtf: r.get(5)?,
                image: r.get(6)?,
                thumb: r.get(7)?,
                width: r.get(8)?,
                height: r.get(9)?,
                size: r.get(10)?,
                app: r.get(11)?,
                group: r.get(12)?,
                tags: r.get(13)?,
                created: r.get(14)?,
                updated: r.get(15)?,
                paste_count: r.get(16)?,
            })
        })?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    pub fn export_zip(&self, path: &Path) -> Result<usize> {
        use std::io::Write;
        let apps = {
            let mut st = self.conn.prepare("SELECT key, name, path FROM apps")?;
            st.query_map([], |r| Ok(ExportApp { key: r.get(0)?, name: r.get(1)?, path: r.get(2)? }))?
                .filter_map(|r| r.ok())
                .collect()
        };
        let groups = self.groups()?.into_iter().map(|g| (g.name, g.color)).collect();
        let data = ExportFile {
            version: 1,
            apps,
            groups,
            entries: self.export_items(false)?,
            favorites: self.export_items(true)?,
        };
        let file = std::fs::File::create(path)?;
        let mut zip = zip::ZipWriter::new(file);
        let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        zip.start_file("clipx.json", opts)?;
        zip.write_all(serde_json::to_string(&data)?.as_bytes())?;
        let mut files = HashSet::new();
        for it in data.entries.iter().chain(data.favorites.iter()) {
            if let Some(i) = &it.image {
                files.insert(("images", i.clone()));
            }
            if let Some(t) = &it.thumb {
                files.insert(("thumbs", t.clone()));
            }
        }
        let stored = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        for (dir, name) in files {
            if let Ok(bytes) = std::fs::read(self.dir.join(dir).join(&name)) {
                zip.start_file(format!("{dir}/{name}"), stored)?;
                zip.write_all(&bytes)?;
            }
        }
        zip.finish()?;
        Ok(data.entries.len() + data.favorites.len())
    }

    pub fn import_zip(&self, path: &Path) -> Result<ImportStats> {
        use std::io::Read;
        let file = std::fs::File::open(path)?;
        let mut zip = zip::ZipArchive::new(file)?;
        let data: ExportFile = {
            let mut f = zip.by_name("clipx.json").context("not a clipx backup")?;
            let mut s = String::new();
            f.read_to_string(&mut s)?;
            serde_json::from_str(&s)?
        };
        for i in 0..zip.len() {
            let mut f = zip.by_index(i)?;
            let name = f.name().to_string();
            let (dir, file) = match name.split_once('/') {
                Some((d @ ("images" | "thumbs"), f)) if !f.contains("..") && !f.contains('/') && !f.is_empty() => {
                    (d.to_string(), f.to_string())
                }
                _ => continue,
            };
            let dest = self.dir.join(dir).join(file);
            if !dest.exists() {
                let mut buf = Vec::new();
                f.read_to_end(&mut buf)?;
                std::fs::write(dest, buf)?;
            }
        }
        let mut app_ids = std::collections::HashMap::new();
        for a in &data.apps {
            let id = self.upsert_app(&CapturedApp { key: a.key.clone(), name: a.name.clone(), path: a.path.clone(), icon: None })?;
            app_ids.insert(a.key.clone(), id);
        }
        let mut group_ids = std::collections::HashMap::new();
        let existing = self.groups()?;
        for (name, color) in &data.groups {
            let id = match existing.iter().find(|g| &g.name == name) {
                Some(g) => g.id,
                None => {
                    let id = self.create_group(name)?;
                    self.set_group_color(id, *color)?;
                    id
                }
            };
            group_ids.insert(name.clone(), id);
        }
        let tx = self.conn.unchecked_transaction()?;
        let mut stats = ImportStats { entries: 0, favorites: 0 };
        for it in &data.entries {
            let app = it.app.as_ref().and_then(|k| app_ids.get(k)).copied();
            let n = tx.execute(
                "INSERT OR IGNORE INTO entries(kind, hash, text, html, rtf, image, thumb, width, height, size, chars, lines, app_id, created, updated, paste_count)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)",
                params![
                    it.kind, it.hash, it.text, it.html, it.rtf, it.image, it.thumb, it.width, it.height, it.size,
                    it.text.chars().count() as i64, count_lines(&it.text), app, it.created, it.updated, it.paste_count
                ],
            )?;
            stats.entries += n;
        }
        let mut sort: f64 =
            tx.query_row("SELECT coalesce(max(sort), 0) FROM favorites", [], |r| r.get(0)).unwrap_or(0.0);
        for it in &data.favorites {
            let exists: Option<i64> =
                tx.query_row("SELECT id FROM favorites WHERE hash = ?1", [&it.hash], |r| r.get(0)).optional()?;
            if exists.is_some() {
                continue;
            }
            sort += 1.0;
            let app = it.app.as_ref().and_then(|k| app_ids.get(k)).copied();
            let group = it.group.as_ref().and_then(|g| group_ids.get(g)).copied();
            tx.execute(
                "INSERT INTO favorites(kind, hash, title, text, html, rtf, image, thumb, width, height, size, chars, lines, app_id, group_id, tags, sort, created, paste_count)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19)",
                params![
                    it.kind, it.hash, it.title, it.text, it.html, it.rtf, it.image, it.thumb, it.width, it.height, it.size,
                    it.text.chars().count() as i64, count_lines(&it.text), app, group, it.tags, sort, it.created, it.paste_count
                ],
            )?;
            stats.favorites += 1;
        }
        tx.commit()?;
        Ok(stats)
    }
}

pub fn dir_size(p: &Path) -> i64 {
    std::fs::read_dir(p)
        .map(|rd| rd.flatten().filter_map(|e| e.metadata().ok()).filter(|m| m.is_file()).map(|m| m.len() as i64).sum())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cap(text: &str) -> Capture {
        Capture {
            kind: Kind::Text,
            hash: format!("h-{text}"),
            text: text.into(),
            html: None,
            rtf: None,
            image: None,
            thumb: None,
            width: 0,
            height: 0,
            size: text.len() as i64,
            app: Some(CapturedApp { key: "com.test".into(), name: "Test".into(), path: String::new(), icon: None }),
        }
    }

    #[test]
    fn capture_search_favorite_roundtrip() {
        let dir = std::env::temp_dir().join(format!("clipx-test-{}", now_ms()));
        let db = Db::open(&dir).unwrap();
        let a = db.insert_capture(&cap("今天下午三点开会讨论剪贴板")).unwrap();
        let _b = db.insert_capture(&cap("https://github.com/zed-industries/zed")).unwrap();
        // same hash bumps instead of inserting
        assert_eq!(db.insert_capture(&cap("今天下午三点开会讨论剪贴板")).unwrap(), a);
        assert_eq!(db.history_count(), 2);

        let q = |t: &str| db.query(&Query { text: t.into(), ..Default::default() }).unwrap();
        assert_eq!(q("剪贴板").len(), 1, "trigram CJK search");
        assert_eq!(q("开会").len(), 1, "short CJK falls back to LIKE");
        assert_eq!(q("GITHUB").len(), 1, "case-insensitive");
        assert_eq!(q("zed 剪贴板").len(), 0);

        let fid = db.toggle_favorite_for_entry(a).unwrap().unwrap();
        let favs = db.query(&Query { fav: true, ..Default::default() }).unwrap();
        assert_eq!(favs.len(), 1);
        db.update_favorite(fid, "会议", Some("改过的内容"), None, &["工作".into()]).unwrap();
        let favs = db.query(&Query { fav: true, text: "工作".into(), ..Default::default() }).unwrap();
        assert_eq!(favs.len(), 1, "tags searchable");
        assert_eq!(favs[0].title.as_deref(), Some("会议"));
        // favorite survives history clear
        db.clear_history().unwrap();
        assert_eq!(db.favorites_count(), 1);

        let g = db.create_group("地址").unwrap();
        db.set_favorite_group(&[fid], Some(g)).unwrap();
        let favs = db.query(&Query { fav: true, group: GroupSel::Id(g), ..Default::default() }).unwrap();
        assert_eq!(favs.len(), 1);
        db.delete_group(g).unwrap();
        let favs = db.query(&Query { fav: true, group: GroupSel::Ungrouped, ..Default::default() }).unwrap();
        assert_eq!(favs.len(), 1);

        // export → import into a fresh db
        let zip = dir.join("backup.zip");
        db.insert_capture(&cap("another")).unwrap();
        db.export_zip(&zip).unwrap();
        let dir2 = std::env::temp_dir().join(format!("clipx-test2-{}", now_ms()));
        let db2 = Db::open(&dir2).unwrap();
        let st = db2.import_zip(&zip).unwrap();
        assert_eq!((st.entries, st.favorites), (1, 1));
        let _ = std::fs::remove_dir_all(dir);
        let _ = std::fs::remove_dir_all(dir2);
    }

    #[test]
    fn retention_by_count() {
        let dir = std::env::temp_dir().join(format!("clipx-test3-{}", now_ms()));
        let db = Db::open(&dir).unwrap();
        for i in 0..10 {
            db.insert_capture(&cap(&format!("item number {i}"))).unwrap();
        }
        db.enforce_retention(4, 0).unwrap();
        assert_eq!(db.history_count(), 4);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn heuristics() {
        assert!(looks_like_link("https://example.com/a?b=c"));
        assert!(!looks_like_link("see https://example.com"));
        assert!(looks_like_code("fn main() {\n    println!(\"hi\");\n}"));
        assert!(!looks_like_code("今天下午三点在会议室讨论方案，大家准时参加。"));
        assert_eq!(snippet("  hello\n\n  world  ", &[], 50), "hello world");
    }
}
