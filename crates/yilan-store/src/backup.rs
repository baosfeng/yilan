//! 整库备份与合并导入（M12.1）。
//!
//! - `all_rows`：导出用的全量行；
//! - `backup_to`：`VACUUM INTO` 落一份一致的 .db 快照（WAL 下也安全，不需要停写）；
//! - `import_rows`：单事务合并导入，按 content_hash 去重，任一失败整批回滚。

use std::collections::HashSet;
use std::path::Path;

use rusqlite::{params, OptionalExtension};

use yilan_core::clipboard::ClipRow;

use crate::{row_from, Store, COLUMNS, ORDER_BY};

/// 合并导入统计：`skipped` 含本地已有同哈希与包内重复。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ImportStats {
    pub imported: i64,
    pub skipped: i64,
}

impl Store {
    /// 全量行（导出用）：收藏优先 + 时间倒序，与列表同序。
    pub fn all_rows(&self) -> rusqlite::Result<Vec<ClipRow>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(&format!(
            "SELECT {COLUMNS} FROM clipboard_items WHERE deleted_at IS NULL ORDER BY {ORDER_BY}"
        ))?;
        let rows = stmt.query_map([], row_from)?;
        rows.collect()
    }

    /// 备份到指定文件；目标目录不存在时自动建。目标已存在由调用方保证唯一。
    pub fn backup_to(&self, path: &Path) -> rusqlite::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|err| {
                rusqlite::Error::SqliteFailure(
                    rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_CANTOPEN),
                    Some(format!("创建备份目录失败 {err}")),
                )
            })?;
        }
        let target = path.to_string_lossy().into_owned();
        self.lock()?.execute("VACUUM INTO ?1", [&target])?;
        Ok(())
    }

    /// 单事务合并导入：hash 命中（本地或本批）跳过；id 冲突换新 UUID。
    /// 任一插入失败返回 Err，事务整体回滚，不留半批。
    pub fn import_rows(&self, rows: &[ClipRow]) -> rusqlite::Result<ImportStats> {
        let mut conn = self.lock()?;
        let tx = conn.transaction()?;
        let mut stats = ImportStats::default();
        let mut seen: HashSet<String> = HashSet::new();
        for row in rows {
            if row.content_hash.trim().is_empty() {
                return Err(rusqlite::Error::InvalidParameterName(
                    "导入条目缺少 content_hash".to_string(),
                ));
            }
            if !seen.insert(row.content_hash.clone()) {
                stats.skipped += 1;
                continue;
            }
            let exists: Option<i64> = tx
                .query_row(
                    "SELECT 1 FROM clipboard_items WHERE content_hash = ?1",
                    [&row.content_hash],
                    |row| row.get(0),
                )
                .optional()?;
            if exists.is_some() {
                stats.skipped += 1;
                continue;
            }
            let id = if row.id.trim().is_empty() {
                uuid::Uuid::new_v4().to_string()
            } else {
                let taken: Option<String> = tx
                    .query_row(
                        "SELECT id FROM clipboard_items WHERE id = ?1",
                        [&row.id],
                        |row| row.get(0),
                    )
                    .optional()?;
                match taken {
                    Some(_) => uuid::Uuid::new_v4().to_string(),
                    None => row.id.clone(),
                }
            };
            tx.execute(
                "INSERT INTO clipboard_items
                   (id, kind, text, preview, image_path, image_width, image_height, content_hash,
                    source_bundle_id, source_app_name, copy_count, is_pinned, created_at, pinned_at,
                    stack_position, truncated, rtf, html, rtf_dropped, ocr_text, ocr_state, is_secret)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, NULL, ?15,
                         ?16, ?17, ?18, ?19, ?20, ?21)",
                params![
                    id,
                    row.kind.as_str(),
                    row.text,
                    row.preview,
                    row.image_file,
                    row.image_width,
                    row.image_height,
                    row.content_hash,
                    row.source_bundle_id,
                    row.source_app_name,
                    row.copy_count,
                    row.is_pinned as i64,
                    row.created_at,
                    row.pinned_at,
                    row.truncated as i64,
                    row.rtf,
                    row.html,
                    row.rtf_dropped as i64,
                    row.ocr_text,
                    row.ocr_state.as_str(),
                    row.is_secret as i64,
                ],
            )?;
            stats.imported += 1;
        }
        tx.commit()?;
        Ok(stats)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};
    use yilan_core::clipboard::ClipKind;

    fn temp_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|value| value.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("yilan-clip-store-{tag}-{nanos}"));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn row(id: &str, hash: &str, text: &str) -> ClipRow {
        ClipRow {
            id: id.to_string(),
            kind: ClipKind::Text,
            text: Some(text.to_string()),
            preview: text.to_string(),
            image_file: None,
            image_width: None,
            image_height: None,
            content_hash: hash.to_string(),
            source_bundle_id: Some("com.apple.Terminal".to_string()),
            source_app_name: Some("Terminal".to_string()),
            copy_count: 2,
            is_pinned: false,
            created_at: 100.0,
            pinned_at: None,
            stack_position: None,
            truncated: false,
            rtf: None,
            html: None,
            rtf_dropped: false,
            ocr_text: None,
            ocr_state: yilan_core::clipboard::OcrState::None,
            is_secret: false,
            sort_order: None,
            edited_at: None,
            tags: Vec::new(),
            collection_ids: Vec::new(),
        }
    }

    fn open(dir: &Path) -> Store {
        Store::open(&dir.join("clipboard.db")).expect("打开库")
    }

    #[test]
    fn all_rows_keeps_pinned_first() {
        let store = open(&temp_dir("all-rows"));
        store.upsert(&draft("h1", "a"), 10.0).unwrap();
        let row = store.upsert(&draft("h2", "b"), 20.0).unwrap();
        store.set_pinned(&row.id, true, 30.0).unwrap();
        let rows = store.all_rows().unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].content_hash, "h2");
    }

    fn draft(hash: &str, text: &str) -> yilan_core::clipboard::ClipDraft {
        yilan_core::clipboard::ClipDraft {
            kind: ClipKind::Text,
            text: Some(text.to_string()),
            preview: text.to_string(),
            image_file: None,
            image_width: None,
            image_height: None,
            content_hash: hash.to_string(),
            source_bundle_id: None,
            source_app_name: None,
            truncated: false,
            rtf: None,
            html: None,
            rtf_dropped: false,
        }
    }

    #[test]
    fn backup_snapshot_opens_with_same_rows() {
        let dir = temp_dir("backup");
        let store = open(&dir);
        store.upsert(&draft("h1", "a"), 10.0).unwrap();
        store.upsert(&draft("h2", "b"), 20.0).unwrap();
        let target = dir.join("backup-1.db");
        store.backup_to(&target).expect("备份");
        let restored = Store::open(&target).expect("打开备份");
        assert_eq!(restored.count().unwrap(), 2);
        assert_eq!(
            restored.schema_version().unwrap(),
            crate::LATEST_SCHEMA_VERSION
        );
    }

    #[test]
    fn import_merges_by_hash_and_is_idempotent() {
        let store = open(&temp_dir("merge"));
        store.upsert(&draft("h1", "local"), 10.0).unwrap();

        let stats = store
            .import_rows(&[row("a", "h1", "重复"), row("b", "h2", "新增")])
            .unwrap();
        assert_eq!(
            stats,
            ImportStats {
                imported: 1,
                skipped: 1
            }
        );
        assert_eq!(store.count().unwrap(), 2);
        // 原条目保留本地正文，不被导入覆盖
        assert_eq!(
            store.get_by_hash("h1").unwrap().unwrap().text.as_deref(),
            Some("local")
        );

        // 重复导入同一批：全部跳过，不产生重复条目
        let stats = store
            .import_rows(&[row("a", "h1", "重复"), row("b", "h2", "新增")])
            .unwrap();
        assert_eq!(
            stats,
            ImportStats {
                imported: 0,
                skipped: 2
            }
        );
        assert_eq!(store.count().unwrap(), 2);

        // 包内同哈希去重
        let stats = store
            .import_rows(&[row("c", "h3", "x"), row("d", "h3", "x2")])
            .unwrap();
        assert_eq!(
            stats,
            ImportStats {
                imported: 1,
                skipped: 1
            }
        );
        assert_eq!(store.count().unwrap(), 3);
    }

    #[test]
    fn id_collision_gets_fresh_id_and_keeps_both_rows() {
        let store = open(&temp_dir("id-collision"));
        store.upsert(&draft("h1", "local"), 10.0).unwrap();
        let local = store.get_by_hash("h1").unwrap().unwrap();

        let mut incoming = row(&local.id, "h2", "同 id 不同哈希");
        incoming.id = local.id.clone();
        let stats = store.import_rows(&[incoming]).unwrap();
        assert_eq!(stats.imported, 1);
        assert_eq!(store.count().unwrap(), 2);
        let imported = store.get_by_hash("h2").unwrap().unwrap();
        assert_ne!(imported.id, local.id);
    }

    #[test]
    fn failed_insert_rolls_back_whole_batch() {
        let store = open(&temp_dir("rollback"));
        store.upsert(&draft("h0", "已有"), 1.0).unwrap();

        let batch = vec![
            row("a", "h1", "第一条"),
            row("b", "h2", "第二条"),
            // 第三条缺哈希 → 事务内报错，前两条也必须回滚
            row("c", "  ", "坏数据"),
        ];
        assert!(store.import_rows(&batch).is_err());
        assert_eq!(store.count().unwrap(), 1, "整批不进，库里只剩原有条目");
        assert!(store.get_by_hash("h1").unwrap().is_none());
        assert!(store.get_by_hash("h2").unwrap().is_none());
    }

    #[test]
    fn import_preserves_pin_and_copy_count_but_not_stack() {
        let store = open(&temp_dir("fields"));
        let mut incoming = row("a", "h1", "置顶");
        incoming.is_pinned = true;
        incoming.pinned_at = Some(99.0);
        incoming.copy_count = 7;
        incoming.stack_position = Some(3);
        store.import_rows(&[incoming]).unwrap();
        let saved = store.get_by_hash("h1").unwrap().unwrap();
        assert!(saved.is_pinned);
        assert_eq!(saved.pinned_at, Some(99.0));
        assert_eq!(saved.copy_count, 7);
        assert_eq!(saved.stack_position, None);
    }
}
