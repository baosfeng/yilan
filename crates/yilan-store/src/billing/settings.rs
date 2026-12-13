//! 键值设置（`setting` 表）：沿用老键名 `billing.alerts.*` / `billing.usage.range.*`。
//!
//! 只有「读一行 / 写一行 / 按前缀扫」三种形态，业务解释留给编排层。

use rusqlite::{params, OptionalExtension};

use crate::Store;

impl Store {
    // ---- 键值设置（沿用老键名：billing.alerts.* 等） ----

    pub fn setting_get(&self, key: &str) -> rusqlite::Result<Option<String>> {
        self.lock()?
            .query_row("SELECT value FROM setting WHERE key = ?1", [key], |row| {
                row.get(0)
            })
            .optional()
    }

    pub fn setting_set(&self, key: &str, value: &str) -> rusqlite::Result<()> {
        self.lock()?.execute(
            "INSERT INTO setting (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    pub fn setting_delete(&self, key: &str) -> rusqlite::Result<bool> {
        let removed = self
            .lock()?
            .execute("DELETE FROM setting WHERE key = ?1", [key])?;
        Ok(removed > 0)
    }

    /// 前缀查询（提醒偏好按实例 / 窗口种类聚合读取）。
    pub fn settings_with_prefix(&self, prefix: &str) -> rusqlite::Result<Vec<(String, String)>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT key, value FROM setting WHERE substr(key, 1, length(?1)) = ?1
             ORDER BY key ASC",
        )?;
        let rows = stmt.query_map([prefix], |row| Ok((row.get(0)?, row.get(1)?)))?;
        rows.collect()
    }
}
