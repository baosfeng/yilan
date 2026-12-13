//! Token 用量存储：schema v3（`token_event` / `token_scan`）与聚合查询。
//!
//! 与剪贴板共用 `clipboard.db`；迁移只增不删。

use std::collections::HashMap;

use rusqlite::params;
use yilan_core::token::{content_key, TokenEvent};

use crate::Store;

/// schema v3：事件表 + 扫描增量表（字段名冻结，见 docs/10-M4契约.md）。
pub const V3: &str = r#"
CREATE TABLE IF NOT EXISTS token_event (
  content_key TEXT PRIMARY KEY,
  session_id  TEXT NOT NULL, cwd TEXT NOT NULL,
  provider    TEXT NOT NULL, model TEXT NOT NULL,
  ts_ms       INTEGER NOT NULL,
  uncached_in INTEGER NOT NULL, output INTEGER NOT NULL,
  cache_read  INTEGER NOT NULL, cache_write INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_token_event_ts   ON token_event(ts_ms);
CREATE INDEX IF NOT EXISTS idx_token_event_cwd  ON token_event(cwd);
CREATE INDEX IF NOT EXISTS idx_token_event_model ON token_event(provider, model);
CREATE TABLE IF NOT EXISTS token_scan (path TEXT PRIMARY KEY, session_id TEXT,
  size INTEGER NOT NULL, mtime_ms INTEGER NOT NULL, scanned_at INTEGER NOT NULL);
"#;

/// 已入库的扫描标记（`token_scan` 的读侧投影）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScanRecord {
    pub size: i64,
    pub mtime_ms: i64,
}

pub(crate) fn migrate(conn: &rusqlite::Connection) -> rusqlite::Result<()> {
    conn.execute_batch(V3)
}

impl Store {
    /// 批量写入事件；content_key 冲突即跳过。返回实际新增条数（去重后）。
    pub fn insert_token_events(&self, events: &[TokenEvent]) -> rusqlite::Result<usize> {
        if events.is_empty() {
            return Ok(0);
        }
        let mut conn = self.lock()?;
        let tx = conn.transaction()?;
        let mut inserted = 0usize;
        {
            let mut stmt = tx.prepare(
                "INSERT OR IGNORE INTO token_event
                   (content_key, session_id, cwd, provider, model, ts_ms,
                    uncached_in, output, cache_read, cache_write)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            )?;
            for event in events {
                inserted += stmt.execute(params![
                    content_key(event),
                    event.session_id,
                    event.cwd,
                    event.provider,
                    event.model,
                    event.ts_ms,
                    event.usage.uncached_in as i64,
                    event.usage.output as i64,
                    event.usage.cache_read as i64,
                    event.usage.cache_write as i64,
                ])?;
            }
        }
        tx.commit()?;
        Ok(inserted)
    }

    /// 增量判定输入：path → (size, mtime_ms)。
    pub fn scan_marks(&self) -> rusqlite::Result<HashMap<String, ScanRecord>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare("SELECT path, size, mtime_ms FROM token_scan")?;
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                ScanRecord {
                    size: row.get(1)?,
                    mtime_ms: row.get(2)?,
                },
            ))
        })?;
        rows.collect()
    }

    pub fn record_scan(
        &self,
        path: &str,
        session_id: Option<&str>,
        size: i64,
        mtime_ms: i64,
        scanned_at: i64,
    ) -> rusqlite::Result<()> {
        self.lock()?.execute(
            "INSERT INTO token_scan (path, session_id, size, mtime_ms, scanned_at)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(path) DO UPDATE SET
               session_id = excluded.session_id, size = excluded.size,
               mtime_ms = excluded.mtime_ms, scanned_at = excluded.scanned_at",
            params![path, session_id, size, mtime_ms, scanned_at],
        )?;
        Ok(())
    }

    /// 按时间升序取事件（快照 / 二级页的唯一数据入口）。
    pub fn token_events_since(&self, since_ms: i64) -> rusqlite::Result<Vec<TokenEvent>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT session_id, cwd, provider, model, ts_ms,
                    uncached_in, output, cache_read, cache_write
             FROM token_event WHERE ts_ms >= ?1 ORDER BY ts_ms ASC",
        )?;
        let rows = stmt.query_map([since_ms], |row| {
            Ok(TokenEvent {
                session_id: row.get(0)?,
                cwd: row.get(1)?,
                provider: row.get(2)?,
                model: row.get(3)?,
                ts_ms: row.get(4)?,
                usage: yilan_core::token::TokenUsage {
                    uncached_in: row.get::<_, i64>(5)? as u64,
                    output: row.get::<_, i64>(6)? as u64,
                    cache_read: row.get::<_, i64>(7)? as u64,
                    cache_write: row.get::<_, i64>(8)? as u64,
                },
            })
        })?;
        rows.collect()
    }

    pub fn token_event_count(&self) -> rusqlite::Result<u64> {
        let count: i64 = self
            .lock()?
            .query_row("SELECT COUNT(*) FROM token_event", [], |row| row.get(0))?;
        Ok(count.max(0) as u64)
    }

    /// 重建：清事件与扫描标记（下一轮会重新全量扫描）。
    pub fn token_clear(&self) -> rusqlite::Result<()> {
        let mut conn = self.lock()?;
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM token_event", [])?;
        tx.execute("DELETE FROM token_scan", [])?;
        tx.commit()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use yilan_core::token::TokenUsage;

    fn event(session: &str, cwd: &str, ts_ms: i64, usage: TokenUsage) -> TokenEvent {
        TokenEvent {
            session_id: session.to_string(),
            cwd: cwd.to_string(),
            provider: "deepseek-account".to_string(),
            model: "deepseek-flash".to_string(),
            ts_ms,
            usage,
        }
    }

    fn usage(uncached_in: u64, output: u64, cache_read: u64) -> TokenUsage {
        TokenUsage {
            uncached_in,
            output,
            cache_read,
            cache_write: 0,
        }
    }

    #[test]
    fn schema_v3_lands_and_is_idempotent() {
        let store = Store::open_in_memory().unwrap();
        assert_eq!(
            store.schema_version().unwrap(),
            crate::LATEST_SCHEMA_VERSION
        );
        assert_eq!(store.token_event_count().unwrap(), 0);
        assert!(store.scan_marks().unwrap().is_empty());
    }

    #[test]
    fn v2_database_upgrades_to_v3_and_keeps_clipboard_rows() {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute_batch(crate::V1).unwrap();
        conn.pragma_update(None, "user_version", 2).unwrap();
        conn.execute(
            "INSERT INTO clipboard_items (id, kind, text, preview, content_hash, created_at)
             VALUES ('legacy', 'text', '旧', '旧', 'h', 1.0)",
            [],
        )
        .unwrap();
        let mut conn = conn;
        crate::migrate(&mut conn).unwrap();
        let version: i64 = conn
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        // 迁移阶梯走到最新版（v4 起追加额度表，不改本测试关注的数据保留）
        assert_eq!(version, crate::LATEST_SCHEMA_VERSION);
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM clipboard_items", [], |row| row.get(0))
            .unwrap();
        assert_eq!(count, 1);
        conn.execute_batch(V3).unwrap();
        crate::migrate(&mut conn).unwrap();
    }

    #[test]
    fn duplicate_sessions_v3_and_v4_content_counts_once() {
        let store = Store::open_in_memory().unwrap();
        // 同一会话两个版本文件：内容键相同（session/ts/provider/model/四桶）。
        let v3 = vec![event("sess-1", "/w/a", 1_000, usage(10, 20, 30))];
        let mut v4 = v3.clone();
        v4[0].cwd = "/w/a".to_string();
        assert_eq!(store.insert_token_events(&v3).unwrap(), 1);
        assert_eq!(store.insert_token_events(&v4).unwrap(), 0);
        assert_eq!(store.token_event_count().unwrap(), 1);
    }

    #[test]
    fn events_since_filters_and_orders_by_time() {
        let store = Store::open_in_memory().unwrap();
        store
            .insert_token_events(&[
                event("s1", "/w/a", 300, usage(1, 1, 1)),
                event("s2", "/w/b", 100, usage(2, 2, 2)),
                event("s3", "/w/c", 200, usage(3, 3, 3)),
            ])
            .unwrap();
        let events = store.token_events_since(150).unwrap();
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].ts_ms, 200);
        assert_eq!(events[1].ts_ms, 300);
        assert_eq!(events[0].usage.cache_read, 3);
        assert_eq!(events[0].cwd, "/w/c");
        assert_eq!(events[1].usage.cache_read, 1);
        assert_eq!(events[1].cwd, "/w/a");
    }

    #[test]
    fn scan_records_upsert_and_clear() {
        let store = Store::open_in_memory().unwrap();
        store
            .record_scan("/s/a.jsonl.zstd", Some("s1"), 100, 1_000, 2_000)
            .unwrap();
        let marks = store.scan_marks().unwrap();
        assert_eq!(
            marks["/s/a.jsonl.zstd"],
            ScanRecord {
                size: 100,
                mtime_ms: 1_000
            }
        );
        store
            .record_scan("/s/a.jsonl.zstd", Some("s1"), 200, 3_000, 4_000)
            .unwrap();
        let marks = store.scan_marks().unwrap();
        assert_eq!(
            marks["/s/a.jsonl.zstd"],
            ScanRecord {
                size: 200,
                mtime_ms: 3_000
            }
        );
        store.token_clear().unwrap();
        assert!(store.scan_marks().unwrap().is_empty());
        assert_eq!(store.token_event_count().unwrap(), 0);
    }
}
