//! 剪贴板 SQLite 存储层：连接、迁移阶梯、CRUD / 搜索 / 栈。
//!
//! core 保持零 IO；本 crate 只依赖 rusqlite 与 core 模型。
//! 所有方法都返回 Result，命令层负责降级为 null / 空数组。

use std::path::Path;
use std::sync::Mutex;

use rusqlite::{params, Connection, OptionalExtension, Row};
use yilan_core::clipboard::{
    CapacityEntry, ClipDraft, ClipKind, ClipRow, ClipSettings, ClipSource,
};

pub mod backup;
pub mod billing;
pub mod secret;
pub mod token;

pub use backup::ImportStats;
pub use token::ScanRecord;

/// 来源过滤条件（占位符 ?2）：NULL = 不过滤；空串 = 只看空来源；否则按 bundle id。
///
/// 用 COALESCE 把 NULL 与空串归一，避免历史行（NULL）与显式空串分裂成两组。
const SOURCE_PREDICATE: &str = "(?2 IS NULL\n                 OR (?2 = '' AND COALESCE(source_bundle_id, '') = '')\n                 OR source_bundle_id = ?2)";

pub const LATEST_SCHEMA_VERSION: i64 = 5;

const COLUMNS: &str = "id, kind, text, preview, image_path, image_width, image_height, \
     content_hash, source_bundle_id, source_app_name, copy_count, is_pinned, created_at, \
     pinned_at, stack_position, truncated, rtf, html, rtf_dropped";

const V1: &str = r#"
CREATE TABLE IF NOT EXISTS clipboard_items (
  id               TEXT PRIMARY KEY,
  kind             TEXT NOT NULL CHECK (kind IN ('text','image','file')),
  text             TEXT,
  preview          TEXT NOT NULL DEFAULT '',
  image_path       TEXT,
  image_width      INTEGER,
  image_height     INTEGER,
  content_hash     TEXT NOT NULL,
  source_bundle_id TEXT,
  source_app_name  TEXT,
  copy_count       INTEGER NOT NULL DEFAULT 1,
  is_pinned        INTEGER NOT NULL DEFAULT 0,
  created_at       REAL NOT NULL,
  pinned_at        REAL,
  stack_position   INTEGER
);
CREATE UNIQUE INDEX IF NOT EXISTS idx_clipboard_content_hash ON clipboard_items(content_hash);
CREATE INDEX IF NOT EXISTS idx_clipboard_order ON clipboard_items(is_pinned DESC, created_at DESC);
CREATE UNIQUE INDEX IF NOT EXISTS idx_clipboard_stack ON clipboard_items(stack_position) WHERE stack_position IS NOT NULL;
"#;

pub struct Store {
    conn: Mutex<Connection>,
}

impl Store {
    pub fn open(path: &Path) -> rusqlite::Result<Self> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|err| {
                rusqlite::Error::SqliteFailure(
                    rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_CANTOPEN),
                    Some(format!("建目录失败 {err}")),
                )
            })?;
        }
        let conn = Connection::open(path)?;
        Self::from_connection(conn)
    }

    pub fn open_in_memory() -> rusqlite::Result<Self> {
        Self::from_connection(Connection::open_in_memory()?)
    }

    pub fn from_connection(conn: Connection) -> rusqlite::Result<Self> {
        let mut conn = conn;
        configure(&conn)?;
        migrate(&mut conn)?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    fn lock(&self) -> rusqlite::Result<std::sync::MutexGuard<'_, Connection>> {
        self.conn.lock().map_err(|_| rusqlite::Error::InvalidQuery)
    }

    pub fn schema_version(&self) -> rusqlite::Result<i64> {
        self.lock()?
            .pragma_query_value(None, "user_version", |row| row.get(0))
    }

    /// 以 content_hash 原子 upsert：命中则计数 +1、时间与来源刷新，收藏 / 栈保留。
    pub fn upsert(&self, draft: &ClipDraft, now: f64) -> rusqlite::Result<ClipRow> {
        let mut conn = self.lock()?;
        let tx = conn.transaction()?;
        tx.execute(
            "INSERT INTO clipboard_items
               (id, kind, text, preview, image_path, image_width, image_height, content_hash,
                source_bundle_id, source_app_name, copy_count, is_pinned, created_at, truncated,
                rtf, html, rtf_dropped)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, 1, 0, ?11, ?12, ?13, ?14, ?15)
             ON CONFLICT(content_hash) DO UPDATE SET
               copy_count = clipboard_items.copy_count + 1,
               created_at = excluded.created_at,
               preview = excluded.preview,
               text = excluded.text,
               image_path = COALESCE(excluded.image_path, clipboard_items.image_path),
               image_width = COALESCE(excluded.image_width, clipboard_items.image_width),
               image_height = COALESCE(excluded.image_height, clipboard_items.image_height),
               source_bundle_id = excluded.source_bundle_id,
               source_app_name = excluded.source_app_name,
               truncated = excluded.truncated,
               rtf = COALESCE(excluded.rtf, clipboard_items.rtf),
               html = COALESCE(excluded.html, clipboard_items.html),
               rtf_dropped = excluded.rtf_dropped",
            params![
                uuid::Uuid::new_v4().to_string(),
                draft.kind.as_str(),
                draft.text,
                draft.preview,
                draft.image_file,
                draft.image_width,
                draft.image_height,
                draft.content_hash,
                draft.source_bundle_id,
                draft.source_app_name,
                now,
                draft.truncated as i64,
                draft.rtf,
                draft.html,
                draft.rtf_dropped as i64,
            ],
        )?;
        let row = tx.query_row(
            &format!("SELECT {COLUMNS} FROM clipboard_items WHERE content_hash = ?1"),
            [&draft.content_hash],
            row_from,
        )?;
        tx.commit()?;
        Ok(row)
    }

    pub fn get(&self, id: &str) -> rusqlite::Result<Option<ClipRow>> {
        self.lock()?
            .query_row(
                &format!("SELECT {COLUMNS} FROM clipboard_items WHERE id = ?1"),
                [id],
                row_from,
            )
            .optional()
    }

    pub fn get_by_hash(&self, hash: &str) -> rusqlite::Result<Option<ClipRow>> {
        self.lock()?
            .query_row(
                &format!("SELECT {COLUMNS} FROM clipboard_items WHERE content_hash = ?1"),
                [hash],
                row_from,
            )
            .optional()
    }

    /// 列表：类型 + 来源双重过滤（来源为空串 = 只看拿不到来源的条目）。
    pub fn list(
        &self,
        kind: Option<ClipKind>,
        source: Option<&str>,
        limit: i64,
        offset: i64,
    ) -> rusqlite::Result<Vec<ClipRow>> {
        let kind = kind.map(|value| value.as_str().to_string());
        let conn = self.lock()?;
        let mut stmt = conn.prepare(&format!(
            "SELECT {COLUMNS} FROM clipboard_items
             WHERE (?1 IS NULL OR kind = ?1)
               AND {SOURCE_PREDICATE}
             ORDER BY is_pinned DESC, created_at DESC
             LIMIT ?3 OFFSET ?4"
        ))?;
        let rows = stmt.query_map(params![kind, source, limit, offset], row_from)?;
        rows.collect()
    }

    /// 最近来源：按「最后一次出现时间」倒序，带条数（M12.3 筛选列表）。
    pub fn source_facets(&self, limit: i64) -> rusqlite::Result<Vec<ClipSource>> {
        if limit <= 0 {
            return Ok(Vec::new());
        }
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT source_bundle_id, MAX(source_app_name) AS app_name, COUNT(*) AS count
             FROM clipboard_items
             GROUP BY COALESCE(source_bundle_id, '')
             ORDER BY MAX(created_at) DESC
             LIMIT ?1",
        )?;
        let rows = stmt.query_map([limit], |row| {
            let bundle: Option<String> = row.get("source_bundle_id")?;
            let name: Option<String> = row.get("app_name")?;
            Ok(ClipSource {
                bundle_id: bundle.filter(|value| !value.trim().is_empty()),
                app_name: name.filter(|value| !value.trim().is_empty()),
                count: row.get("count")?,
            })
        })?;
        rows.collect()
    }

    /// SQL LIKE 预筛：摘要 / 正文 / 来源 App，收藏优先 + 时间倒序。
    pub fn search_candidates(
        &self,
        query: &str,
        kind: Option<ClipKind>,
        source: Option<&str>,
        limit: i64,
    ) -> rusqlite::Result<Vec<ClipRow>> {
        let kind = kind.map(|value| value.as_str().to_string());
        let pattern = yilan_core::clipboard::like_pattern(query);
        let conn = self.lock()?;
        let mut stmt = conn.prepare(&format!(
            "SELECT {COLUMNS} FROM clipboard_items
             WHERE (?1 IS NULL OR kind = ?1)
               AND {SOURCE_PREDICATE}
               AND (preview LIKE ?3 ESCAPE '\\'
                    OR COALESCE(text, '') LIKE ?3 ESCAPE '\\'
                    OR COALESCE(source_app_name, '') LIKE ?3 ESCAPE '\\')
             ORDER BY is_pinned DESC, created_at DESC
             LIMIT ?4"
        ))?;
        let rows = stmt.query_map(params![kind, source, pattern, limit], row_from)?;
        rows.collect()
    }

    pub fn set_pinned(
        &self,
        id: &str,
        pinned: bool,
        now: f64,
    ) -> rusqlite::Result<Option<ClipRow>> {
        let pinned_at = pinned.then_some(now);
        self.lock()?.execute(
            "UPDATE clipboard_items SET is_pinned = ?2, pinned_at = ?3 WHERE id = ?1",
            params![id, pinned as i64, pinned_at],
        )?;
        self.get(id)
    }

    pub fn delete(&self, id: &str) -> rusqlite::Result<Option<ClipRow>> {
        let Some(row) = self.get(id)? else {
            return Ok(None);
        };
        self.lock()?
            .execute("DELETE FROM clipboard_items WHERE id = ?1", [id])?;
        Ok(Some(row))
    }

    pub fn delete_many(&self, ids: &[String]) -> rusqlite::Result<Vec<ClipRow>> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let mut conn = self.lock()?;
        let tx = conn.transaction()?;
        let mut deleted = Vec::new();
        for id in ids {
            let row: Option<ClipRow> = tx
                .query_row(
                    &format!("SELECT {COLUMNS} FROM clipboard_items WHERE id = ?1"),
                    [id],
                    row_from,
                )
                .optional()?;
            if let Some(row) = row {
                tx.execute("DELETE FROM clipboard_items WHERE id = ?1", [id])?;
                deleted.push(row);
            }
        }
        tx.commit()?;
        Ok(deleted)
    }

    pub fn clear(&self, keep_pinned: bool) -> rusqlite::Result<Vec<ClipRow>> {
        let mut conn = self.lock()?;
        let tx = conn.transaction()?;
        let filter = if keep_pinned {
            "is_pinned = 0"
        } else {
            "1 = 1"
        };
        let mut rows = Vec::new();
        {
            let mut stmt = tx.prepare(&format!(
                "SELECT {COLUMNS} FROM clipboard_items WHERE {filter}"
            ))?;
            let mapped = stmt.query_map([], row_from)?;
            for row in mapped {
                rows.push(row?);
            }
        }
        tx.execute(&format!("DELETE FROM clipboard_items WHERE {filter}"), [])?;
        tx.commit()?;
        Ok(rows)
    }

    pub fn count(&self) -> rusqlite::Result<i64> {
        self.lock()?
            .query_row("SELECT COUNT(*) FROM clipboard_items", [], |row| row.get(0))
    }

    /// 非收藏条目（清理决策的输入）。
    pub fn non_pinned(&self) -> rusqlite::Result<Vec<ClipRow>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(&format!(
            "SELECT {COLUMNS} FROM clipboard_items
             WHERE is_pinned = 0 ORDER BY created_at DESC"
        ))?;
        let rows = stmt.query_map([], row_from)?;
        rows.collect()
    }

    /// 正文总字节数（容量统计用）。
    pub fn text_bytes(&self) -> rusqlite::Result<i64> {
        self.lock()?.query_row(
            "SELECT COALESCE(SUM(LENGTH(CAST(text AS BLOB))), 0)
             FROM clipboard_items WHERE text IS NOT NULL",
            [],
            |row| row.get(0),
        )
    }

    /// 图片引用：content_hash + image_path，供孤儿清扫与回收。
    pub fn image_references(&self) -> rusqlite::Result<Vec<(String, Option<String>)>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare("SELECT content_hash, image_path FROM clipboard_items")?;
        let rows = stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
        rows.collect()
    }

    pub fn stack_ids(&self) -> rusqlite::Result<Vec<String>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT id FROM clipboard_items
             WHERE stack_position IS NOT NULL ORDER BY stack_position ASC",
        )?;
        let rows = stmt.query_map([], |row| row.get(0))?;
        rows.collect()
    }

    /// 入栈：重复 push 幂等，返回是否新增。
    pub fn stack_push(&self, id: &str) -> rusqlite::Result<bool> {
        let mut conn = self.lock()?;
        let tx = conn.transaction()?;
        let current: Option<Option<i64>> = tx
            .query_row(
                "SELECT stack_position FROM clipboard_items WHERE id = ?1",
                [id],
                |row| row.get(0),
            )
            .optional()?;
        let Some(position) = current else {
            return Ok(false);
        };
        if position.is_some() {
            return Ok(false);
        }
        let next: i64 = tx
            .query_row(
                "SELECT COALESCE(MAX(stack_position), 0) + 1 FROM clipboard_items",
                [],
                |row| row.get(0),
            )
            .unwrap_or(1);
        tx.execute(
            "UPDATE clipboard_items SET stack_position = ?2 WHERE id = ?1",
            params![id, next],
        )?;
        tx.commit()?;
        Ok(true)
    }

    pub fn stack_clear(&self) -> rusqlite::Result<()> {
        self.lock()?.execute(
            "UPDATE clipboard_items SET stack_position = NULL WHERE stack_position IS NOT NULL",
            [],
        )?;
        Ok(())
    }

    /// 弹出队首并让其余项前移；条目本身留在历史里。
    pub fn stack_pop(&self) -> rusqlite::Result<Option<ClipRow>> {
        let mut conn = self.lock()?;
        let tx = conn.transaction()?;
        let head: Option<(String, i64)> = tx
            .query_row(
                "SELECT id, stack_position FROM clipboard_items
                 WHERE stack_position IS NOT NULL ORDER BY stack_position ASC LIMIT 1",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        let Some((id, position)) = head else {
            return Ok(None);
        };
        let row = tx.query_row(
            &format!("SELECT {COLUMNS} FROM clipboard_items WHERE id = ?1"),
            [&id],
            row_from,
        )?;
        tx.execute(
            "UPDATE clipboard_items SET stack_position = NULL WHERE id = ?1",
            [&id],
        )?;
        tx.execute(
            "UPDATE clipboard_items SET stack_position = stack_position - 1
             WHERE stack_position IS NOT NULL AND stack_position > ?1",
            [position],
        )?;
        tx.commit()?;
        Ok(Some(row))
    }
}

fn configure(conn: &Connection) -> rusqlite::Result<()> {
    let _ = conn.pragma_update(None, "journal_mode", "WAL");
    conn.pragma_update(None, "synchronous", "NORMAL")?;
    // 凭据随实例级联删除：外键是 per-connection 开关，必须在每条连接上打开。
    conn.pragma_update(None, "foreign_keys", "ON")?;
    Ok(())
}

fn migrate(conn: &mut Connection) -> rusqlite::Result<()> {
    let mut version: i64 = conn.pragma_query_value(None, "user_version", |row| row.get(0))?;
    if version < 1 {
        let tx = conn.transaction()?;
        tx.execute_batch(V1)?;
        tx.pragma_update(None, "user_version", 1)?;
        tx.commit()?;
        version = 1;
    }
    if version < 2 {
        let tx = conn.transaction()?;
        if !has_column(&tx, "clipboard_items", "truncated")? {
            tx.execute_batch(
                "ALTER TABLE clipboard_items ADD COLUMN truncated INTEGER NOT NULL DEFAULT 0;",
            )?;
        }
        tx.pragma_update(None, "user_version", 2)?;
        tx.commit()?;
    }
    if version < 3 {
        let tx = conn.transaction()?;
        token::migrate(&tx)?;
        tx.pragma_update(None, "user_version", 3)?;
        tx.commit()?;
        version = 3;
    }
    if version < 4 {
        let tx = conn.transaction()?;
        billing::migrate(&tx)?;
        tx.pragma_update(None, "user_version", 4)?;
        tx.commit()?;
        version = 4;
    }
    if version < 5 {
        let tx = conn.transaction()?;
        // 富文本与来源筛选（M12.3 / M12.4）：全部是加法，历史行保持 NULL / 0，行为与升级前一致。
        for (column, ddl) in [
            ("rtf", "ALTER TABLE clipboard_items ADD COLUMN rtf TEXT;"),
            ("html", "ALTER TABLE clipboard_items ADD COLUMN html TEXT;"),
            (
                "rtf_dropped",
                "ALTER TABLE clipboard_items ADD COLUMN rtf_dropped INTEGER NOT NULL DEFAULT 0;",
            ),
        ] {
            if !has_column(&tx, "clipboard_items", column)? {
                tx.execute_batch(ddl)?;
            }
        }
        tx.execute_batch(
            "CREATE INDEX IF NOT EXISTS idx_clipboard_source
                 ON clipboard_items(source_bundle_id, created_at DESC);",
        )?;
        tx.pragma_update(None, "user_version", 5)?;
        tx.commit()?;
    }
    Ok(())
}

fn has_column(conn: &Connection, table: &str, column: &str) -> rusqlite::Result<bool> {
    let mut stmt = conn.prepare(&format!("PRAGMA table_info({table})"))?;
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        let name: String = row.get("name")?;
        if name == column {
            return Ok(true);
        }
    }
    Ok(false)
}

fn row_from(row: &Row<'_>) -> rusqlite::Result<ClipRow> {
    let kind: String = row.get("kind")?;
    Ok(ClipRow {
        id: row.get("id")?,
        kind: ClipKind::parse(&kind).unwrap_or(ClipKind::Text),
        text: row.get("text")?,
        preview: row.get("preview")?,
        image_file: row.get("image_path")?,
        image_width: row.get("image_width")?,
        image_height: row.get("image_height")?,
        content_hash: row.get("content_hash")?,
        source_bundle_id: row.get("source_bundle_id")?,
        source_app_name: row.get("source_app_name")?,
        copy_count: row.get("copy_count")?,
        is_pinned: row.get::<_, i64>("is_pinned")? != 0,
        created_at: row.get("created_at")?,
        pinned_at: row.get("pinned_at")?,
        stack_position: row.get("stack_position")?,
        truncated: row.get::<_, i64>("truncated")? != 0,
        rtf: row.get("rtf")?,
        html: row.get("html")?,
        rtf_dropped: row.get::<_, i64>("rtf_dropped")? != 0,
    })
}

/// 设置里的上限 → 清理决策输入（正文 + 图片文件字节由调用方填）。
pub fn capacity_entries(
    rows: &[ClipRow],
    bytes_of: impl Fn(&ClipRow) -> i64,
) -> Vec<CapacityEntry> {
    rows.iter()
        .map(|row| CapacityEntry {
            id: row.id.clone(),
            created_at: row.created_at,
            bytes: bytes_of(row),
            pinned: row.is_pinned,
        })
        .collect()
}

/// 归一化后的上限，供调用方直接使用。
pub fn normalized_limits(settings: &ClipSettings) -> (i64, i64, i64) {
    let normalized = settings.normalized();
    (
        normalized.max_items,
        normalized.retention_days,
        normalized.max_bytes,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draft(hash: &str, text: &str) -> ClipDraft {
        sourced_draft(hash, text, Some("com.apple.Terminal"), Some("Terminal"))
    }

    fn sourced_draft(
        hash: &str,
        text: &str,
        bundle: Option<&str>,
        name: Option<&str>,
    ) -> ClipDraft {
        ClipDraft {
            kind: ClipKind::Text,
            text: Some(text.to_string()),
            preview: text.chars().take(20).collect(),
            image_file: None,
            image_width: None,
            image_height: None,
            content_hash: hash.to_string(),
            source_bundle_id: bundle.map(str::to_string),
            source_app_name: name.map(str::to_string),
            truncated: false,
            rtf: None,
            html: None,
            rtf_dropped: false,
        }
    }

    fn seeded() -> Store {
        let store = Store::open_in_memory().expect("打开内存库");
        for (index, hash) in ["a", "b", "c"].iter().enumerate() {
            store
                .upsert(&draft(hash, &format!("text-{hash}")), 100.0 + index as f64)
                .expect("写入");
        }
        store
    }

    fn id_of(store: &Store, hash: &str) -> String {
        store.get_by_hash(hash).expect("查询").expect("存在").id
    }

    #[test]
    fn fresh_database_lands_on_latest_version() {
        let store = Store::open_in_memory().expect("打开");
        assert_eq!(store.schema_version().unwrap(), LATEST_SCHEMA_VERSION);
        assert_eq!(store.count().unwrap(), 0);
        // 重复打开迁移为空操作
        drop(store);
        let store = Store::open_in_memory().unwrap();
        assert_eq!(store.schema_version().unwrap(), LATEST_SCHEMA_VERSION);
    }

    #[test]
    fn v1_fixture_upgrades_to_latest_and_is_idempotent() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(V1).unwrap();
        conn.pragma_update(None, "user_version", 1).unwrap();
        let mut conn = conn;
        migrate(&mut conn).unwrap();
        let version: i64 = conn
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        assert_eq!(version, LATEST_SCHEMA_VERSION);
        assert!(has_column(&conn, "clipboard_items", "truncated").unwrap());
        // 再来一次不报错也不重复加列
        migrate(&mut conn).unwrap();
        let version: i64 = conn
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        assert_eq!(version, LATEST_SCHEMA_VERSION);
    }

    #[test]
    fn v1_rows_survive_upgrade_with_truncated_default() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(V1).unwrap();
        conn.pragma_update(None, "user_version", 1).unwrap();
        conn.execute(
            "INSERT INTO clipboard_items
               (id, kind, text, preview, content_hash, created_at)
             VALUES ('legacy', 'text', '旧库内容', '旧库内容', 'legacy-hash', 1.0)",
            [],
        )
        .unwrap();
        let mut conn = conn;
        migrate(&mut conn).unwrap();
        let row: (String, String, i64) = conn
            .query_row(
                "SELECT id, text, truncated FROM clipboard_items WHERE id = 'legacy'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .unwrap();
        assert_eq!(row, ("legacy".to_string(), "旧库内容".to_string(), 0));
    }

    #[test]
    fn future_schema_version_is_left_alone() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(V1).unwrap();
        conn.pragma_update(None, "user_version", 99).unwrap();
        let mut conn = conn;
        migrate(&mut conn).unwrap();
        let version: i64 = conn
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        assert_eq!(version, 99);
    }

    #[test]
    fn duplicate_hash_upserts_and_preserves_pin() {
        let store = Store::open_in_memory().unwrap();
        let first = store.upsert(&draft("h1", "hello"), 100.0).unwrap();
        assert_eq!(first.copy_count, 1);
        store.set_pinned(&first.id, true, 101.0).unwrap();

        let second = store.upsert(&draft("h1", "hello"), 200.0).unwrap();
        assert_eq!(second.id, first.id);
        assert_eq!(second.copy_count, 2);
        assert_eq!(second.created_at, 200.0);
        assert!(second.is_pinned);
        assert_eq!(second.pinned_at, Some(101.0));
        assert_eq!(store.count().unwrap(), 1);
    }

    #[test]
    fn list_orders_pinned_first_then_recent_and_filters_kind() {
        let store = seeded();
        let (a, b, c) = (id_of(&store, "a"), id_of(&store, "b"), id_of(&store, "c"));
        store.set_pinned(&b, true, 500.0).unwrap();
        let ids: Vec<String> = store
            .list(None, None, 10, 0)
            .unwrap()
            .into_iter()
            .map(|row| row.id)
            .collect();
        assert_eq!(ids, [b, c, a]);
        assert_eq!(
            store
                .list(Some(ClipKind::Image), None, 10, 0)
                .unwrap()
                .len(),
            0
        );
        assert_eq!(store.list(None, None, 1, 0).unwrap().len(), 1);
        assert!(store.list(None, None, 0, 0).unwrap().is_empty());
        assert!(store.list(None, None, 10, 99).unwrap().is_empty());
    }

    #[test]
    fn search_escapes_like_metacharacters() {
        let store = Store::open_in_memory().unwrap();
        store.upsert(&draft("p1", "100%_ok"), 1.0).unwrap();
        store.upsert(&draft("p2", "100Xok"), 2.0).unwrap();
        let hits = store.search_candidates("100%_ok", None, None, 10).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].text.as_deref(), Some("100%_ok"));
        // 转义后的 % 是字面量，不会命中 100Xok
        let hits = store.search_candidates("%", None, None, 10).unwrap();
        assert_eq!(hits.len(), 1);
    }

    #[test]
    fn stack_push_is_idempotent_and_pop_shifts() {
        let store = seeded();
        let (a, c) = (id_of(&store, "a"), id_of(&store, "c"));
        assert!(store.stack_push(&a).unwrap());
        assert!(!store.stack_push(&a).unwrap());
        assert!(store.stack_push(&c).unwrap());
        assert_eq!(store.stack_ids().unwrap(), [a.clone(), c.clone()]);
        let head = store.stack_pop().unwrap().expect("弹出队首");
        assert_eq!(head.id, a);
        assert_eq!(store.stack_ids().unwrap(), [c]);
        store.stack_clear().unwrap();
        assert!(store.stack_ids().unwrap().is_empty());
        assert!(store.stack_pop().unwrap().is_none());
    }

    #[test]
    fn clear_keeps_pinned_and_delete_returns_row() {
        let store = seeded();
        let a = id_of(&store, "a");
        store.set_pinned(&a, true, 10.0).unwrap();
        let deleted = store.clear(true).unwrap();
        assert_eq!(deleted.len(), 2);
        let left = store.list(None, None, 10, 0).unwrap();
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].id, a);

        let row = store.delete(&a).unwrap().expect("删除收藏");
        assert_eq!(row.id, a);
        assert!(store.delete(&a).unwrap().is_none());
    }

    /// 库结构的稳定指纹：迁移前后对比它，可证明二次启动没有再改 schema。
    fn schema_fingerprint(conn: &Connection) -> String {
        let mut stmt = conn
            .prepare("SELECT type, name, COALESCE(sql, '') FROM sqlite_master ORDER BY type, name")
            .unwrap();
        let mut rows = stmt.query([]).unwrap();
        let mut text = String::new();
        while let Some(row) = rows.next().unwrap() {
            let kind: String = row.get(0).unwrap();
            let name: String = row.get(1).unwrap();
            let sql: String = row.get(2).unwrap();
            text.push_str(&format!("{kind}|{name}|{sql}\n"));
        }
        yilan_core::clipboard::sha256_hex(text.as_bytes())
    }

    fn has_source_index(conn: &Connection) -> bool {
        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type = 'index' AND name = 'idx_clipboard_source'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        count == 1
    }

    #[test]
    fn v5_migration_is_idempotent_and_leaves_history_null() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(V1).unwrap();
        conn.pragma_update(None, "user_version", 1).unwrap();
        conn.execute(
            "INSERT INTO clipboard_items (id, kind, text, preview, content_hash, created_at)
             VALUES ('legacy', 'text', '旧库内容', '旧库内容', 'legacy-hash', 1.0)",
            [],
        )
        .unwrap();
        let mut conn = conn;
        migrate(&mut conn).unwrap();
        assert_eq!(
            conn.pragma_query_value(None, "user_version", |row| row.get::<_, i64>(0))
                .unwrap(),
            LATEST_SCHEMA_VERSION
        );
        for column in ["rtf", "html", "rtf_dropped"] {
            assert!(
                has_column(&conn, "clipboard_items", column).unwrap(),
                "{column} 缺失"
            );
        }
        assert!(has_source_index(&conn), "来源索引缺失");
        // 历史条目：富文本列为 NULL、降级标记为 0，行为与升级前一致
        let (rtf, html, dropped): (Option<String>, Option<String>, i64) = conn
            .query_row(
                "SELECT rtf, html, rtf_dropped FROM clipboard_items WHERE id = 'legacy'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .unwrap();
        assert_eq!((rtf, html, dropped), (None, None, 0));

        // 二次迁移：schema 指纹不变（幂等，不重复加列）
        let before = schema_fingerprint(&conn);
        migrate(&mut conn).unwrap();
        assert_eq!(schema_fingerprint(&conn), before);
    }

    #[test]
    fn rich_formats_round_trip_and_survive_plain_recopy() {
        let store = Store::open_in_memory().unwrap();
        let mut rich = draft("r1", "带格式的段落");
        rich.rtf = Some(r"{\rtf1\ansi Hello}".to_string());
        rich.html = Some("<p>带格式的段落</p>".to_string());
        let saved = store.upsert(&rich, 10.0).unwrap();
        assert_eq!(saved.rtf.as_deref(), Some(r"{\rtf1\ansi Hello}"));
        assert_eq!(saved.html.as_deref(), Some("<p>带格式的段落</p>"));
        assert!(!saved.rtf_dropped);

        // 同一段文字再以纯文本复制：正文刷新，格式不被抹掉
        let plain = draft("r1", "带格式的段落");
        let saved = store.upsert(&plain, 20.0).unwrap();
        assert_eq!(saved.copy_count, 2);
        assert_eq!(saved.rtf.as_deref(), Some(r"{\rtf1\ansi Hello}"));

        // 换了新格式：覆盖旧的，降级标记跟着写
        let mut next = draft("r1", "带格式的段落");
        next.rtf = Some(r"{\rtf1\b 粗体}".to_string());
        next.rtf_dropped = true;
        let saved = store.upsert(&next, 30.0).unwrap();
        assert_eq!(saved.rtf.as_deref(), Some(r"{\rtf1\b 粗体}"));
        assert!(saved.rtf_dropped);
        assert_eq!(
            saved.html.as_deref(),
            Some("<p>带格式的段落</p>"),
            "旧 HTML 仍在"
        );
    }

    #[test]
    fn source_facets_group_by_bundle_and_order_by_recency() {
        let store = Store::open_in_memory().unwrap();
        store
            .upsert(
                &sourced_draft("s1", "safari-1", Some("com.apple.Safari"), Some("Safari")),
                10.0,
            )
            .unwrap();
        store
            .upsert(
                &sourced_draft("t1", "term-1", Some("com.apple.Terminal"), Some("终端")),
                20.0,
            )
            .unwrap();
        store
            .upsert(&sourced_draft("u1", "unknown-1", None, None), 30.0)
            .unwrap();
        store
            .upsert(
                &sourced_draft("s2", "safari-2", Some("com.apple.Safari"), Some("Safari")),
                40.0,
            )
            .unwrap();

        let facets = store.source_facets(10).unwrap();
        assert_eq!(facets.len(), 3);
        // 最近出现的是 Safari（40），其次空来源（30），最后终端（20）
        assert_eq!(facets[0].bundle_id.as_deref(), Some("com.apple.Safari"));
        assert_eq!(facets[0].app_name.as_deref(), Some("Safari"));
        assert_eq!(facets[0].count, 2);
        assert_eq!(facets[1].bundle_id, None);
        assert_eq!(facets[1].label(), "—");
        assert_eq!(
            facets[1].filter_value(),
            yilan_core::clipboard::UNKNOWN_SOURCE
        );
        assert_eq!(facets[2].bundle_id.as_deref(), Some("com.apple.Terminal"));
        assert!(store.source_facets(0).unwrap().is_empty());
    }

    #[test]
    fn source_filter_combines_with_kind_and_search() {
        let store = Store::open_in_memory().unwrap();
        store
            .upsert(
                &sourced_draft(
                    "s1",
                    "safari alpha",
                    Some("com.apple.Safari"),
                    Some("Safari"),
                ),
                10.0,
            )
            .unwrap();
        store
            .upsert(
                &sourced_draft(
                    "t1",
                    "terminal alpha",
                    Some("com.apple.Terminal"),
                    Some("终端"),
                ),
                20.0,
            )
            .unwrap();
        store
            .upsert(&sourced_draft("u1", "anonymous alpha", None, None), 30.0)
            .unwrap();

        let safari = store.list(None, Some("com.apple.Safari"), 10, 0).unwrap();
        assert_eq!(safari.len(), 1);
        assert_eq!(safari[0].content_hash, "s1");

        // 只看空来源
        let unknown = store.list(None, Some(""), 10, 0).unwrap();
        assert_eq!(unknown.len(), 1);
        assert_eq!(unknown[0].content_hash, "u1");

        // 来源 + 类型组合：文本命中，图片没有
        assert_eq!(
            store
                .list(Some(ClipKind::Text), Some("com.apple.Safari"), 10, 0)
                .unwrap()
                .len(),
            1
        );
        assert!(store
            .list(Some(ClipKind::Image), Some("com.apple.Safari"), 10, 0)
            .unwrap()
            .is_empty());

        // 不过滤 = 三条都在
        assert_eq!(store.list(None, None, 10, 0).unwrap().len(), 3);

        // 搜索预筛也吃来源条件
        let hits = store
            .search_candidates("alpha", None, Some("com.apple.Safari"), 10)
            .unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].content_hash, "s1");
        let hits = store
            .search_candidates("alpha", None, Some(""), 10)
            .unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].content_hash, "u1");
    }
}
