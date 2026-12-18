//! 剪贴板 SQLite 存储层：连接、迁移阶梯、CRUD / 搜索 / 栈。
//!
//! core 保持零 IO；本 crate 只依赖 rusqlite 与 core 模型。
//! 所有方法都返回 Result，命令层负责降级为 null / 空数组。

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use rusqlite::{params, Connection, OptionalExtension, Row};
use yilan_core::clipboard::{
    normalize_collection_name, normalize_tags, preview_text, sha256_hex, CapacityEntry,
    ClipCollection, ClipDraft, ClipKind, ClipLinkMeta, ClipPinTo, ClipRow, ClipSettings,
    ClipSnippet, ClipSnippetInput, ClipSortMode, ClipSource, ClipTag, OcrState, TEXT_MAX_BYTES,
};

pub mod backup;
pub mod billing;
pub mod cipher;
pub mod history;
pub mod lock;
pub mod secret;
pub mod token;

pub use backup::ImportStats;
pub use token::ScanRecord;

/// 来源过滤条件（占位符 ?2）：NULL = 不过滤；空串 = 只看空来源；否则按 bundle id。
///
/// 用 COALESCE 把 NULL 与空串归一，避免历史行（NULL）与显式空串分裂成两组。
const SOURCE_PREDICATE: &str = "(?2 IS NULL\n                 OR (?2 = '' AND COALESCE(source_bundle_id, '') = '')\n                 OR source_bundle_id = ?2)";

pub const LATEST_SCHEMA_VERSION: i64 = 13;

/// 最近删除保留期：7 天（秒）。软删后 7 天内可恢复，之后由清扫线程物理删除。
pub const TRASH_RETENTION_SECS: f64 = 7.0 * 24.0 * 3600.0;

const COLUMNS: &str = "id, kind, text, preview, image_path, image_width, image_height, \
     content_hash, source_bundle_id, source_app_name, copy_count, is_pinned, created_at, \
     pinned_at, stack_position, truncated, rtf, html, rtf_dropped, sort_order, edited_at, \
     ocr_text, ocr_state, first_copied_at, is_secret";

/// 列表 / 搜索默认排序（M12.5 / M12.7）：收藏优先 → 手动排序 → 时间倒序。
const ORDER_BY: &str = "is_pinned DESC, (sort_order IS NULL) ASC, sort_order ASC, created_at DESC";

/// 排序模式白名单（M16.2 · G3 + M16.4 · G13）：只返回静态串，绝不拼接用户输入。
///
/// 优先级：置顶（收藏 is_pinned）组方向由 pinTo 决定 > 手动 sort_order（仅 lastCopiedAt 生效）
/// > 模式 > created_at DESC。pinTo=bottom 时置顶项排最后，组内次序不变。
fn order_by(sort: ClipSortMode, pin_to: ClipPinTo) -> &'static str {
    match (sort, pin_to) {
        (ClipSortMode::LastCopiedAt, ClipPinTo::Top) => ORDER_BY,
        (ClipSortMode::LastCopiedAt, ClipPinTo::Bottom) => {
            "is_pinned ASC, (sort_order IS NULL) ASC, sort_order ASC, created_at DESC"
        }
        (ClipSortMode::FirstCopiedAt, ClipPinTo::Top) => {
            "is_pinned DESC, first_copied_at ASC, created_at DESC, id ASC"
        }
        (ClipSortMode::FirstCopiedAt, ClipPinTo::Bottom) => {
            "is_pinned ASC, first_copied_at ASC, created_at DESC, id ASC"
        }
        (ClipSortMode::NumberOfCopies, ClipPinTo::Top) => {
            "is_pinned DESC, copy_count DESC, created_at DESC, id ASC"
        }
        (ClipSortMode::NumberOfCopies, ClipPinTo::Bottom) => {
            "is_pinned ASC, copy_count DESC, created_at DESC, id ASC"
        }
    }
}

/// 标签过滤：?6 = 标签名（大小写不敏感），NULL = 不过滤。
const TAG_PREDICATE: &str =
    "(?6 IS NULL OR EXISTS (SELECT 1 FROM clip_item_tags it JOIN clip_tags t \
     ON t.id = it.tag_id WHERE it.item_id = clipboard_items.id \
     AND t.name = ?6 COLLATE NOCASE))";

/// 集合过滤：?7 = 集合 id，NULL = 不过滤。
const COLLECTION_PREDICATE: &str = "(?7 IS NULL OR EXISTS (SELECT 1 FROM clip_collection_items ci \
     WHERE ci.item_id = clipboard_items.id AND ci.collection_id = ?7))";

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

const V6_TABLES: &str = r#"
CREATE TABLE IF NOT EXISTS clip_tags (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  name TEXT NOT NULL COLLATE NOCASE UNIQUE
);
CREATE TABLE IF NOT EXISTS clip_item_tags (
  item_id TEXT NOT NULL REFERENCES clipboard_items(id) ON DELETE CASCADE,
  tag_id INTEGER NOT NULL REFERENCES clip_tags(id) ON DELETE CASCADE,
  PRIMARY KEY (item_id, tag_id)
);
CREATE INDEX IF NOT EXISTS idx_clip_item_tags_tag ON clip_item_tags(tag_id);
CREATE TABLE IF NOT EXISTS clip_collections (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  name TEXT NOT NULL COLLATE NOCASE UNIQUE,
  sort_order INTEGER NOT NULL DEFAULT 0,
  created_at REAL NOT NULL
);
CREATE TABLE IF NOT EXISTS clip_collection_items (
  collection_id INTEGER NOT NULL REFERENCES clip_collections(id) ON DELETE CASCADE,
  item_id TEXT NOT NULL REFERENCES clipboard_items(id) ON DELETE CASCADE,
  added_at REAL NOT NULL,
  PRIMARY KEY (collection_id, item_id)
);
CREATE INDEX IF NOT EXISTS idx_clip_collection_items_item ON clip_collection_items(item_id);
CREATE TABLE IF NOT EXISTS clip_snippets (
  id TEXT PRIMARY KEY,
  name TEXT NOT NULL,
  body TEXT NOT NULL,
  created_at REAL NOT NULL,
  updated_at REAL NOT NULL,
  use_count INTEGER NOT NULL DEFAULT 0,
  last_used_at REAL
);
CREATE INDEX IF NOT EXISTS idx_clipboard_sort ON clipboard_items(is_pinned DESC, sort_order, created_at DESC);
CREATE INDEX IF NOT EXISTS idx_clipboard_deleted ON clipboard_items(deleted_at);
"#;

pub struct Store {
    conn: Mutex<Option<Connection>>,
    path: Option<PathBuf>,
    key: Mutex<Option<[u8; 32]>>,
    encrypted: AtomicBool,
}

/// 连接守卫：锁定 / `close()` 后返回「已锁定」错误（Deref 只在 lock() 确认 Some 后构造）。
pub struct ConnGuard<'a> {
    guard: std::sync::MutexGuard<'a, Option<Connection>>,
}

impl std::ops::Deref for ConnGuard<'_> {
    type Target = Connection;

    fn deref(&self) -> &Connection {
        self.guard.as_ref().expect("lock() 已确认连接存在")
    }
}

impl std::ops::DerefMut for ConnGuard<'_> {
    fn deref_mut(&mut self) -> &mut Connection {
        self.guard.as_mut().expect("lock() 已确认连接存在")
    }
}

/// 编辑文本条目的结果（M12.7）：命令层映射为 ClipEditResult，库层不拼 UI 错误。
#[derive(Debug, PartialEq)]
pub enum EditOutcome {
    Edited(Box<ClipRow>),
    NotFound,
    NotText,
    Empty,
    Duplicate,
}

fn sqlite_error(code: i32, message: &str) -> rusqlite::Error {
    rusqlite::Error::SqliteFailure(rusqlite::ffi::Error::new(code), Some(message.to_string()))
}

fn locked_error() -> rusqlite::Error {
    sqlite_error(rusqlite::ffi::SQLITE_LOCKED, "剪贴板数据库已锁定")
}

fn encrypted_error() -> rusqlite::Error {
    sqlite_error(
        rusqlite::ffi::SQLITE_NOTADB,
        "剪贴板数据库已加密，需要口令解锁",
    )
}

fn wal_path(path: &Path) -> PathBuf {
    PathBuf::from(format!("{}-wal", path.display()))
}

fn shm_path(path: &Path) -> PathBuf {
    PathBuf::from(format!("{}-shm", path.display()))
}

fn ensure_parent(path: &Path) -> rusqlite::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|err| {
            sqlite_error(rusqlite::ffi::SQLITE_CANTOPEN, &format!("建目录失败 {err}"))
        })?;
    }
    Ok(())
}

/// 以原始 key（`x'hex'`）打开 SQLCipher 连接；错 key 在第一次查询时失败。
fn open_keyed(path: &Path, key: &[u8; 32]) -> rusqlite::Result<Connection> {
    let conn = Connection::open(path)?;
    conn.execute_batch(&format!("PRAGMA key = \"{}\";", cipher::db_key_expr(key)))?;
    let _: i64 = conn.query_row("SELECT count(*) FROM sqlite_master", [], |row| row.get(0))?;
    Ok(conn)
}

fn open_conn(path: &Path, key: Option<&[u8; 32]>) -> rusqlite::Result<Connection> {
    match key {
        Some(key) => open_keyed(path, key),
        None => {
            if cipher::is_encrypted_db(path) {
                return Err(encrypted_error());
            }
            Connection::open(path)
        }
    }
}

impl Store {
    /// 打开明文库；文件是加密库时返回「已加密」错误（桌面层改用 `open_locked`）。
    pub fn open(path: &Path) -> rusqlite::Result<Self> {
        ensure_parent(path)?;
        if cipher::is_encrypted_db(path) {
            return Err(encrypted_error());
        }
        let conn = Connection::open(path)?;
        Self::from_parts(conn, Some(path.to_path_buf()), None, false)
    }

    /// 直接用 32 字节原始 key 打开加密库（CLI / 测试）；错 key 返回 SQLite NOTADB。
    pub fn open_encrypted(path: &Path, key: &[u8; 32]) -> rusqlite::Result<Self> {
        ensure_parent(path)?;
        let conn = open_conn(path, Some(key))?;
        Self::from_parts(conn, Some(path.to_path_buf()), Some(*key), true)
    }

    /// 加密库的锁定态：不建连接、不持 key；解锁后 `unlock_with_key` 重建连接。
    pub fn open_locked(path: &Path) -> Self {
        Self {
            conn: Mutex::new(None),
            path: Some(path.to_path_buf()),
            key: Mutex::new(None),
            encrypted: AtomicBool::new(true),
        }
    }

    pub fn open_in_memory() -> rusqlite::Result<Self> {
        Self::from_connection(Connection::open_in_memory()?)
    }

    /// 只读打开（CLI 用）：不 migrate、不建文件、不写任何 PRAGMA；旧库缺表时查询返回 Err。
    pub fn open_readonly(path: &Path) -> rusqlite::Result<Self> {
        let conn = Connection::open_with_flags(
            path,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        let _ = conn.busy_timeout(std::time::Duration::from_millis(500));
        Ok(Self {
            conn: Mutex::new(Some(conn)),
            path: Some(path.to_path_buf()),
            key: Mutex::new(None),
            encrypted: AtomicBool::new(false),
        })
    }

    pub fn from_connection(conn: Connection) -> rusqlite::Result<Self> {
        Self::from_parts(conn, None, None, false)
    }

    fn from_parts(
        conn: Connection,
        path: Option<PathBuf>,
        key: Option<[u8; 32]>,
        encrypted: bool,
    ) -> rusqlite::Result<Self> {
        let mut conn = conn;
        configure(&conn)?;
        migrate(&mut conn)?;
        Ok(Self {
            conn: Mutex::new(Some(conn)),
            path,
            key: Mutex::new(key),
            encrypted: AtomicBool::new(encrypted),
        })
    }


    /// 库文件是否处于加密模式（锁定态也为 true）。
    pub fn is_encrypted(&self) -> bool {
        self.encrypted.load(Ordering::Relaxed)
    }

    /// 库文件路径（内存库为 None）。
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// 连接是否已就绪（加密库锁定后为 false）。
    pub fn is_open(&self) -> bool {
        self.conn
            .lock()
            .map(|guard| guard.is_some())
            .unwrap_or(false)
    }

    /// 解锁加密库：用 key 建连接、校验、跑迁移阶梯。错 key / 非加密库返回错误。
    pub fn unlock_with_key(&self, key: &[u8; 32]) -> rusqlite::Result<()> {
        let Some(path) = self.path.as_deref() else {
            return Err(rusqlite::Error::InvalidQuery);
        };
        let mut conn = open_conn(path, Some(key))?;
        configure(&conn)?;
        migrate(&mut conn)?;
        *self
            .conn
            .lock()
            .map_err(|_| rusqlite::Error::InvalidQuery)? = Some(conn);
        *self.key.lock().map_err(|_| rusqlite::Error::InvalidQuery)? = Some(*key);
        self.encrypted.store(true, Ordering::Relaxed);
        Ok(())
    }

    /// 锁定：checkpoint 后丢弃连接与 key（锁定时内存里不留密钥）。
    pub fn close(&self) {
        let taken = match self.conn.lock() {
            Ok(mut guard) => guard.take(),
            Err(_) => None,
        };
        if let Some(conn) = taken {
            let _: rusqlite::Result<i64> =
                conn.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |row| row.get(0));
            drop(conn);
        }
        if let Ok(mut key) = self.key.lock() {
            *key = None;
        }
    }

    /// 整库重封装：导出到临时库（`new_key`：Some=加密 / None=明文）→ 校验 → 旧库改名备份 → 原子换入。
    /// 返回旧库备份路径（`clipboard-pre-encrypt-*.db` / `pre-rekey` / `pre-decrypt`）。
    /// 迁移前不修改旧库；任一步失败恢复旧库与原连接。
    pub fn rewrap(&self, new_key: Option<&[u8; 32]>) -> rusqlite::Result<PathBuf> {
        let Some(path) = self.path.clone() else {
            return Err(rusqlite::Error::InvalidQuery);
        };
        let old_key = self.key.lock().ok().and_then(|slot| *slot);
        let old_encrypted = self.is_encrypted();
        let expected_version = self.schema_version()?;
        let file_name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| "clipboard.db".to_string());
        let temp = path.with_file_name(format!(".{file_name}.rewrap-{}.tmp", uuid::Uuid::new_v4()));
        let target_expr = match new_key {
            Some(key) => cipher::db_key_expr(key),
            None => String::new(),
        };
        {
            let conn = self.lock()?;
            let exported = (|| -> rusqlite::Result<()> {
                conn.execute(
                    "ATTACH DATABASE ?1 AS rewrap_target KEY ?2",
                    params![temp.to_string_lossy(), target_expr],
                )?;
                conn.query_row("SELECT sqlcipher_export('rewrap_target')", [], |_| Ok(()))?;
                // sqlcipher_export 只搬 schema + 数据，user_version 要自己带过去。
                conn.execute_batch(&format!(
                    "PRAGMA rewrap_target.user_version = {expected_version};"
                ))?;
                conn.execute_batch("DETACH DATABASE rewrap_target")?;
                Ok(())
            })();
            if let Err(err) = exported {
                let _ = conn.execute_batch("DETACH DATABASE rewrap_target");
                let _ = std::fs::remove_file(&temp);
                return Err(err);
            }
        }
        let exported_version = (|| -> rusqlite::Result<i64> {
            let conn = open_conn(&temp, new_key)?;
            conn.query_row("PRAGMA user_version", [], |row| row.get(0))
        })();
        let verified = match exported_version {
            Ok(version) if version == expected_version => {
                cipher::is_encrypted_db(&temp) == new_key.is_some()
            }
            _ => false,
        };
        if !verified {
            let _ = std::fs::remove_file(&temp);
            return Err(sqlite_error(
                rusqlite::ffi::SQLITE_NOTADB,
                "加密导出校验失败，旧库保持原样",
            ));
        }
        let label = match (old_encrypted, new_key.is_some()) {
            (false, true) => "pre-encrypt",
            (true, false) => "pre-decrypt",
            _ => "pre-rekey",
        };
        let backup = cipher::backup_path(&path, label);
        // 旧连接先 checkpoint 再丢弃；旧 WAL/SHM 随旧库一起作废。
        self.close();
        let _ = std::fs::remove_file(wal_path(&path));
        let _ = std::fs::remove_file(shm_path(&path));
        if std::fs::rename(&path, &backup).is_err() {
            let _ = std::fs::remove_file(&temp);
            let _ = self.restore_connection(old_key, old_encrypted);
            return Err(sqlite_error(
                rusqlite::ffi::SQLITE_CANTOPEN,
                "备份旧库失败，已回退",
            ));
        }
        if std::fs::rename(&temp, &path).is_err() {
            let _ = std::fs::rename(&backup, &path);
            let _ = self.restore_connection(old_key, old_encrypted);
            return Err(sqlite_error(
                rusqlite::ffi::SQLITE_CANTOPEN,
                "换入新库失败，已回退",
            ));
        }
        let opened = open_conn(&path, new_key).and_then(|mut conn| {
            configure(&conn)?;
            migrate(&mut conn)?;
            Ok(conn)
        });
        match opened {
            Ok(conn) => {
                if let Ok(mut guard) = self.conn.lock() {
                    *guard = Some(conn);
                }
                if let Ok(mut slot) = self.key.lock() {
                    *slot = new_key.copied();
                }
                self.encrypted.store(new_key.is_some(), Ordering::Relaxed);
                Ok(backup)
            }
            Err(err) => {
                let _ = std::fs::remove_file(&path);
                let _ = std::fs::rename(&backup, &path);
                let _ = self.restore_connection(old_key, old_encrypted);
                Err(err)
            }
        }
    }

    fn restore_connection(
        &self,
        old_key: Option<[u8; 32]>,
        old_encrypted: bool,
    ) -> rusqlite::Result<()> {
        let Some(path) = self.path.as_deref() else {
            return Ok(());
        };
        let mut conn = open_conn(path, old_key.as_ref())?;
        configure(&conn)?;
        migrate(&mut conn)?;
        *self
            .conn
            .lock()
            .map_err(|_| rusqlite::Error::InvalidQuery)? = Some(conn);
        *self.key.lock().map_err(|_| rusqlite::Error::InvalidQuery)? = old_key;
        self.encrypted.store(old_encrypted, Ordering::Relaxed);
        Ok(())
    }

    /// 只读打开（M16.4 · G10 CLI）：不建目录、不迁移、不写库（不设 WAL 等 pragma）。
    /// 文件必须已存在；schema 过旧 / 损坏时后续 SELECT 返回错误，由调用方映射退出码。
    /// 加密库不走这里（需要口令解锁；见 CLI `open_cli_store`）。
    pub fn open_read_only(path: &Path) -> rusqlite::Result<Self> {
        let conn = Connection::open_with_flags(
            path,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        Ok(Self {
            conn: Mutex::new(Some(conn)),
            path: Some(path.to_path_buf()),
            key: Mutex::new(None),
            encrypted: AtomicBool::new(false),
        })
    }

    fn lock(&self) -> rusqlite::Result<ConnGuard<'_>> {
        let guard = self
            .conn
            .lock()
            .map_err(|_| rusqlite::Error::InvalidQuery)?;
        if guard.is_none() {
            return Err(locked_error());
        }
        Ok(ConnGuard { guard })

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
                rtf, html, rtf_dropped, first_copied_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, 1, 0, ?11, ?12, ?13, ?14, ?15, ?11)
             ON CONFLICT(content_hash) DO UPDATE SET
               copy_count = clipboard_items.copy_count + 1,
               created_at = excluded.created_at,
               deleted_at = NULL,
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
        let row = hydrate_row(&tx, row)?;
        tx.commit()?;
        Ok(row)
    }

    /// OCR 队列认领（M16.1）：仅图片且状态为 none / failed 时置 pending，返回是否抢到。
    pub fn claim_ocr(&self, id: &str) -> rusqlite::Result<bool> {
        let conn = self.lock()?;
        let changed = conn.execute(
            "UPDATE clipboard_items SET ocr_state = 'pending'
             WHERE id = ?1 AND kind = 'image' AND ocr_state IN ('none', 'failed')",
            [id],
        )?;
        Ok(changed == 1)
    }

    /// 回写 OCR 结果：done + 文本（None = 没有识别到文字）。
    pub fn finish_ocr(&self, id: &str, ocr_text: Option<&str>) -> rusqlite::Result<bool> {
        let conn = self.lock()?;
        let changed = conn.execute(
            "UPDATE clipboard_items SET ocr_text = ?2, ocr_state = 'done' WHERE id = ?1",
            params![id, ocr_text],
        )?;
        Ok(changed == 1)
    }

    /// 标记识别失败：不写文本、不清空既有文本。
    pub fn fail_ocr(&self, id: &str) -> rusqlite::Result<bool> {
        let conn = self.lock()?;
        let changed = conn.execute(
            "UPDATE clipboard_items SET ocr_state = 'failed' WHERE id = ?1",
            [id],
        )?;
        Ok(changed == 1)
    }

    /// 入队失败（队列已满）时回滚认领：pending → none。
    pub fn release_ocr_claim(&self, id: &str) -> rusqlite::Result<usize> {
        let conn = self.lock()?;
        conn.execute(
            "UPDATE clipboard_items SET ocr_state = 'none' WHERE id = ?1 AND ocr_state = 'pending'",
            [id],
        )
    }

    /// 启动时清理崩溃遗留的 pending（进程内队列态），返回清理条数。
    pub fn reset_stale_ocr(&self) -> rusqlite::Result<usize> {
        let conn = self.lock()?;
        conn.execute(
            "UPDATE clipboard_items SET ocr_state = 'none' WHERE ocr_state = 'pending'",
            [],
        )
    }

    /// 敏感标记（M16.4 · G8）：仅未删除行可标记；返回更新后的行。
    pub fn set_secret(&self, id: &str, secret: bool) -> rusqlite::Result<Option<ClipRow>> {
        let conn = self.lock()?;
        let changed = conn.execute(
            "UPDATE clipboard_items SET is_secret = ?1 WHERE id = ?2 AND deleted_at IS NULL",
            params![secret as i64, id],
        )?;
        if changed == 0 {
            return Ok(None);
        }
        let row = conn.query_row(
            &format!("SELECT {COLUMNS} FROM clipboard_items WHERE id = ?1"),
            [id],
            row_from,
        )?;
        Ok(Some(hydrate_row(&conn, row)?))
    }

    /// 链接预览缓存读取（M16.4 · G6）：不存在返回 None；新鲜度由调用方按 TTL 判断。
    pub fn get_url_meta(&self, content_hash: &str) -> rusqlite::Result<Option<ClipLinkMeta>> {
        let conn = self.lock()?;
        conn.query_row(
            "SELECT content_hash, url, title, site, icon, image, fetched_at, status\n             FROM clip_url_meta WHERE content_hash = ?1",
            [content_hash],
            url_meta_from,
        )
        .optional()
    }

    /// 链接预览缓存写入 / 覆盖（M16.4 · G6）。
    pub fn put_url_meta(&self, meta: &ClipLinkMeta) -> rusqlite::Result<()> {
        self.lock()?.execute(
            "INSERT INTO clip_url_meta
               (content_hash, url, title, site, icon, image, fetched_at, status)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT(content_hash) DO UPDATE SET
               url = excluded.url,
               title = excluded.title,
               site = excluded.site,
               icon = excluded.icon,
               image = excluded.image,
               fetched_at = excluded.fetched_at,
               status = excluded.status",
            params![
                meta.content_hash,
                meta.url,
                meta.title,
                meta.site,
                meta.icon,
                meta.image,
                meta.fetched_at,
                meta.status,
            ],
        )?;
        Ok(())
    }

    pub fn get(&self, id: &str) -> rusqlite::Result<Option<ClipRow>> {
        let conn = self.lock()?;
        let row = conn
            .query_row(
                &format!("SELECT {COLUMNS} FROM clipboard_items WHERE id = ?1"),
                [id],
                row_from,
            )
            .optional()?;
        row.map(|row| hydrate_row(&conn, row)).transpose()
    }

    pub fn get_by_hash(&self, hash: &str) -> rusqlite::Result<Option<ClipRow>> {
        let conn = self.lock()?;
        let row = conn
            .query_row(
                &format!("SELECT {COLUMNS} FROM clipboard_items WHERE content_hash = ?1"),
                [hash],
                row_from,
            )
            .optional()?;
        row.map(|row| hydrate_row(&conn, row)).transpose()
    }

    /// 列表：类型 / 来源 / 收藏 / 标签 / 集合全部走后端 SQL，条件 AND 叠加。
    /// 收藏优先 + 手动排序 + 时间倒序；先过滤再 LIMIT，收藏不受 200 条窗口影响。
    #[allow(clippy::too_many_arguments)]
    pub fn list(
        &self,
        kind: Option<ClipKind>,
        source: Option<&str>,
        pinned: Option<bool>,
        tag: Option<&str>,
        collection: Option<i64>,
        limit: i64,
        offset: i64,
    ) -> rusqlite::Result<Vec<ClipRow>> {
        self.list_sorted(
            kind,
            source,
            pinned,
            tag,
            collection,
            ClipSortMode::LastCopiedAt,
            ClipPinTo::Top,
            limit,
            offset,
        )
    }

    /// 列表 + 排序模式（M16.2 · G3）+ 置顶项位置（M16.4 · G13）；过滤条件与 list 相同，
    /// ORDER BY 走静态白名单：pinTo 决定置顶组在最前（top）或最后（bottom）。
    #[allow(clippy::too_many_arguments)]
    pub fn list_sorted(
        &self,
        kind: Option<ClipKind>,
        source: Option<&str>,
        pinned: Option<bool>,
        tag: Option<&str>,
        collection: Option<i64>,
        sort: ClipSortMode,
        pin_to: ClipPinTo,
        limit: i64,
        offset: i64,
    ) -> rusqlite::Result<Vec<ClipRow>> {
        let kind = kind.map(|value| value.as_str().to_string());
        let pinned = pinned.map(|value| value as i64);
        let conn = self.lock()?;
        let mut stmt = conn.prepare(&format!(
            "SELECT {COLUMNS} FROM clipboard_items
             WHERE (?1 IS NULL OR kind = ?1)
               AND {SOURCE_PREDICATE}
               AND deleted_at IS NULL
               AND (?5 IS NULL OR is_pinned = ?5)
               AND {TAG_PREDICATE}
               AND {COLLECTION_PREDICATE}
             ORDER BY {}
             LIMIT ?3 OFFSET ?4",
            order_by(sort, pin_to)
        ))?;
        let mapped = stmt.query_map(
            params![kind, source, limit, offset, pinned, tag, collection],
            row_from,
        )?;
        let rows: Vec<ClipRow> = mapped.collect::<rusqlite::Result<Vec<_>>>()?;
        hydrate_rows(&conn, rows)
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
             WHERE deleted_at IS NULL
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

    /// SQL LIKE 预筛：摘要 / 正文 / 来源 App + 与列表相同的过滤条件（收藏 / 标签 / 集合）。
    #[allow(clippy::too_many_arguments)]
    pub fn search_candidates(
        &self,
        query: &str,
        kind: Option<ClipKind>,
        source: Option<&str>,
        pinned: Option<bool>,
        tag: Option<&str>,
        collection: Option<i64>,
        limit: i64,
    ) -> rusqlite::Result<Vec<ClipRow>> {
        let kind = kind.map(|value| value.as_str().to_string());
        let pinned = pinned.map(|value| value as i64);
        let pattern = yilan_core::clipboard::like_pattern(query);
        let conn = self.lock()?;
        let mut stmt = conn.prepare(&format!(
            "SELECT {COLUMNS} FROM clipboard_items
             WHERE (?1 IS NULL OR kind = ?1)
               AND {SOURCE_PREDICATE}
               AND deleted_at IS NULL
               AND (?5 IS NULL OR is_pinned = ?5)
               AND {TAG_PREDICATE}
               AND {COLLECTION_PREDICATE}
               AND (preview LIKE ?3 ESCAPE '\\'
                    OR COALESCE(text, '') LIKE ?3 ESCAPE '\\'
                    OR COALESCE(source_app_name, '') LIKE ?3 ESCAPE '\\')
             ORDER BY {ORDER_BY}
             LIMIT ?4"
        ))?;
        let mapped = stmt.query_map(
            params![kind, source, pattern, limit, pinned, tag, collection],
            row_from,
        )?;
        let rows: Vec<ClipRow> = mapped.collect::<rusqlite::Result<Vec<_>>>()?;
        hydrate_rows(&conn, rows)
    }

    pub fn set_pinned(
        &self,
        id: &str,
        pinned: bool,
        now: f64,
    ) -> rusqlite::Result<Option<ClipRow>> {
        let pinned_at = pinned.then_some(now);
        let changed = self.lock()?.execute(
            "UPDATE clipboard_items SET is_pinned = ?2, pinned_at = ?3 WHERE id = ?1 AND deleted_at IS NULL",
            params![id, pinned as i64, pinned_at],
        )?;
        if changed == 0 {
            return Ok(None);
        }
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

    /// 清空：软删未删除条目（M12.7），返回被移入最近删除的行。
    /// 图片文件不在这里回收：最近删除期间仍可恢复，物理删除时才回收。
    pub fn clear(&self, keep_pinned: bool, now: f64) -> rusqlite::Result<Vec<ClipRow>> {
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
                "SELECT {COLUMNS} FROM clipboard_items WHERE deleted_at IS NULL AND {filter}"
            ))?;
            let mapped = stmt.query_map([], row_from)?;
            for row in mapped {
                rows.push(row?);
            }
        }
        tx.execute(
            &format!(
                "UPDATE clipboard_items SET deleted_at = ?1, is_pinned = 0, pinned_at = NULL, \
                 stack_position = NULL WHERE deleted_at IS NULL AND {filter}"
            ),
            [now],
        )?;
        tx.commit()?;
        Ok(rows)
    }

    pub fn count(&self) -> rusqlite::Result<i64> {
        self.lock()?.query_row(
            "SELECT COUNT(*) FROM clipboard_items WHERE deleted_at IS NULL",
            [],
            |row| row.get(0),
        )
    }

    /// 非收藏条目（清理决策的输入）。
    pub fn non_pinned(&self) -> rusqlite::Result<Vec<ClipRow>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(&format!(
            "SELECT {COLUMNS} FROM clipboard_items
             WHERE is_pinned = 0 AND deleted_at IS NULL ORDER BY created_at DESC"
        ))?;
        let rows = stmt.query_map([], row_from)?;
        rows.collect()
    }

    /// 正文总字节数（容量统计用）。
    pub fn text_bytes(&self) -> rusqlite::Result<i64> {
        self.lock()?.query_row(
            "SELECT COALESCE(SUM(LENGTH(CAST(text AS BLOB))), 0)
             FROM clipboard_items WHERE text IS NOT NULL AND deleted_at IS NULL",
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
             WHERE stack_position IS NOT NULL AND deleted_at IS NULL ORDER BY stack_position ASC",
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
                "SELECT stack_position FROM clipboard_items WHERE id = ?1 AND deleted_at IS NULL",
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
                 WHERE stack_position IS NOT NULL AND deleted_at IS NULL ORDER BY stack_position ASC LIMIT 1",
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

    // ---- M12.5 标签 / 集合 ----

    /// 整组替换标签：归一、去重、清掉没有任何关联的旧标签；只接受未删除条目。
    pub fn set_tags(&self, id: &str, tags: &[String]) -> rusqlite::Result<Option<ClipRow>> {
        let normalized = normalize_tags(tags.iter().map(String::as_str));
        let mut conn = self.lock()?;
        let tx = conn.transaction()?;
        let exists: Option<i64> = tx
            .query_row(
                "SELECT 1 FROM clipboard_items WHERE id = ?1 AND deleted_at IS NULL",
                [id],
                |row| row.get(0),
            )
            .optional()?;
        if exists.is_none() {
            return Ok(None);
        }
        tx.execute("DELETE FROM clip_item_tags WHERE item_id = ?1", [id])?;
        for tag in &normalized {
            tx.execute("INSERT OR IGNORE INTO clip_tags(name) VALUES (?1)", [tag])?;
            let tag_id: i64 = tx.query_row(
                "SELECT id FROM clip_tags WHERE name = ?1 COLLATE NOCASE",
                [tag],
                |row| row.get(0),
            )?;
            tx.execute(
                "INSERT OR IGNORE INTO clip_item_tags(item_id, tag_id) VALUES (?1, ?2)",
                params![id, tag_id],
            )?;
        }
        tx.execute(
            "DELETE FROM clip_tags WHERE id NOT IN (SELECT tag_id FROM clip_item_tags)",
            [],
        )?;
        tx.commit()?;
        drop(conn);
        self.get(id)
    }

    /// 标签聚合：只算未删除条目；按条数倒序、名字升序。
    pub fn tag_facets(&self) -> rusqlite::Result<Vec<ClipTag>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT t.name AS name, COUNT(*) AS count
             FROM clip_tags t
             JOIN clip_item_tags it ON it.tag_id = t.id
             JOIN clipboard_items i ON i.id = it.item_id AND i.deleted_at IS NULL
             GROUP BY t.id
             ORDER BY count DESC, t.name COLLATE NOCASE ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(ClipTag {
                name: row.get("name")?,
                count: row.get("count")?,
            })
        })?;
        rows.collect()
    }

    /// 集合列表（带未删除条目数）。
    pub fn collections(&self) -> rusqlite::Result<Vec<ClipCollection>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT c.id, c.name, c.created_at, COUNT(i.id) AS count
             FROM clip_collections c
             LEFT JOIN clip_collection_items ci ON ci.collection_id = c.id
             LEFT JOIN clipboard_items i ON i.id = ci.item_id AND i.deleted_at IS NULL
             GROUP BY c.id
             ORDER BY c.sort_order ASC, c.id ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(ClipCollection {
                id: row.get("id")?,
                name: row.get("name")?,
                count: row.get("count")?,
                created_at: row.get("created_at")?,
            })
        })?;
        rows.collect()
    }

    fn collection_by_id(conn: &Connection, id: i64) -> rusqlite::Result<Option<ClipCollection>> {
        conn.query_row(
            "SELECT c.id, c.name, c.created_at,
                    (SELECT COUNT(*) FROM clip_collection_items ci
                       JOIN clipboard_items i ON i.id = ci.item_id
                      WHERE ci.collection_id = c.id AND i.deleted_at IS NULL) AS count
             FROM clip_collections c WHERE c.id = ?1",
            [id],
            |row| {
                Ok(ClipCollection {
                    id: row.get("id")?,
                    name: row.get("name")?,
                    count: row.get("count")?,
                    created_at: row.get("created_at")?,
                })
            },
        )
        .optional()
    }

    /// 新建（id=None）或改名（id=Some）；非法 / 不存在 / 重名返回 None（重名是 Err，命令层降级）。
    pub fn save_collection(
        &self,
        id: Option<i64>,
        name: &str,
        now: f64,
    ) -> rusqlite::Result<Option<ClipCollection>> {
        let Some(name) = normalize_collection_name(name) else {
            return Ok(None);
        };
        let conn = self.lock()?;
        let target = match id {
            Some(existing) => {
                let changed = conn.execute(
                    "UPDATE clip_collections SET name = ?2 WHERE id = ?1",
                    params![existing, name],
                )?;
                if changed == 0 {
                    return Ok(None);
                }
                existing
            }
            None => {
                conn.execute(
                    "INSERT INTO clip_collections(name, sort_order, created_at)
                     VALUES (?1, COALESCE((SELECT MAX(sort_order) + 1 FROM clip_collections), 0), ?2)",
                    params![name, now],
                )?;
                conn.last_insert_rowid()
            }
        };
        Self::collection_by_id(&conn, target)
    }

    /// 删除集合只删集合与关联，不删条目。
    pub fn delete_collection(&self, id: i64) -> rusqlite::Result<bool> {
        let changed = self
            .lock()?
            .execute("DELETE FROM clip_collections WHERE id = ?1", [id])?;
        Ok(changed > 0)
    }

    /// 整组替换条目所属集合；不存在的集合 id 忽略。
    pub fn set_collections(
        &self,
        id: &str,
        collection_ids: &[i64],
        now: f64,
    ) -> rusqlite::Result<Option<ClipRow>> {
        let mut conn = self.lock()?;
        let tx = conn.transaction()?;
        let exists: Option<i64> = tx
            .query_row(
                "SELECT 1 FROM clipboard_items WHERE id = ?1 AND deleted_at IS NULL",
                [id],
                |row| row.get(0),
            )
            .optional()?;
        if exists.is_none() {
            return Ok(None);
        }
        tx.execute("DELETE FROM clip_collection_items WHERE item_id = ?1", [id])?;
        for collection in collection_ids {
            tx.execute(
                "INSERT OR IGNORE INTO clip_collection_items(collection_id, item_id, added_at)
                 SELECT id, ?1, ?2 FROM clip_collections WHERE id = ?3",
                params![id, now, collection],
            )?;
        }
        tx.commit()?;
        drop(conn);
        self.get(id)
    }

    // ---- M12.7 编辑 / 排序 / 批量 / 最近删除 ----

    /// 编辑文本条目：重算 hash / preview；hash 变化时清掉与旧正文不匹配的富格式；
    /// created_at / copy_count / 收藏 / 栈 / 标签 / 集合不变。
    pub fn edit_text(&self, id: &str, raw: &str, now: f64) -> rusqlite::Result<EditOutcome> {
        let Some(row) = self.get(id)? else {
            return Ok(EditOutcome::NotFound);
        };
        if row.kind != ClipKind::Text {
            return Ok(EditOutcome::NotText);
        }
        let (text, truncated) = yilan_core::clipboard::normalize_text(raw, TEXT_MAX_BYTES);
        if text.trim().is_empty() {
            return Ok(EditOutcome::Empty);
        }
        let hash = sha256_hex(text.as_bytes());
        let preview = preview_text(&text);
        let changed = hash != row.content_hash;
        let mut conn = self.lock()?;
        let tx = conn.transaction()?;
        let active: Option<i64> = tx
            .query_row(
                "SELECT 1 FROM clipboard_items WHERE id = ?1 AND deleted_at IS NULL",
                [id],
                |row| row.get(0),
            )
            .optional()?;
        if active.is_none() {
            return Ok(EditOutcome::NotFound);
        }
        let duplicate: Option<String> = tx
            .query_row(
                "SELECT id FROM clipboard_items WHERE content_hash = ?1 AND id <> ?2",
                params![hash, id],
                |row| row.get(0),
            )
            .optional()?;
        if duplicate.is_some() {
            return Ok(EditOutcome::Duplicate);
        }
        if changed {
            tx.execute(
                "UPDATE clipboard_items SET text = ?2, preview = ?3, content_hash = ?4,
                 truncated = ?5, rtf = NULL, html = NULL, rtf_dropped = 0, edited_at = ?6
                 WHERE id = ?1",
                params![id, text, preview, hash, truncated as i64, now],
            )?;
        } else {
            tx.execute(
                "UPDATE clipboard_items SET edited_at = ?2 WHERE id = ?1",
                params![id, now],
            )?;
        }
        tx.commit()?;
        drop(conn);
        match self.get(id)? {
            Some(row) => Ok(EditOutcome::Edited(Box::new(row))),
            None => Ok(EditOutcome::NotFound),
        }
    }

    /// 拖拽排序：按给定 id 顺序写 sort_order = 0..n-1；忽略不存在 / 已删除的 id。
    pub fn reorder(&self, ids: &[String]) -> rusqlite::Result<usize> {
        let mut conn = self.lock()?;
        let tx = conn.transaction()?;
        let mut changed = 0usize;
        for (index, id) in ids.iter().enumerate() {
            changed += tx.execute(
                "UPDATE clipboard_items SET sort_order = ?2 WHERE id = ?1 AND deleted_at IS NULL",
                params![id, index as i64],
            )?;
        }
        tx.commit()?;
        Ok(changed)
    }

    /// 软删（多选 / 单条删除共用）：移入最近删除，清收藏与栈位，保留标签集合与图片文件。
    pub fn soft_delete(&self, ids: &[String], now: f64) -> rusqlite::Result<Vec<ClipRow>> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let mut conn = self.lock()?;
        let tx = conn.transaction()?;
        let mut rows = Vec::new();
        for id in ids {
            let row: Option<ClipRow> = tx
                .query_row(
                    &format!(
                        "SELECT {COLUMNS} FROM clipboard_items WHERE id = ?1 AND deleted_at IS NULL"
                    ),
                    [id],
                    row_from,
                )
                .optional()?;
            if let Some(row) = row {
                tx.execute(
                    "UPDATE clipboard_items SET deleted_at = ?2, is_pinned = 0, pinned_at = NULL, \
                     stack_position = NULL WHERE id = ?1",
                    params![id, now],
                )?;
                rows.push(row);
            }
        }
        tx.commit()?;
        Ok(rows)
    }

    /// 最近删除列表（deleted_at 倒序）。
    pub fn trash_rows(&self, limit: i64) -> rusqlite::Result<Vec<ClipRow>> {
        if limit <= 0 {
            return Ok(Vec::new());
        }
        let conn = self.lock()?;
        let mut stmt = conn.prepare(&format!(
            "SELECT {COLUMNS} FROM clipboard_items WHERE deleted_at IS NOT NULL
             ORDER BY deleted_at DESC LIMIT ?1"
        ))?;
        let mapped = stmt.query_map([limit], row_from)?;
        let rows: Vec<ClipRow> = mapped.collect::<rusqlite::Result<Vec<_>>>()?;
        hydrate_rows(&conn, rows)
    }

    /// 从最近删除恢复，返回恢复条数。
    pub fn restore(&self, ids: &[String]) -> rusqlite::Result<usize> {
        let mut conn = self.lock()?;
        let tx = conn.transaction()?;
        let mut changed = 0usize;
        for id in ids {
            changed += tx.execute(
                "UPDATE clipboard_items SET deleted_at = NULL WHERE id = ?1 AND deleted_at IS NOT NULL",
                [id],
            )?;
        }
        tx.commit()?;
        Ok(changed)
    }

    /// 物理清空最近删除：cutoff=None 清全部；Some(t) 只清 deleted_at < t 的行。
    /// 返回被删的行，调用方据此回收图片文件。
    pub fn purge_trash(&self, cutoff: Option<f64>) -> rusqlite::Result<Vec<ClipRow>> {
        let mut conn = self.lock()?;
        let tx = conn.transaction()?;
        let mut rows = Vec::new();
        {
            let mut stmt = tx.prepare(&format!(
                "SELECT {COLUMNS} FROM clipboard_items WHERE deleted_at IS NOT NULL
                 AND (?1 IS NULL OR deleted_at < ?1)"
            ))?;
            let mapped = stmt.query_map([cutoff], row_from)?;
            for row in mapped {
                rows.push(row?);
            }
        }
        tx.execute(
            "DELETE FROM clipboard_items WHERE deleted_at IS NOT NULL AND (?1 IS NULL OR deleted_at < ?1)",
            [cutoff],
        )?;
        tx.commit()?;
        Ok(rows)
    }

    /// 批量收藏 / 取消收藏，返回实际变化条数。
    pub fn set_pinned_many(
        &self,
        ids: &[String],
        pinned: bool,
        now: f64,
    ) -> rusqlite::Result<usize> {
        let mut conn = self.lock()?;
        let tx = conn.transaction()?;
        let mut changed = 0usize;
        let pinned_at = pinned.then_some(now);
        for id in ids {
            changed += tx.execute(
                "UPDATE clipboard_items SET is_pinned = ?2, pinned_at = ?3
                 WHERE id = ?1 AND deleted_at IS NULL",
                params![id, pinned as i64, pinned_at],
            )?;
        }
        tx.commit()?;
        Ok(changed)
    }

    // ---- M12.6 片段 ----

    pub fn snippets(&self) -> rusqlite::Result<Vec<ClipSnippet>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT id, name, body, created_at, updated_at, use_count
             FROM clip_snippets ORDER BY created_at ASC, id ASC",
        )?;
        let rows = stmt.query_map([], snippet_from)?;
        rows.collect()
    }

    pub fn snippet_get(&self, id: &str) -> rusqlite::Result<Option<ClipSnippet>> {
        self.lock()?
            .query_row(
                "SELECT id, name, body, created_at, updated_at, use_count
             FROM clip_snippets WHERE id = ?1",
                [id],
                snippet_from,
            )
            .optional()
    }

    pub fn snippet_save(
        &self,
        input: &ClipSnippetInput,
        now: f64,
    ) -> rusqlite::Result<Option<ClipSnippet>> {
        let name = input.name.trim();
        let body = input.body.as_str();
        if name.is_empty()
            || name.chars().count() > 60
            || body.trim().is_empty()
            || body.len() > TEXT_MAX_BYTES
        {
            return Ok(None);
        }
        let conn = self.lock()?;
        if let Some(id) = input
            .id
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
        {
            let changed = conn.execute(
                "UPDATE clip_snippets SET name = ?2, body = ?3, updated_at = ?4 WHERE id = ?1",
                params![id, name, body, now],
            )?;
            if changed == 0 {
                return Ok(None);
            }
            return conn
                .query_row(
                    "SELECT id, name, body, created_at, updated_at, use_count
                     FROM clip_snippets WHERE id = ?1",
                    [id],
                    snippet_from,
                )
                .optional();
        }
        let id = uuid::Uuid::new_v4().to_string();
        conn.execute(
            "INSERT INTO clip_snippets (id, name, body, created_at, updated_at, use_count)
             VALUES (?1, ?2, ?3, ?4, ?4, 0)",
            params![id, name, body, now],
        )?;
        conn.query_row(
            "SELECT id, name, body, created_at, updated_at, use_count
             FROM clip_snippets WHERE id = ?1",
            [id],
            snippet_from,
        )
        .optional()
    }

    pub fn snippet_delete(&self, id: &str) -> rusqlite::Result<bool> {
        let changed = self
            .lock()?
            .execute("DELETE FROM clip_snippets WHERE id = ?1", [id])?;
        Ok(changed > 0)
    }

    /// 粘贴成功后计数（use_count + 1、last_used_at = now）。
    pub fn snippet_mark_used(&self, id: &str, now: f64) -> rusqlite::Result<Option<ClipSnippet>> {
        let conn = self.lock()?;
        let changed = conn.execute(
            "UPDATE clip_snippets SET use_count = use_count + 1, last_used_at = ?2 WHERE id = ?1",
            params![id, now],
        )?;
        if changed == 0 {
            return Ok(None);
        }
        conn.query_row(
            "SELECT id, name, body, created_at, updated_at, use_count
             FROM clip_snippets WHERE id = ?1",
            [id],
            snippet_from,
        )
        .optional()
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
    if version < 6 {
        let tx = conn.transaction()?;
        // 标签 / 集合 / 片段 / 编辑 / 拖拽排序 / 最近删除（M12.5–12.7）：全部是加法。
        for (column, ddl) in [
            (
                "sort_order",
                "ALTER TABLE clipboard_items ADD COLUMN sort_order INTEGER;",
            ),
            (
                "edited_at",
                "ALTER TABLE clipboard_items ADD COLUMN edited_at REAL;",
            ),
            (
                "deleted_at",
                "ALTER TABLE clipboard_items ADD COLUMN deleted_at REAL;",
            ),
        ] {
            if !has_column(&tx, "clipboard_items", column)? {
                tx.execute_batch(ddl)?;
            }
        }
        tx.execute_batch(V6_TABLES)?;
        tx.pragma_update(None, "user_version", 6)?;
        tx.commit()?;
    }
    if version < 7 {
        let tx = conn.transaction()?;
        // 系统指标历史（M13.9）：只新增 system_metric_samples，不改旧表 / 旧行。
        history::migrate(&tx)?;
        tx.pragma_update(None, "user_version", 7)?;
        tx.commit()?;
        version = 7;
    }
    if version < 8 {
        let tx = conn.transaction()?;
        // 图片 OCR 入库（M16.1）：加法列，历史行 ocr_text=NULL / ocr_state=none。
        for (column, ddl) in [
            (
                "ocr_text",
                "ALTER TABLE clipboard_items ADD COLUMN ocr_text TEXT;",
            ),
            (
                "ocr_state",
                "ALTER TABLE clipboard_items ADD COLUMN ocr_state TEXT NOT NULL DEFAULT 'none';",
            ),
        ] {
            if !has_column(&tx, "clipboard_items", column)? {
                tx.execute_batch(ddl)?;
            }
        }
        tx.pragma_update(None, "user_version", 8)?;
        tx.commit()?;
    }
    if version < 9 {
        let tx = conn.transaction()?;
        // 首次复制时间（M16.2 · G3）：旧行回填 created_at，重复复制不改。
        if !has_column(&tx, "clipboard_items", "first_copied_at")? {
            tx.execute_batch("ALTER TABLE clipboard_items ADD COLUMN first_copied_at REAL;")?;
        }
        tx.execute_batch(
            "UPDATE clipboard_items SET first_copied_at = created_at WHERE first_copied_at IS NULL;",
        )?;
        tx.pragma_update(None, "user_version", 9)?;
        tx.commit()?;
    }
    if version < 10 {
        let tx = conn.transaction()?;
        // 系统历史序列扩容（M16.3）：全部是加法可空列，旧行保持 NULL（曲线断线）。
        history::migrate(&tx)?;
        history::migrate_v10(&tx)?;
        tx.pragma_update(None, "user_version", 10)?;
        tx.commit()?;
        version = 10;
    }
    if version < 11 {
        let tx = conn.transaction()?;
        // 敏感标记 + 链接预览缓存（M16.4）：加法列 / 新表，全部幂等。
        if !has_column(&tx, "clipboard_items", "is_secret")? {
            tx.execute_batch(
                "ALTER TABLE clipboard_items ADD COLUMN is_secret INTEGER NOT NULL DEFAULT 0;",
            )?;
        }
        tx.execute_batch(
            "CREATE TABLE IF NOT EXISTS clip_url_meta (\n               content_hash TEXT PRIMARY KEY,\n               url TEXT NOT NULL,\n               title TEXT,\n               site TEXT,\n               icon TEXT,\n               image TEXT,\n               fetched_at REAL NOT NULL,\n               status TEXT NOT NULL DEFAULT 'ok'\n             );",
        )?;
        tx.pragma_update(None, "user_version", 11)?;
        tx.commit()?;
        version = 11;
    }
    if version < 12 {
        let tx = conn.transaction()?;
        // 逐路传感器历史（M16.4 · S7 / schema v12）：只新增 system_sensor_history 表 + 索引，不动旧表。
        history::migrate_v11(&tx)?;
        tx.pragma_update(None, "user_version", 12)?;
        tx.commit()?;
        version = 12;
    }
    if version < 13 {
        let tx = conn.transaction()?;
        // 进程级网络历史（M16.4 · S1 / schema v13）：只新增 network_history 表与索引，旧表 / 旧行不动。
        history::migrate_v12(&tx)?;
        tx.pragma_update(None, "user_version", 13)?;
        tx.commit()?;
    }
    Ok(())
}

pub(crate) fn has_column(conn: &Connection, table: &str, column: &str) -> rusqlite::Result<bool> {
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

fn url_meta_from(row: &Row<'_>) -> rusqlite::Result<ClipLinkMeta> {
    Ok(ClipLinkMeta {
        content_hash: row.get("content_hash")?,
        url: row.get("url")?,
        title: row.get("title")?,
        site: row.get("site")?,
        icon: row.get("icon")?,
        image: row.get("image")?,
        fetched_at: row.get("fetched_at")?,
        status: row.get("status")?,
    })
}

fn snippet_from(row: &Row<'_>) -> rusqlite::Result<ClipSnippet> {
    Ok(ClipSnippet {
        id: row.get("id")?,
        name: row.get("name")?,
        body: row.get("body")?,
        created_at: row.get("created_at")?,
        updated_at: row.get("updated_at")?,
        use_count: row.get("use_count")?,
    })
}

/// 给单行补标签（按名字升序）与集合 id（升序）。
fn hydrate_row(conn: &Connection, mut row: ClipRow) -> rusqlite::Result<ClipRow> {
    {
        let mut stmt = conn.prepare(
            "SELECT t.name FROM clip_item_tags it JOIN clip_tags t ON t.id = it.tag_id
             WHERE it.item_id = ?1 ORDER BY t.name COLLATE NOCASE ASC",
        )?;
        let tags = stmt.query_map([row.id.as_str()], |value| value.get::<_, String>(0))?;
        row.tags = tags.collect::<rusqlite::Result<Vec<String>>>()?;
    }
    {
        let mut stmt = conn.prepare(
            "SELECT collection_id FROM clip_collection_items
             WHERE item_id = ?1 ORDER BY collection_id ASC",
        )?;
        let ids = stmt.query_map([row.id.as_str()], |value| value.get::<_, i64>(0))?;
        row.collection_ids = ids.collect::<rusqlite::Result<Vec<i64>>>()?;
    }
    Ok(row)
}

fn hydrate_rows(conn: &Connection, rows: Vec<ClipRow>) -> rusqlite::Result<Vec<ClipRow>> {
    rows.into_iter().map(|row| hydrate_row(conn, row)).collect()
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
        ocr_text: row.get("ocr_text")?,
        ocr_state: OcrState::parse(&row.get::<_, String>("ocr_state")?).unwrap_or_default(),
        sort_order: row.get("sort_order")?,
        edited_at: row.get("edited_at")?,
        tags: Vec::new(),
        collection_ids: Vec::new(),
        is_secret: row.get::<_, i64>("is_secret")? != 0,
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
            .list(None, None, None, None, None, 10, 0)
            .unwrap()
            .into_iter()
            .map(|row| row.id)
            .collect();
        assert_eq!(ids, [b, c, a]);
        assert_eq!(
            store
                .list(Some(ClipKind::Image), None, None, None, None, 10, 0)
                .unwrap()
                .len(),
            0
        );
        assert_eq!(
            store
                .list(None, None, None, None, None, 1, 0)
                .unwrap()
                .len(),
            1
        );
        assert!(store
            .list(None, None, None, None, None, 0, 0)
            .unwrap()
            .is_empty());
        assert!(store
            .list(None, None, None, None, None, 10, 99)
            .unwrap()
            .is_empty());
    }

    #[test]
    fn search_escapes_like_metacharacters() {
        let store = Store::open_in_memory().unwrap();
        store.upsert(&draft("p1", "100%_ok"), 1.0).unwrap();
        store.upsert(&draft("p2", "100Xok"), 2.0).unwrap();
        let hits = store
            .search_candidates("100%_ok", None, None, None, None, None, 10)
            .unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].text.as_deref(), Some("100%_ok"));
        // 转义后的 % 是字面量，不会命中 100Xok
        let hits = store
            .search_candidates("%", None, None, None, None, None, 10)
            .unwrap();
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
        let deleted = store.clear(true, 500.0).unwrap();
        assert_eq!(deleted.len(), 2);
        let left = store.list(None, None, None, None, None, 10, 0).unwrap();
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

        let safari = store
            .list(None, Some("com.apple.Safari"), None, None, None, 10, 0)
            .unwrap();
        assert_eq!(safari.len(), 1);
        assert_eq!(safari[0].content_hash, "s1");

        // 只看空来源
        let unknown = store.list(None, Some(""), None, None, None, 10, 0).unwrap();
        assert_eq!(unknown.len(), 1);
        assert_eq!(unknown[0].content_hash, "u1");

        // 来源 + 类型组合：文本命中，图片没有
        assert_eq!(
            store
                .list(
                    Some(ClipKind::Text),
                    Some("com.apple.Safari"),
                    None,
                    None,
                    None,
                    10,
                    0
                )
                .unwrap()
                .len(),
            1
        );
        assert!(store
            .list(
                Some(ClipKind::Image),
                Some("com.apple.Safari"),
                None,
                None,
                None,
                10,
                0
            )
            .unwrap()
            .is_empty());

        // 不过滤 = 三条都在
        assert_eq!(
            store
                .list(None, None, None, None, None, 10, 0)
                .unwrap()
                .len(),
            3
        );

        // 搜索预筛也吃来源条件
        let hits = store
            .search_candidates(
                "alpha",
                None,
                Some("com.apple.Safari"),
                None,
                None,
                None,
                10,
            )
            .unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].content_hash, "s1");
        let hits = store
            .search_candidates("alpha", None, Some(""), None, None, None, 10)
            .unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].content_hash, "u1");
    }

    fn list_ids(store: &Store) -> Vec<String> {
        store
            .list(None, None, None, None, None, 1000, 0)
            .unwrap()
            .into_iter()
            .map(|row| row.id)
            .collect()
    }

    #[test]
    fn v6_migration_is_idempotent_and_adds_tables() {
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
        let version: i64 = conn
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        assert_eq!(version, LATEST_SCHEMA_VERSION);
        for column in ["sort_order", "edited_at", "deleted_at"] {
            assert!(
                has_column(&conn, "clipboard_items", column).unwrap(),
                "{column} 缺失"
            );
        }
        for table in [
            "clip_tags",
            "clip_item_tags",
            "clip_collections",
            "clip_collection_items",
            "clip_snippets",
        ] {
            let count: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = ?1",
                    [table],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(count, 1, "{table} 缺失");
        }
        let legacy: (Option<i64>, Option<f64>, Option<f64>) = conn
            .query_row(
                "SELECT sort_order, edited_at, deleted_at FROM clipboard_items WHERE id = 'legacy'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .unwrap();
        assert_eq!(legacy, (None, None, None));
        let before = schema_fingerprint(&conn);
        migrate(&mut conn).unwrap();
        assert_eq!(schema_fingerprint(&conn), before);
        let version: i64 = conn
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        assert_eq!(version, LATEST_SCHEMA_VERSION);
    }

    #[test]
    fn v6_upgrades_to_v7_with_history_table_and_is_idempotent() {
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
        // 模拟升级前的 v6 用户库：已有 v1–v6 全部对象，仅缺 v7 表、user_version=6。
        conn.execute_batch("DROP TABLE system_metric_samples;")
            .unwrap();
        conn.pragma_update(None, "user_version", 6).unwrap();
        migrate(&mut conn).unwrap();
        let version: i64 = conn
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        assert_eq!(version, LATEST_SCHEMA_VERSION);
        let table_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'system_metric_samples'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(table_count, 1, "v7 历史表缺失");
        // 旧库数据原样保留；二次迁移 schema 指纹不变。
        let legacy: String = conn
            .query_row(
                "SELECT text FROM clipboard_items WHERE id = 'legacy'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(legacy, "旧库内容");
        let before = schema_fingerprint(&conn);
        migrate(&mut conn).unwrap();
        assert_eq!(schema_fingerprint(&conn), before);
        let version: i64 = conn
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        assert_eq!(version, LATEST_SCHEMA_VERSION);
    }

    #[test]
    fn v7_upgrades_to_v8_with_ocr_columns_and_is_idempotent() {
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
        // 模拟升级前的 v7 用户库：已有 v1–v7 全部对象，仅缺 v8 的 OCR 两列。
        conn.execute_batch(
            "ALTER TABLE clipboard_items DROP COLUMN ocr_text;
             ALTER TABLE clipboard_items DROP COLUMN ocr_state;",
        )
        .unwrap();
        conn.pragma_update(None, "user_version", 7).unwrap();
        migrate(&mut conn).unwrap();
        let version: i64 = conn
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        assert_eq!(version, LATEST_SCHEMA_VERSION);
        assert!(has_column(&conn, "clipboard_items", "ocr_text").unwrap());
        assert!(has_column(&conn, "clipboard_items", "ocr_state").unwrap());
        let (state, text): (String, Option<String>) = conn
            .query_row(
                "SELECT ocr_state, ocr_text FROM clipboard_items WHERE id = 'legacy'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!(state, "none");
        assert_eq!(text, None);
        let before = schema_fingerprint(&conn);
        migrate(&mut conn).unwrap();
        assert_eq!(schema_fingerprint(&conn), before);
    }

    fn image_draft(hash: &str) -> ClipDraft {
        ClipDraft {
            kind: ClipKind::Image,
            text: None,
            preview: "图片".to_string(),
            image_file: Some(format!("{hash}.png")),
            image_width: Some(40),
            image_height: Some(30),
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
    fn ocr_claim_finish_fail_and_upsert_preserves_result() {
        let store = Store::open_in_memory().unwrap();
        let image = store.upsert(&image_draft("img-1"), 10.0).unwrap();
        assert_eq!(image.ocr_state, OcrState::None);
        assert_eq!(image.ocr_text, None);
        assert!(store.claim_ocr(&image.id).unwrap());
        assert!(!store.claim_ocr(&image.id).unwrap(), "pending 不重复认领");
        assert!(store.finish_ocr(&image.id, Some("发票 INV-2026")).unwrap());
        let row = store.get(&image.id).unwrap().unwrap();
        assert_eq!(row.ocr_state, OcrState::Done);
        assert_eq!(row.ocr_text.as_deref(), Some("发票 INV-2026"));
        assert!(!store.claim_ocr(&image.id).unwrap(), "done 不重跑");
        let again = store.upsert(&image_draft("img-1"), 20.0).unwrap();
        assert_eq!(again.ocr_state, OcrState::Done, "再复制不重置状态");
        assert_eq!(again.ocr_text.as_deref(), Some("发票 INV-2026"));

        let failed = store.upsert(&image_draft("img-2"), 30.0).unwrap();
        assert!(store.claim_ocr(&failed.id).unwrap());
        assert!(store.fail_ocr(&failed.id).unwrap());
        let row = store.get(&failed.id).unwrap().unwrap();
        assert_eq!(row.ocr_state, OcrState::Failed);
        assert_eq!(row.ocr_text, None, "失败不伪造文本");
        assert!(store.claim_ocr(&failed.id).unwrap(), "failed 可被再次入队");
        assert_eq!(store.release_ocr_claim(&failed.id).unwrap(), 1);
        assert_eq!(
            store.get(&failed.id).unwrap().unwrap().ocr_state,
            OcrState::None
        );

        let text = store.upsert(&draft("txt", "正文"), 40.0).unwrap();
        assert!(!store.claim_ocr(&text.id).unwrap(), "非图片不认领");

        assert!(store.claim_ocr(&failed.id).unwrap());
        assert_eq!(store.reset_stale_ocr().unwrap(), 1);
        assert_eq!(
            store.get(&failed.id).unwrap().unwrap().ocr_state,
            OcrState::None
        );
    }

    #[test]
    fn import_rows_keeps_ocr_fields() {
        let store = Store::open_in_memory().unwrap();
        let mut row = store.upsert(&image_draft("img-import"), 10.0).unwrap();
        row.ocr_text = Some("Invoice Number 42".to_string());
        row.ocr_state = OcrState::Done;
        let target = Store::open_in_memory().unwrap();
        let stats = target.import_rows(&[row]).unwrap();
        assert_eq!(stats.imported, 1);
        let imported = target.get_by_hash("img-import").unwrap().unwrap();
        assert_eq!(imported.ocr_state, OcrState::Done);
        assert_eq!(imported.ocr_text.as_deref(), Some("Invoice Number 42"));
    }

    #[test]
    fn tags_and_collections_combine_with_source_pinned_and_search() {
        let store = Store::open_in_memory().unwrap();
        let a = store
            .upsert(
                &sourced_draft("t1", "alpha", Some("com.apple.Safari"), Some("Safari")),
                10.0,
            )
            .unwrap();
        let b = store
            .upsert(
                &sourced_draft("t2", "beta", Some("com.apple.Safari"), Some("Safari")),
                20.0,
            )
            .unwrap();
        let c = store.upsert(&draft("t3", "gamma"), 30.0).unwrap();
        store.set_pinned(&b.id, true, 25.0).unwrap();
        let saved = store
            .set_tags(&a.id, &["work".into(), "#Rust".into(), " rust ".into()])
            .unwrap()
            .unwrap();
        assert_eq!(saved.tags, ["Rust", "work"]);
        store.set_tags(&b.id, &["work".into()]).unwrap();
        store.set_tags(&c.id, &["personal".into()]).unwrap();
        let col = store
            .save_collection(None, " 团队 ", 40.0)
            .unwrap()
            .unwrap();
        assert_eq!(col.name, "团队");
        store.set_collections(&a.id, &[col.id, 9999], 41.0).unwrap();
        store.set_collections(&b.id, &[col.id], 42.0).unwrap();
        // 标签大小写不敏感；收藏优先 → 手动排序（无）→ 时间倒序
        let work = store
            .list(None, None, None, Some("WORK"), None, 10, 0)
            .unwrap();
        assert_eq!(
            work.iter().map(|row| row.id.clone()).collect::<Vec<_>>(),
            [b.id.clone(), a.id.clone()]
        );
        // 类型 × 来源 × 收藏 × 标签 × 集合 全部 AND 叠加
        let hit = store
            .list(
                None,
                Some("com.apple.Safari"),
                Some(true),
                Some("work"),
                Some(col.id),
                10,
                0,
            )
            .unwrap();
        assert_eq!(hit.len(), 1);
        assert_eq!(hit[0].id, b.id);
        assert_eq!(hit[0].tags, ["work".to_string()]);
        assert_eq!(hit[0].collection_ids, [col.id]);
        assert!(store
            .list(None, None, Some(true), Some("personal"), None, 10, 0)
            .unwrap()
            .is_empty());
        assert_eq!(
            store
                .list(
                    Some(ClipKind::Text),
                    Some("com.apple.Safari"),
                    None,
                    None,
                    Some(col.id),
                    10,
                    0
                )
                .unwrap()
                .len(),
            2
        );
        // 搜索也吃标签 / 集合 / 收藏条件
        assert_eq!(
            store
                .search_candidates("alpha", None, None, None, Some("work"), None, 10)
                .unwrap()
                .len(),
            1
        );
        assert_eq!(
            store
                .search_candidates(
                    "beta",
                    None,
                    None,
                    Some(true),
                    Some("work"),
                    Some(col.id),
                    10
                )
                .unwrap()
                .len(),
            1
        );
        assert!(store
            .search_candidates("gamma", None, None, None, Some("work"), None, 10)
            .unwrap()
            .is_empty());
        let tags = store.tag_facets().unwrap();
        let work_tag = tags.iter().find(|tag| tag.name == "work").unwrap();
        assert_eq!(work_tag.count, 2);
        let rust = tags.iter().find(|tag| tag.name == "Rust").unwrap();
        assert_eq!(rust.count, 1);
        assert_eq!(store.collections().unwrap()[0].count, 2);
        // 整组替换：旧标签无关联后消失
        store.set_tags(&a.id, &["fresh".into()]).unwrap();
        let tags = store.tag_facets().unwrap();
        assert!(tags.iter().any(|tag| tag.name == "fresh"));
        assert_eq!(
            tags.iter()
                .find(|tag| tag.name == "Rust")
                .map(|tag| tag.count),
            None
        );
        // 集合改名 / 删除不删条目
        let renamed = store
            .save_collection(Some(col.id), "新团队", 50.0)
            .unwrap()
            .unwrap();
        assert_eq!(renamed.name, "新团队");
        assert_eq!(renamed.count, 2);
        assert!(store.delete_collection(col.id).unwrap());
        assert!(store.get(&a.id).unwrap().unwrap().collection_ids.is_empty());
        assert_eq!(store.count().unwrap(), 3);
    }

    #[test]
    fn pinned_filter_reaches_beyond_200_window() {
        let store = Store::open_in_memory().unwrap();
        let old = store
            .upsert(&draft("old-pin", "old favorite"), 1.0)
            .unwrap();
        store.set_pinned(&old.id, true, 2.0).unwrap();
        for index in 0..205 {
            let hash = format!("bulk-{index}");
            store
                .upsert(
                    &draft(&hash, &format!("bulk item {index}")),
                    100.0 + index as f64,
                )
                .unwrap();
        }
        let unpinned = store
            .list(None, None, Some(false), None, None, 1000, 0)
            .unwrap();
        assert_eq!(unpinned.len(), 205);
        let pinned = store
            .list(None, None, Some(true), None, None, 200, 0)
            .unwrap();
        assert_eq!(pinned.len(), 1);
        assert_eq!(pinned[0].id, old.id);
        let first_page = store.list(None, None, None, None, None, 200, 0).unwrap();
        assert_eq!(first_page.len(), 200);
        assert_eq!(first_page[0].id, old.id);
        assert_eq!(
            store
                .search_candidates("favorite", None, None, Some(true), None, None, 10)
                .unwrap()
                .len(),
            1
        );
        assert!(store
            .search_candidates("bulk", None, None, Some(true), None, None, 10)
            .unwrap()
            .is_empty());
    }

    #[test]
    fn editing_recomputes_hash_search_and_keeps_time_and_org() {
        let store = Store::open_in_memory().unwrap();
        let mut rich = draft("orig-hash", "旧正文 alpha");
        rich.rtf = Some(r"{\rtf1 old}".to_string());
        rich.html = Some("<p>old</p>".to_string());
        let saved = store.upsert(&rich, 10.0).unwrap();
        store.set_tags(&saved.id, &["t".to_string()]).unwrap();
        let edited = match store
            .edit_text(&saved.id, "新正文 beta\r\n第二行", 20.0)
            .unwrap()
        {
            EditOutcome::Edited(row) => *row,
            other => panic!("期望编辑成功：{other:?}"),
        };
        assert_eq!(edited.text.as_deref(), Some("新正文 beta\n第二行"));
        assert_eq!(
            edited.content_hash,
            yilan_core::clipboard::sha256_hex("新正文 beta\n第二行".as_bytes())
        );
        assert_eq!(edited.created_at, 10.0);
        assert_eq!(edited.edited_at, Some(20.0));
        assert!(edited.rtf.is_none());
        assert!(edited.html.is_none());
        assert!(!edited.rtf_dropped);
        assert_eq!(edited.tags, ["t".to_string()]);
        assert!(store
            .search_candidates("alpha", None, None, None, None, None, 10)
            .unwrap()
            .is_empty());
        let hits = store
            .search_candidates("beta", None, None, None, None, None, 10)
            .unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].id, saved.id);
        assert!(store.get_by_hash("orig-hash").unwrap().is_none());

        // hash 不变（只有归一层面的差异）：保留富格式，只刷新 edited_at
        let rich_hash = yilan_core::clipboard::sha256_hex("带格式".as_bytes());
        let mut rich2 = draft(&rich_hash, "带格式");
        rich2.rtf = Some(r"{\rtf1 keep}".to_string());
        let second = store.upsert(&rich2, 30.0).unwrap();
        let same = match store.edit_text(&second.id, "带格式", 40.0).unwrap() {
            EditOutcome::Edited(row) => *row,
            other => panic!("期望同 hash 编辑成功：{other:?}"),
        };
        assert_eq!(same.rtf.as_deref(), Some(r"{\rtf1 keep}"));
        assert_eq!(same.edited_at, Some(40.0));
        // 重复 hash 拒绝，不合并、不改库
        assert_eq!(
            store
                .edit_text(&second.id, "新正文 beta\n第二行", 50.0)
                .unwrap(),
            EditOutcome::Duplicate
        );
        assert_eq!(
            store.edit_text(&second.id, "  \n ", 60.0).unwrap(),
            EditOutcome::Empty
        );
        assert_eq!(
            store.edit_text("missing", "x", 60.0).unwrap(),
            EditOutcome::NotFound
        );
        let image = store
            .upsert(
                &ClipDraft {
                    kind: ClipKind::Image,
                    text: None,
                    preview: "img".to_string(),
                    image_file: Some("x.png".to_string()),
                    image_width: Some(1),
                    image_height: Some(1),
                    content_hash: "img-hash".to_string(),
                    source_bundle_id: None,
                    source_app_name: None,
                    truncated: false,
                    rtf: None,
                    html: None,
                    rtf_dropped: false,
                },
                70.0,
            )
            .unwrap();
        assert_eq!(
            store.edit_text(&image.id, "x", 80.0).unwrap(),
            EditOutcome::NotText
        );
    }

    #[test]
    fn soft_delete_restore_purge_and_recopy_revival() {
        let store = Store::open_in_memory().unwrap();
        let a = store.upsert(&draft("d1", "one"), 10.0).unwrap();
        let b = store.upsert(&draft("d2", "two"), 20.0).unwrap();
        let c = store.upsert(&draft("d3", "three"), 30.0).unwrap();
        store.set_pinned(&a.id, true, 11.0).unwrap();
        store.set_tags(&b.id, &["x".to_string()]).unwrap();
        let col = store.save_collection(None, "C", 1.0).unwrap().unwrap();
        store.set_collections(&b.id, &[col.id], 2.0).unwrap();

        assert_eq!(
            store
                .soft_delete(std::slice::from_ref(&a.id), 100.0)
                .unwrap()
                .len(),
            1
        );
        assert_eq!(
            store
                .soft_delete(&[b.id.clone(), "missing".into()], 200.0)
                .unwrap()
                .len(),
            1
        );
        assert_eq!(store.count().unwrap(), 1);
        assert_eq!(list_ids(&store), vec![c.id.clone()]);
        assert!(store
            .search_candidates("one", None, None, None, None, None, 10)
            .unwrap()
            .is_empty());
        assert!(store.tag_facets().unwrap().is_empty());
        assert_eq!(store.collections().unwrap()[0].count, 0);
        let trash = store.trash_rows(10).unwrap();
        assert_eq!(
            trash.iter().map(|row| row.id.clone()).collect::<Vec<_>>(),
            [b.id.clone(), a.id.clone()]
        );
        // 恢复 b：标签 / 集合保留，收藏已被清掉
        assert_eq!(store.restore(std::slice::from_ref(&b.id)).unwrap(), 1);
        assert_eq!(store.restore(std::slice::from_ref(&b.id)).unwrap(), 0);
        let restored = store.get(&b.id).unwrap().unwrap();
        assert_eq!(restored.tags, ["x".to_string()]);
        assert_eq!(restored.collection_ids, [col.id]);
        assert!(!restored.is_pinned);
        assert_eq!(store.count().unwrap(), 2);
        // 到期物理清理：a(deleted_at=100) 小于 cutoff 150，b 不在回收站
        let purged = store.purge_trash(Some(150.0)).unwrap();
        assert_eq!(
            purged.iter().map(|row| row.id.clone()).collect::<Vec<_>>(),
            vec![a.id.clone()]
        );
        assert!(store.get(&a.id).unwrap().is_none());
        assert_eq!(store.trash_rows(10).unwrap().len(), 0);
        // 软删中的行再次被复制：原行复活（不新建行），标签保留
        assert_eq!(
            store
                .soft_delete(std::slice::from_ref(&b.id), 400.0)
                .unwrap()
                .len(),
            1
        );
        assert_eq!(store.count().unwrap(), 1);
        let revived = store.upsert(&draft("d2", "two"), 500.0).unwrap();
        assert_eq!(revived.id, b.id);
        assert_eq!(revived.copy_count, 2);
        assert_eq!(revived.tags, ["x".to_string()]);
        assert!(store.trash_rows(10).unwrap().is_empty());
        assert_eq!(store.count().unwrap(), 2);
        // 清空全部回收站
        assert_eq!(
            store
                .soft_delete(&[b.id.clone(), c.id.clone()], 700.0)
                .unwrap()
                .len(),
            2
        );
        assert_eq!(store.purge_trash(None).unwrap().len(), 2);
        assert_eq!(store.count().unwrap(), 0);
    }

    #[test]
    fn reorder_persists_manual_order_under_pinned_priority() {
        let store = Store::open_in_memory().unwrap();
        let a = store.upsert(&draft("s1", "a"), 10.0).unwrap();
        let b = store.upsert(&draft("s2", "b"), 20.0).unwrap();
        let c = store.upsert(&draft("s3", "c"), 30.0).unwrap();
        let d = store.upsert(&draft("s4", "d"), 40.0).unwrap();
        assert_eq!(
            list_ids(&store),
            [d.id.clone(), c.id.clone(), b.id.clone(), a.id.clone()]
        );
        store.set_pinned(&a.id, true, 5.0).unwrap();
        let ids = [a.id.clone(), b.id.clone(), c.id.clone(), d.id.clone()];
        assert_eq!(store.reorder(&ids).unwrap(), 4);
        assert_eq!(
            list_ids(&store),
            [a.id.clone(), b.id.clone(), c.id.clone(), d.id.clone()]
        );
        // 不存在的 id 不影响已知行落位，被忽略
        assert_eq!(
            store
                .reorder(&[
                    d.id.clone(),
                    "missing".into(),
                    c.id.clone(),
                    b.id.clone(),
                    a.id.clone(),
                ])
                .unwrap(),
            4
        );
        assert_eq!(
            list_ids(&store),
            [a.id.clone(), d.id.clone(), c.id.clone(), b.id.clone()]
        );
        // 新采集的 NULL sort_order 排在已手动排序之后（仍按时间倒序）
        let e = store.upsert(&draft("s5", "e"), 1000.0).unwrap();
        assert_eq!(
            list_ids(&store),
            [
                a.id.clone(),
                d.id.clone(),
                c.id.clone(),
                b.id.clone(),
                e.id.clone()
            ]
        );
        // 批量收藏 / 取消收藏：收藏内同样走手动顺序
        assert_eq!(
            store
                .set_pinned_many(&[c.id.clone(), d.id.clone()], true, 2000.0)
                .unwrap(),
            2
        );
        assert_eq!(
            list_ids(&store),
            [
                d.id.clone(),
                c.id.clone(),
                a.id.clone(),
                b.id.clone(),
                e.id.clone()
            ]
        );
        assert_eq!(
            store
                .set_pinned_many(&[c.id.clone(), d.id.clone()], false, 2100.0)
                .unwrap(),
            2
        );
        assert_eq!(
            list_ids(&store),
            [
                a.id.clone(),
                d.id.clone(),
                c.id.clone(),
                b.id.clone(),
                e.id.clone()
            ]
        );
        assert_eq!(
            store
                .set_pinned_many(std::slice::from_ref(&a.id), false, 2200.0)
                .unwrap(),
            1
        );
    }

    #[test]
    fn snippets_save_update_delete_and_count_use() {
        let store = Store::open_in_memory().unwrap();
        let created = store
            .snippet_save(
                &ClipSnippetInput {
                    id: None,
                    name: " 签名 ".to_string(),
                    body: "—— {{date}}".to_string(),
                },
                10.0,
            )
            .unwrap()
            .unwrap();
        assert_eq!(created.name, "签名");
        assert_eq!(created.use_count, 0);
        assert_eq!(created.created_at, 10.0);
        assert_eq!(created.updated_at, 10.0);
        let second = store
            .snippet_save(
                &ClipSnippetInput {
                    id: None,
                    name: "命令".to_string(),
                    body: "pnpm test".to_string(),
                },
                20.0,
            )
            .unwrap()
            .unwrap();
        assert_eq!(store.snippets().unwrap().len(), 2);
        let updated = store
            .snippet_save(
                &ClipSnippetInput {
                    id: Some(created.id.clone()),
                    name: "新签名".to_string(),
                    body: "—— {{time}}".to_string(),
                },
                30.0,
            )
            .unwrap()
            .unwrap();
        assert_eq!(updated.id, created.id);
        assert_eq!(updated.created_at, 10.0);
        assert_eq!(updated.updated_at, 30.0);
        assert_eq!(
            store
                .snippet_mark_used(&created.id, 40.0)
                .unwrap()
                .unwrap()
                .use_count,
            1
        );
        assert_eq!(
            store
                .snippet_mark_used(&created.id, 50.0)
                .unwrap()
                .unwrap()
                .use_count,
            2
        );
        for (name, body) in [(" ", "x"), ("x", "  ")] {
            assert!(store
                .snippet_save(
                    &ClipSnippetInput {
                        id: None,
                        name: name.to_string(),
                        body: body.to_string(),
                    },
                    60.0,
                )
                .unwrap()
                .is_none());
        }
        assert!(store
            .snippet_save(
                &ClipSnippetInput {
                    id: Some("missing".to_string()),
                    name: "x".to_string(),
                    body: "y".to_string(),
                },
                60.0,
            )
            .unwrap()
            .is_none());
        assert!(store.snippet_delete(&created.id).unwrap());
        assert_eq!(store.snippets().unwrap().len(), 1);
        assert!(store.snippet_get(&second.id).unwrap().is_some());
        assert!(store.snippet_mark_used("missing", 70.0).unwrap().is_none());
    }

    #[test]
    fn sort_modes_keep_pinned_first_and_count_repeat_copies() {
        let store = Store::open_in_memory().unwrap();
        store.upsert(&draft("a", "alpha"), 100.0).unwrap();
        store.upsert(&draft("b", "beta"), 200.0).unwrap();
        store.upsert(&draft("c", "gamma"), 300.0).unwrap();
        // 重复复制 b：copy_count=2、created_at=400，first_copied_at 仍是 200。
        store.upsert(&draft("b", "beta"), 400.0).unwrap();
        let c = id_of(&store, "c");
        store.set_pinned(&c, true, 410.0).unwrap();
        let hashes = |sort: ClipSortMode| {
            store
                .list_sorted(None, None, None, None, None, sort, ClipPinTo::Top, 10, 0)
                .unwrap()
                .iter()
                .map(|row| row.content_hash.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(hashes(ClipSortMode::LastCopiedAt), vec!["c", "b", "a"]);
        assert_eq!(hashes(ClipSortMode::FirstCopiedAt), vec!["c", "a", "b"]);
        assert_eq!(hashes(ClipSortMode::NumberOfCopies), vec!["c", "b", "a"]);
        let first: f64 = store
            .lock()
            .unwrap()
            .query_row(
                "SELECT first_copied_at FROM clipboard_items WHERE content_hash = 'b'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(first, 200.0);
        // 手动 sort_order 只在 lastCopiedAt 生效；其他模式与收藏最前不受影响。
        store
            .reorder(&[id_of(&store, "a"), id_of(&store, "b")])
            .unwrap();
        assert_eq!(hashes(ClipSortMode::LastCopiedAt), vec!["c", "a", "b"]);
        assert_eq!(hashes(ClipSortMode::FirstCopiedAt), vec!["c", "a", "b"]);
        assert_eq!(hashes(ClipSortMode::NumberOfCopies), vec!["c", "b", "a"]);
    }

    #[test]
    fn pin_to_bottom_puts_pinned_last_across_modes_and_keeps_inner_order() {
        let store = Store::open_in_memory().unwrap();
        store.upsert(&draft("a", "alpha"), 100.0).unwrap();
        store.upsert(&draft("b", "beta"), 200.0).unwrap();
        store.upsert(&draft("c", "gamma"), 300.0).unwrap();
        let hashes = |sort: ClipSortMode, pin_to: ClipPinTo| {
            store
                .list_sorted(None, None, None, None, None, sort, pin_to, 10, 0)
                .unwrap()
                .iter()
                .map(|row| row.content_hash.clone())
                .collect::<Vec<_>>()
        };
        let c = id_of(&store, "c");
        store.set_pinned(&c, true, 310.0).unwrap();
        // 置顶项在 bottom 时排最后；组内次序沿用 sortMode。
        assert_eq!(
            hashes(ClipSortMode::LastCopiedAt, ClipPinTo::Bottom),
            vec!["b", "a", "c"]
        );
        assert_eq!(
            hashes(ClipSortMode::FirstCopiedAt, ClipPinTo::Bottom),
            vec!["a", "b", "c"]
        );
        assert_eq!(
            hashes(ClipSortMode::NumberOfCopies, ClipPinTo::Bottom),
            vec!["b", "a", "c"]
        );
        // 重复复制 a：copy_count+1、时间刷新、置顶标记/ sort_order 不动；置顶项仍在最后。
        store.upsert(&draft("a", "alpha"), 400.0).unwrap();
        assert_eq!(
            hashes(ClipSortMode::LastCopiedAt, ClipPinTo::Bottom),
            vec!["a", "b", "c"]
        );
        assert_eq!(
            hashes(ClipSortMode::FirstCopiedAt, ClipPinTo::Bottom),
            vec!["a", "b", "c"]
        );
        assert_eq!(
            hashes(ClipSortMode::NumberOfCopies, ClipPinTo::Bottom),
            vec!["a", "b", "c"]
        );
        // 再收藏 a：置顶组两个，bottom 下都在最后；手动排序只在 lastCopiedAt 调整组内顺序。
        let a_id = id_of(&store, "a");
        store.set_pinned(&a_id, true, 410.0).unwrap();
        assert_eq!(
            hashes(ClipSortMode::LastCopiedAt, ClipPinTo::Bottom),
            vec!["b", "a", "c"]
        );
        store.reorder(&[c.clone(), a_id.clone()]).unwrap();
        assert_eq!(
            hashes(ClipSortMode::LastCopiedAt, ClipPinTo::Bottom),
            vec!["b", "c", "a"]
        );
        assert_eq!(
            hashes(ClipSortMode::FirstCopiedAt, ClipPinTo::Bottom),
            vec!["b", "a", "c"]
        );
        // 同一数据 pinTo=top 时置顶组回到最前（旧行为）。
        assert_eq!(
            hashes(ClipSortMode::LastCopiedAt, ClipPinTo::Top),
            vec!["c", "a", "b"]
        );
    }

    #[test]
    fn open_read_only_queries_without_writing_or_creating() {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|elapsed| elapsed.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("yilan-store-ro-{nanos}"));
        std::fs::create_dir_all(&dir).unwrap();
        let db = dir.join("clipboard.db");
        {
            let store = Store::open(&db).unwrap();
            store.upsert(&draft("a", "alpha"), 10.0).unwrap();
        }
        let before = std::fs::read(&db).unwrap();
        let store = Store::open_read_only(&db).unwrap();
        let rows = store
            .list_sorted(
                None,
                None,
                None,
                None,
                None,
                ClipSortMode::LastCopiedAt,
                ClipPinTo::Top,
                10,
                0,
            )
            .unwrap();
        assert_eq!(rows.len(), 1);
        assert!(
            store
                .search_candidates("alp", None, None, None, None, None, 10)
                .unwrap()
                .len()
                == 1
        );
        drop(store);
        assert_eq!(std::fs::read(&db).unwrap(), before, "只读查询不得改库");
        // 文件不存在：报错且不创建文件 / 目录。
        let missing = dir.join("nested").join("absent.db");
        assert!(Store::open_read_only(&missing).is_err());
        assert!(!missing.exists());
        assert!(!missing.parent().unwrap().exists());
        // 空库（无 schema）：查询报错而非隐式迁移。
        let empty = dir.join("empty.db");
        Connection::open(&empty).unwrap();
        let empty_store = Store::open_read_only(&empty).unwrap();
        assert!(empty_store
            .list_sorted(
                None,
                None,
                None,
                None,
                None,
                ClipSortMode::LastCopiedAt,
                ClipPinTo::Top,
                10,
                0
            )
            .is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn v8_upgrades_to_v9_backfills_first_copied_at_and_is_idempotent() {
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
        // 模拟升级前的 v8 用户库：已有 v1–v8 全部对象，仅缺 v9 的 first_copied_at。
        conn.execute_batch("ALTER TABLE clipboard_items DROP COLUMN first_copied_at;")
            .unwrap();
        conn.pragma_update(None, "user_version", 8).unwrap();
        migrate(&mut conn).unwrap();
        let version: i64 = conn
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        assert_eq!(version, LATEST_SCHEMA_VERSION);
        let first: Option<f64> = conn
            .query_row(
                "SELECT first_copied_at FROM clipboard_items WHERE id = 'legacy'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(first, Some(1.0));
        let before = schema_fingerprint(&conn);
        migrate(&mut conn).unwrap();
        assert_eq!(schema_fingerprint(&conn), before);
    }

    #[test]
    fn v9_upgrades_to_v10_with_nullable_history_columns_and_is_idempotent() {
        // 模拟 v9 用户库：v7 历史表列 + v1 剪贴板表（v11 迁移会给它加列）+ user_version=9。
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(V1).unwrap();
        conn.execute_batch(history::V7).unwrap();
        conn.pragma_update(None, "user_version", 9).unwrap();
        conn.execute(
            "INSERT INTO system_metric_samples (ts_ms, cpu, mem_ratio, mem_used, mem_total)
             VALUES (1000, 0.25, 0.5, 8000, 16000)",
            [],
        )
        .unwrap();
        let mut conn = conn;
        migrate(&mut conn).unwrap();
        let version: i64 = conn
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        assert_eq!(version, LATEST_SCHEMA_VERSION);
        for (column, _) in history::V10_COLUMNS {
            assert!(
                has_column(&conn, "system_metric_samples", column).unwrap(),
                "{column} 缺失"
            );
        }
        // 旧行保留旧值，新列全部 NULL。
        let (cpu, swap_used, pressure): (f64, Option<i64>, Option<f64>) = conn
            .query_row(
                "SELECT cpu, swap_used, pressure_pct FROM system_metric_samples WHERE ts_ms = 1000",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .unwrap();
        assert_eq!(cpu, 0.25);
        assert_eq!((swap_used, pressure), (None, None));
        // 幂等：重复迁移 schema 指纹不变。
        let before = schema_fingerprint(&conn);
        migrate(&mut conn).unwrap();
        assert_eq!(schema_fingerprint(&conn), before);
        assert_eq!(
            conn.pragma_query_value(None, "user_version", |row| row.get::<_, i64>(0))
                .unwrap(),
            LATEST_SCHEMA_VERSION
        );
    }

    #[test]
    fn v10_upgrades_to_v11_and_is_idempotent() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(V1).unwrap();
        conn.pragma_update(None, "user_version", 1).unwrap();
        conn.execute(
            "INSERT INTO clipboard_items (id, kind, text, preview, content_hash, created_at)\n             VALUES ('legacy', 'text', '旧库内容', '旧库内容', 'legacy-hash', 1.0)",
            [],
        )
        .unwrap();
        let mut conn = conn;
        migrate(&mut conn).unwrap();
        // 模拟 v10 用户库：去掉 v11 新增对象后把 user_version 拨回 10。
        conn.execute_batch(
            "DROP TABLE clip_url_meta;\n             ALTER TABLE clipboard_items DROP COLUMN is_secret;",
        )
        .unwrap();
        conn.pragma_update(None, "user_version", 10).unwrap();
        migrate(&mut conn).unwrap();
        let version: i64 = conn
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        assert_eq!(version, LATEST_SCHEMA_VERSION);
        assert!(has_column(&conn, "clipboard_items", "is_secret").unwrap());
        let table_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'clip_url_meta'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(table_count, 1);
        // 旧行默认非敏感。
        let secret: i64 = conn
            .query_row(
                "SELECT is_secret FROM clipboard_items WHERE id = 'legacy'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(secret, 0);
        let before = schema_fingerprint(&conn);
        migrate(&mut conn).unwrap();
        assert_eq!(schema_fingerprint(&conn), before);
    }

    #[test]
    fn set_secret_marks_and_survives_recopy() {
        let store = Store::open_in_memory().unwrap();
        let row = store.upsert(&draft("h-secret", "hunter2"), 100.0).unwrap();
        assert!(!row.is_secret);
        let marked = store.set_secret(&row.id, true).unwrap().expect("标记成功");
        assert!(marked.is_secret);
        assert_eq!(marked.text.as_deref(), Some("hunter2"));
        // 重复复制不能把敏感标记冲掉。
        let again = store.upsert(&draft("h-secret", "hunter2"), 200.0).unwrap();
        assert!(again.is_secret);
        assert_eq!(again.copy_count, 2);
        let cleared = store.set_secret(&row.id, false).unwrap().expect("取消标记");
        assert!(!cleared.is_secret);
        assert!(store.set_secret("missing", true).unwrap().is_none());
    }

    #[test]
    fn url_meta_cache_round_trips_and_overwrites() {
        let store = Store::open_in_memory().unwrap();
        assert!(store.get_url_meta("h-url").unwrap().is_none());
        let meta = ClipLinkMeta {
            content_hash: "h-url".to_string(),
            url: "https://example.com/".to_string(),
            title: Some("Example Domain".to_string()),
            site: Some("example.com".to_string()),
            icon: Some("https://example.com/favicon.ico".to_string()),
            image: None,
            fetched_at: 1000.0,
            status: "ok".to_string(),
        };
        store.put_url_meta(&meta).unwrap();
        assert_eq!(store.get_url_meta("h-url").unwrap(), Some(meta.clone()));
        let updated = ClipLinkMeta {
            title: Some("New title".to_string()),
            image: Some("https://example.com/card.png".to_string()),
            fetched_at: 2000.0,
            ..meta
        };
        store.put_url_meta(&updated).unwrap();
        assert_eq!(store.get_url_meta("h-url").unwrap(), Some(updated));
    }

    #[test]
    fn v10_upgrades_to_v12_with_sensor_history_table_and_is_idempotent() {
        // 模拟 v10 用户库：已有 v7 历史表 + v10 列、user_version=10；升级应依次经过 v11（剪贴板）到 v12（传感器历史）。
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(V1).unwrap();
        conn.execute_batch(history::V7).unwrap();
        history::migrate_v10(&conn).unwrap();
        conn.pragma_update(None, "user_version", 10).unwrap();
        conn.execute(
            "INSERT INTO system_metric_samples (ts_ms, cpu, mem_ratio, mem_used, mem_total, pressure_pct)
             VALUES (1000, 0.25, 0.5, 8000, 16000, 42.0)",
            [],
        )
        .unwrap();
        let mut conn = conn;
        migrate(&mut conn).unwrap();
        let version: i64 = conn
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        assert_eq!(version, LATEST_SCHEMA_VERSION);
        assert_eq!(version, 13);
        for column in ["ts_ms", "key", "value"] {
            assert!(
                has_column(&conn, "system_sensor_history", column).unwrap(),
                "{column} 缺失"
            );
        }
        let index: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type = 'index' AND name = 'idx_system_sensor_history_key_ts'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(index, 1, "(key, ts_ms) 索引应存在");
        // 旧指标历史行与 v10 列保持原样；新表为空。
        let (cpu, pressure): (f64, Option<f64>) = conn
            .query_row(
                "SELECT cpu, pressure_pct FROM system_metric_samples WHERE ts_ms = 1000",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!((cpu, pressure), (0.25, Some(42.0)));
        let sensors: i64 = conn
            .query_row("SELECT COUNT(*) FROM system_sensor_history", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(sensors, 0);
        // 剪贴板 v11 对象同样应存在（v10 一步升到 v12）。
        assert!(has_column(&conn, "clipboard_items", "is_secret").unwrap());
        // 幂等：重复迁移 schema 指纹不变。
        let before = schema_fingerprint(&conn);
        migrate(&mut conn).unwrap();
        assert_eq!(schema_fingerprint(&conn), before);
        assert_eq!(
            conn.pragma_query_value(None, "user_version", |row| row.get::<_, i64>(0))
                .unwrap(),
            LATEST_SCHEMA_VERSION
        );
    }

    #[test]
    fn v10_upgrades_to_v13_network_history_and_is_idempotent() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(V1).unwrap();
        conn.execute_batch(history::V7).unwrap();
        conn.pragma_update(None, "user_version", 10).unwrap();
        conn.execute(
            "INSERT INTO system_metric_samples (ts_ms, cpu, mem_ratio, mem_used, mem_total)
             VALUES (1000, 0.25, 0.5, 8000, 16000)",
            [],
        )
        .unwrap();
        let mut conn = conn;
        migrate(&mut conn).unwrap();
        let version: i64 = conn
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        assert_eq!(version, LATEST_SCHEMA_VERSION);
        let table: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='network_history'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(table, 1);
        for index in ["idx_network_history_ts", "idx_network_history_name_ts"] {
            let count: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM sqlite_master WHERE type='index' AND name=?1",
                    [index],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(count, 1, "{index} 缺失");
        }
        // 旧行保留；重复迁移 schema 指纹不变。
        let cpu: f64 = conn
            .query_row(
                "SELECT cpu FROM system_metric_samples WHERE ts_ms = 1000",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(cpu, 0.25);
        let before = schema_fingerprint(&conn);
        migrate(&mut conn).unwrap();
        assert_eq!(schema_fingerprint(&conn), before);
    }

    #[test]
    fn open_readonly_does_not_migrate_or_create() {
        let path = std::env::temp_dir().join(format!("yilan-store-ro-{}.db", uuid::Uuid::new_v4()));
        let _ = std::fs::remove_file(&path);
        assert!(Store::open_readonly(&path).is_err());
        assert!(!path.exists(), "只读打开不创建文件");
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(history::V7).unwrap();
            conn.pragma_update(None, "user_version", 10).unwrap();
        }
        let before = std::fs::read(&path).unwrap();
        let store = Store::open_readonly(&path).unwrap();
        assert_eq!(store.schema_version().unwrap(), 10, "只读打开不迁移");
        assert!(
            store.network_history_query(60, 1_000, None, None).is_err(),
            "旧库缺 network_history 表"
        );
        drop(store);
        assert_eq!(std::fs::read(&path).unwrap(), before, "只读查询不改文件");
        let _ = std::fs::remove_file(&path);
    }
}
