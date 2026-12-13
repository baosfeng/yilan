//! 额度存储：schema v4（实例 / 凭据密文 / 提醒状态 / 快照缓存 / 键值设置）。
//!
//! 与剪贴板 / Token 共用 `clipboard.db`，迁移只增不删（见 docs/12-M5契约.md「存储」）。
//! 凭据只以 `enc:v1:` 密文落库：加解密由 [`SecretCipher`] 完成，本模块不接触明文以外的分支。

use rusqlite::{params, OptionalExtension};

use crate::secret::{self, SecretCipher};
use crate::Store;

/// schema v4：额度相关的五张表（字段名冻结）。
pub const V4: &str = r#"
CREATE TABLE IF NOT EXISTS billing_instance (
  instance_id TEXT PRIMARY KEY,
  kind_id     TEXT NOT NULL,
  title       TEXT NOT NULL,
  enabled     INTEGER NOT NULL DEFAULT 0,
  sort_order  INTEGER NOT NULL DEFAULT 0,
  created_at  INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS billing_credential (
  instance_id TEXT PRIMARY KEY REFERENCES billing_instance(instance_id) ON DELETE CASCADE,
  ciphertext  TEXT NOT NULL,
  updated_at  INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS billing_alert_state (
  instance_id TEXT NOT NULL,
  resource_id TEXT NOT NULL,
  state_json  TEXT NOT NULL,
  updated_at  INTEGER NOT NULL,
  PRIMARY KEY (instance_id, resource_id)
);
CREATE TABLE IF NOT EXISTS billing_cache (
  instance_id     TEXT PRIMARY KEY,
  balance_json    TEXT,
  usage_json      TEXT,
  last_success_ms INTEGER,
  error_kind      TEXT,
  error_text      TEXT
);
CREATE TABLE IF NOT EXISTS setting (
  key   TEXT PRIMARY KEY,
  value TEXT NOT NULL
);
"#;

pub mod settings;

pub fn migrate(conn: &rusqlite::Connection) -> rusqlite::Result<()> {
    conn.execute_batch(V4)
}

/// 历史明文凭据的键名沿用老项目，用于「先清明文、再写密文」。
pub fn legacy_credential_key(instance_id: &str) -> String {
    format!("billing.credential.{instance_id}")
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InstanceRecord {
    pub instance_id: String,
    pub kind_id: String,
    pub title: String,
    pub enabled: bool,
    pub sort_order: i64,
    pub created_at: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CredentialRecord {
    pub instance_id: String,
    pub ciphertext: String,
    pub updated_at: i64,
}

/// 单个 `instance.resource` 的提醒状态（JSON 由 `yilan-core` 定义，存储不解释）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AlertStateRecord {
    pub instance_id: String,
    pub resource_id: String,
    pub state_json: String,
    pub updated_at: i64,
}

/// 快照缓存：启动即显示 + 失败保留上次成功。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CacheRecord {
    pub instance_id: String,
    pub balance_json: Option<String>,
    pub usage_json: Option<String>,
    pub last_success_ms: Option<i64>,
    pub error_kind: Option<String>,
    pub error_text: Option<String>,
}

/// 凭据读取结果：解不开（换机 / 密钥文件丢）单独一档，调用方按「未配置」处理并记一条日志。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CredentialRead {
    Missing,
    Present(String),
    Unreadable,
}

impl Store {
    // ---- 实例 ----

    /// sort_order 升序（展示顺序的唯一来源）。
    pub fn list_instances(&self) -> rusqlite::Result<Vec<InstanceRecord>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT instance_id, kind_id, title, enabled, sort_order, created_at
             FROM billing_instance ORDER BY sort_order ASC, instance_id ASC",
        )?;
        let rows = stmt.query_map([], instance_from)?;
        rows.collect()
    }

    pub fn get_instance(&self, instance_id: &str) -> rusqlite::Result<Option<InstanceRecord>> {
        self.lock()?
            .query_row(
                "SELECT instance_id, kind_id, title, enabled, sort_order, created_at
                 FROM billing_instance WHERE instance_id = ?1",
                [instance_id],
                instance_from,
            )
            .optional()
    }

    /// 写入或覆盖一条实例（同 id 覆盖标题 / 顺序 / 启用位，不动 created_at）。
    pub fn upsert_instance(&self, record: &InstanceRecord) -> rusqlite::Result<()> {
        self.lock()?.execute(
            "INSERT INTO billing_instance
               (instance_id, kind_id, title, enabled, sort_order, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(instance_id) DO UPDATE SET
               kind_id = excluded.kind_id, title = excluded.title,
               enabled = excluded.enabled, sort_order = excluded.sort_order",
            params![
                record.instance_id,
                record.kind_id,
                record.title,
                record.enabled as i64,
                record.sort_order,
                record.created_at,
            ],
        )?;
        Ok(())
    }

    /// 缺行才插入（启动播种 9 家 provider 用；不覆盖用户已改的启用位 / 标题）。
    /// 返回是否真的新增。
    pub fn ensure_instance(&self, record: &InstanceRecord) -> rusqlite::Result<bool> {
        let added = self.lock()?.execute(
            "INSERT OR IGNORE INTO billing_instance
               (instance_id, kind_id, title, enabled, sort_order, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                record.instance_id,
                record.kind_id,
                record.title,
                record.enabled as i64,
                record.sort_order,
                record.created_at,
            ],
        )?;
        Ok(added > 0)
    }

    pub fn set_instance_enabled(&self, instance_id: &str, enabled: bool) -> rusqlite::Result<bool> {
        let changed = self.lock()?.execute(
            "UPDATE billing_instance SET enabled = ?2 WHERE instance_id = ?1",
            params![instance_id, enabled as i64],
        )?;
        Ok(changed > 0)
    }

    pub fn rename_instance(&self, instance_id: &str, title: &str) -> rusqlite::Result<bool> {
        let changed = self.lock()?.execute(
            "UPDATE billing_instance SET title = ?2 WHERE instance_id = ?1",
            params![instance_id, title],
        )?;
        Ok(changed > 0)
    }

    /// 删除实例：凭据走外键级联，缓存 / 提醒状态显式清理（无外键）。
    pub fn delete_instance(&self, instance_id: &str) -> rusqlite::Result<bool> {
        let mut conn = self.lock()?;
        let tx = conn.transaction()?;
        tx.execute(
            "DELETE FROM billing_cache WHERE instance_id = ?1",
            [instance_id],
        )?;
        tx.execute(
            "DELETE FROM billing_alert_state WHERE instance_id = ?1",
            [instance_id],
        )?;
        tx.execute(
            "DELETE FROM setting WHERE key = ?1",
            [legacy_credential_key(instance_id)],
        )?;
        let changed = tx.execute(
            "DELETE FROM billing_instance WHERE instance_id = ?1",
            [instance_id],
        )?;
        tx.commit()?;
        Ok(changed > 0)
    }

    /// 下一个排序位（追加到末尾）。
    pub fn next_sort_order(&self) -> rusqlite::Result<i64> {
        self.lock()?.query_row(
            "SELECT COALESCE(MAX(sort_order), -1) + 1 FROM billing_instance",
            [],
            |row| row.get(0),
        )
    }

    // ---- 凭据 ----

    /// 保存凭据：**先清明文残留、再写密文**，任一步失败整体回滚。
    ///
    /// 写入不以 `enabled` 为前提（「先填 Key 再开开关」必须生效）；实例行不存在才拒绝。
    pub fn set_credential(
        &self,
        cipher: &SecretCipher,
        instance_id: &str,
        plaintext: &str,
        now: i64,
    ) -> rusqlite::Result<bool> {
        let Some(ciphertext) = cipher.encrypt(plaintext) else {
            return Ok(false);
        };
        let mut conn = self.lock()?;
        let tx = conn.transaction()?;
        let exists: Option<i64> = tx
            .query_row(
                "SELECT 1 FROM billing_instance WHERE instance_id = ?1",
                [instance_id],
                |row| row.get(0),
            )
            .optional()?;
        if exists.is_none() {
            return Ok(false);
        }
        // 1) 先清历史明文，避免「明文与密文同时存在」的半写状态。
        tx.execute(
            "DELETE FROM setting WHERE key = ?1",
            [legacy_credential_key(instance_id)],
        )?;
        // 2) 再写密文。
        tx.execute(
            "INSERT INTO billing_credential (instance_id, ciphertext, updated_at)
             VALUES (?1, ?2, ?3)
             ON CONFLICT(instance_id) DO UPDATE SET
               ciphertext = excluded.ciphertext, updated_at = excluded.updated_at",
            params![instance_id, ciphertext, now],
        )?;
        tx.commit()?;
        Ok(true)
    }

    /// 读取凭据：历史明文就地加密回写（值不变）；解不开返回 `Unreadable`。
    pub fn credential(
        &self,
        cipher: &SecretCipher,
        instance_id: &str,
    ) -> rusqlite::Result<CredentialRead> {
        let Some(stored) = self.credential_ciphertext(instance_id)? else {
            return Ok(CredentialRead::Missing);
        };
        let Some((plaintext, needs_rewrite)) = cipher.open_value(&stored) else {
            return Ok(CredentialRead::Unreadable);
        };
        if needs_rewrite {
            let now = now_ms();
            if let Some(ciphertext) = cipher.encrypt(&plaintext) {
                self.lock()?.execute(
                    "INSERT INTO billing_credential (instance_id, ciphertext, updated_at)
                     VALUES (?1, ?2, ?3)
                     ON CONFLICT(instance_id) DO UPDATE SET
                       ciphertext = excluded.ciphertext, updated_at = excluded.updated_at",
                    params![instance_id, ciphertext, now],
                )?;
            }
        }
        Ok(CredentialRead::Present(plaintext))
    }

    /// 原始密文（测试与「sqlite3 直接查是密文」验收用）。
    pub fn credential_ciphertext(&self, instance_id: &str) -> rusqlite::Result<Option<String>> {
        self.lock()?
            .query_row(
                "SELECT ciphertext FROM billing_credential WHERE instance_id = ?1",
                [instance_id],
                |row| row.get(0),
            )
            .optional()
    }

    pub fn credential_record(
        &self,
        instance_id: &str,
    ) -> rusqlite::Result<Option<CredentialRecord>> {
        self.lock()?
            .query_row(
                "SELECT instance_id, ciphertext, updated_at
                 FROM billing_credential WHERE instance_id = ?1",
                [instance_id],
                |row| {
                    Ok(CredentialRecord {
                        instance_id: row.get(0)?,
                        ciphertext: row.get(1)?,
                        updated_at: row.get(2)?,
                    })
                },
            )
            .optional()
    }

    /// 清除凭据：密文行与历史明文键一起删，返回是否本来就有凭据。
    pub fn clear_credential(&self, instance_id: &str) -> rusqlite::Result<bool> {
        let mut conn = self.lock()?;
        let tx = conn.transaction()?;
        let removed = tx.execute(
            "DELETE FROM billing_credential WHERE instance_id = ?1",
            [instance_id],
        )?;
        let legacy = tx.execute(
            "DELETE FROM setting WHERE key = ?1",
            [legacy_credential_key(instance_id)],
        )?;
        tx.commit()?;
        Ok(removed > 0 || legacy > 0)
    }

    // ---- 提醒状态（跨启动去重靠它） ----

    pub fn save_alert_state(
        &self,
        instance_id: &str,
        resource_id: &str,
        state_json: &str,
        now: i64,
    ) -> rusqlite::Result<()> {
        self.lock()?.execute(
            "INSERT INTO billing_alert_state (instance_id, resource_id, state_json, updated_at)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(instance_id, resource_id) DO UPDATE SET
               state_json = excluded.state_json, updated_at = excluded.updated_at",
            params![instance_id, resource_id, state_json, now],
        )?;
        Ok(())
    }

    pub fn alert_states(&self, instance_id: &str) -> rusqlite::Result<Vec<AlertStateRecord>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT instance_id, resource_id, state_json, updated_at
             FROM billing_alert_state WHERE instance_id = ?1 ORDER BY resource_id ASC",
        )?;
        let rows = stmt.query_map([instance_id], |row| {
            Ok(AlertStateRecord {
                instance_id: row.get(0)?,
                resource_id: row.get(1)?,
                state_json: row.get(2)?,
                updated_at: row.get(3)?,
            })
        })?;
        rows.collect()
    }

    pub fn clear_alert_states(&self, instance_id: &str) -> rusqlite::Result<usize> {
        let removed = self.lock()?.execute(
            "DELETE FROM billing_alert_state WHERE instance_id = ?1",
            [instance_id],
        )?;
        Ok(removed)
    }

    // ---- 快照缓存 ----

    pub fn save_cache(&self, record: &CacheRecord) -> rusqlite::Result<()> {
        self.lock()?.execute(
            "INSERT INTO billing_cache
               (instance_id, balance_json, usage_json, last_success_ms, error_kind, error_text)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(instance_id) DO UPDATE SET
               balance_json = excluded.balance_json,
               usage_json = excluded.usage_json,
               last_success_ms = excluded.last_success_ms,
               error_kind = excluded.error_kind,
               error_text = excluded.error_text",
            params![
                record.instance_id,
                record.balance_json,
                record.usage_json,
                record.last_success_ms,
                record.error_kind,
                record.error_text,
            ],
        )?;
        Ok(())
    }

    /// 只更新失败信息，保留上次成功的余额（契约「失败保留上次成功数据」）。
    pub fn set_cache_error(
        &self,
        instance_id: &str,
        error_kind: Option<&str>,
        error_text: Option<&str>,
    ) -> rusqlite::Result<()> {
        self.lock()?.execute(
            "INSERT INTO billing_cache (instance_id, error_kind, error_text)
             VALUES (?1, ?2, ?3)
             ON CONFLICT(instance_id) DO UPDATE SET
               error_kind = excluded.error_kind, error_text = excluded.error_text",
            params![instance_id, error_kind, error_text],
        )?;
        Ok(())
    }

    pub fn cache(&self, instance_id: &str) -> rusqlite::Result<Option<CacheRecord>> {
        self.lock()?
            .query_row(
                "SELECT instance_id, balance_json, usage_json, last_success_ms,
                        error_kind, error_text
                 FROM billing_cache WHERE instance_id = ?1",
                [instance_id],
                cache_from,
            )
            .optional()
    }

    pub fn all_caches(&self) -> rusqlite::Result<Vec<CacheRecord>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT instance_id, balance_json, usage_json, last_success_ms,
                    error_kind, error_text FROM billing_cache ORDER BY instance_id ASC",
        )?;
        let rows = stmt.query_map([], cache_from)?;
        rows.collect()
    }
}

fn instance_from(row: &rusqlite::Row<'_>) -> rusqlite::Result<InstanceRecord> {
    Ok(InstanceRecord {
        instance_id: row.get(0)?,
        kind_id: row.get(1)?,
        title: row.get(2)?,
        enabled: row.get::<_, i64>(3)? != 0,
        sort_order: row.get(4)?,
        created_at: row.get(5)?,
    })
}

fn cache_from(row: &rusqlite::Row<'_>) -> rusqlite::Result<CacheRecord> {
    Ok(CacheRecord {
        instance_id: row.get(0)?,
        balance_json: row.get(1)?,
        usage_json: row.get(2)?,
        last_success_ms: row.get(3)?,
        error_kind: row.get(4)?,
        error_text: row.get(5)?,
    })
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0)
}

/// `secret` 前缀的再导出，方便组合根只依赖本模块。
pub use secret::PREFIX as CIPHERTEXT_PREFIX;

#[cfg(test)]
mod tests;
