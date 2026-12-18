//! 导入导出（M12.1）：备份包模型、目录命名与合并去重。纯逻辑，无 IO。
//!
//! 包结构（自包含，可整体拷贝）：
//! ```text
//! yilan-clipboard-<yyyyMMdd-HHmmss>/
//! ├── items.json    条目元信息 + 文本正文
//! └── images/       图片原图（文件名 = <content_hash>.<真实扩展名>）
//! ```
//! 时间戳固定 UTC+8（与截图命名同口径，无夏令时）。

use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use time::{OffsetDateTime, UtcOffset};

use crate::clipboard::model::{ClipKind, ClipRow, OcrState};

/// 备份包格式版本：读到更高版本直接拒绝，不猜字段。
pub const SCHEMA_VERSION: u32 = 1;
/// 包目录前缀。
pub const BUNDLE_PREFIX: &str = "yilan-clipboard";
/// 清单文件名。
pub const MANIFEST_FILE: &str = "items.json";
/// 图片子目录名。
pub const IMAGES_DIR: &str = "images";
/// 中国标准时间固定 UTC+8（无需 local-offset 依赖）。
pub const TZ_OFFSET_SECS: i32 = 8 * 3600;

/// 清单里的单条：字段与 `clipboard_items` 对齐，图片只存文件名（可整体迁移）。
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ExportItem {
    /// 原 id；导入时若与本地冲突会换新 id，仅作溯源。
    #[serde(default)]
    pub id: String,
    pub kind: ClipKind,
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub preview: String,
    /// 图片原图文件名（images/ 下），无原图时为 null。
    #[serde(default)]
    pub image_file: Option<String>,
    #[serde(default)]
    pub image_width: Option<i64>,
    #[serde(default)]
    pub image_height: Option<i64>,
    pub content_hash: String,
    #[serde(default)]
    pub source_bundle_id: Option<String>,
    #[serde(default)]
    pub source_app_name: Option<String>,
    #[serde(default = "one")]
    pub copy_count: i64,
    #[serde(default)]
    pub is_pinned: bool,
    #[serde(default)]
    pub created_at: f64,
    #[serde(default)]
    pub pinned_at: Option<f64>,
    #[serde(default)]
    pub truncated: bool,
    /// 富文本原文（M12.4）：旧包没有这几项，缺省 = NULL，行为与纯文本包一致。
    #[serde(default)]
    pub rtf: Option<String>,
    #[serde(default)]
    pub html: Option<String>,
    #[serde(default)]
    pub rtf_dropped: bool,
    /// 图片 OCR 文本（M16.1）：旧包缺省 = 未识别。
    #[serde(default)]
    pub ocr_text: Option<String>,
    #[serde(default)]
    pub ocr_state: OcrState,
    /// 敏感条目标记（M16.4 · G8）：旧包缺省 false；默认导出会跳过 true 的条目。
    #[serde(default)]
    pub is_secret: bool,
}

fn one() -> i64 {
    1
}

impl ExportItem {
    /// 持久化行 → 清单条目；栈位置是会话态，不导出。
    pub fn from_row(row: &ClipRow) -> Self {
        Self {
            id: row.id.clone(),
            kind: row.kind,
            text: row.text.clone(),
            preview: row.preview.clone(),
            image_file: row.image_file.clone(),
            image_width: row.image_width,
            image_height: row.image_height,
            content_hash: row.content_hash.clone(),
            source_bundle_id: row.source_bundle_id.clone(),
            source_app_name: row.source_app_name.clone(),
            copy_count: row.copy_count,
            is_pinned: row.is_pinned,
            created_at: row.created_at,
            pinned_at: row.pinned_at,
            truncated: row.truncated,
            rtf: row.rtf.clone(),
            html: row.html.clone(),
            rtf_dropped: row.rtf_dropped,
            ocr_text: row.ocr_text.clone(),
            ocr_state: row.ocr_state,
            is_secret: row.is_secret,
        }
    }

    /// 清单条目 → 持久化行；栈位置一律 NULL（不把别人的栈带进来）。
    pub fn to_row(&self, id: String) -> ClipRow {
        ClipRow {
            id,
            kind: self.kind,
            text: self.text.clone(),
            preview: self.preview.clone(),
            image_file: self.image_file.clone(),
            image_width: self.image_width,
            image_height: self.image_height,
            content_hash: self.content_hash.clone(),
            source_bundle_id: self.source_bundle_id.clone(),
            source_app_name: self.source_app_name.clone(),
            copy_count: self.copy_count.max(1),
            is_pinned: self.is_pinned,
            created_at: self.created_at,
            pinned_at: self.pinned_at,
            stack_position: None,
            truncated: self.truncated,
            rtf: self.rtf.clone(),
            html: self.html.clone(),
            rtf_dropped: self.rtf_dropped,
            ocr_text: self.ocr_text.clone(),
            ocr_state: self.ocr_state,
            is_secret: self.is_secret,
            sort_order: None,
            edited_at: None,
            tags: Vec::new(),
            collection_ids: Vec::new(),
        }
    }
}

/// items.json 顶层清单。
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ExportManifest {
    pub schema: u32,
    #[serde(default)]
    pub app: String,
    #[serde(default)]
    pub app_version: String,
    #[serde(default)]
    pub exported_at: f64,
    #[serde(default)]
    pub item_count: i64,
    #[serde(default)]
    pub items: Vec<ExportItem>,
}

impl ExportManifest {
    pub fn build(rows: &[ClipRow], exported_at: f64) -> Self {
        let items: Vec<ExportItem> = rows.iter().map(ExportItem::from_row).collect();
        Self {
            schema: SCHEMA_VERSION,
            app: "yilan".to_string(),
            app_version: env!("CARGO_PKG_VERSION").to_string(),
            exported_at,
            item_count: items.len() as i64,
            items,
        }
    }
}

/// 本地时间戳 `yyyyMMdd-HHmmss`（UTC+8）。
pub fn stamp(now_secs: f64) -> String {
    let offset = UtcOffset::from_whole_seconds(TZ_OFFSET_SECS).unwrap_or(UtcOffset::UTC);
    let seconds = if now_secs.is_finite() {
        now_secs as i64
    } else {
        0
    };
    let local = OffsetDateTime::from_unix_timestamp(seconds)
        .unwrap_or(OffsetDateTime::UNIX_EPOCH)
        .to_offset(offset);
    format!(
        "{:04}{:02}{:02}-{:02}{:02}{:02}",
        local.year(),
        u8::from(local.month()),
        local.day(),
        local.hour(),
        local.minute(),
        local.second()
    )
}

/// 包目录名：`yilan-clipboard-20261216-210914`。
pub fn bundle_name(now_secs: f64) -> String {
    format!("{BUNDLE_PREFIX}-{}", stamp(now_secs))
}

/// 同名目录已存在时追加序号：`base-2`、`base-3`…（不静默覆盖）。
pub fn unique_bundle_name(base: &str, exists: impl Fn(&str) -> bool) -> String {
    if !exists(base) {
        return base.to_string();
    }
    let mut index: u32 = 2;
    loop {
        let candidate = format!("{base}-{index}");
        if !exists(&candidate) {
            return candidate;
        }
        index = index.saturating_add(1);
    }
}

/// 导入前自动备份的文件名：`backup-<stamp>.db`，同秒冲突加序号。
pub fn backup_name(now_secs: f64, exists: impl Fn(&str) -> bool) -> String {
    let base = format!("backup-{}", stamp(now_secs));
    if !exists(&format!("{base}.db")) {
        return format!("{base}.db");
    }
    let mut index: u32 = 2;
    loop {
        let candidate = format!("{base}-{index}.db");
        if !exists(&candidate) {
            return candidate;
        }
        index = index.saturating_add(1);
    }
}

/// 图片文件名必须是裸文件名（禁止穿越到包外）。
pub fn image_file_is_safe(name: &str) -> bool {
    let trimmed = name.trim();
    !trimmed.is_empty()
        && !trimmed.contains('/')
        && !trimmed.contains('\\')
        && !trimmed.contains("..")
        && !trimmed.starts_with('/')
}

/// 校验清单：版本、哈希、图片文件名。返回给用户看的中文原因。
pub fn validate(manifest: &ExportManifest) -> Result<(), String> {
    if manifest.schema == 0 {
        return Err("items.json 缺少 schema 版本号".to_string());
    }
    if manifest.schema > SCHEMA_VERSION {
        return Err(format!(
            "不支持的备份版本 {}（当前最高 {SCHEMA_VERSION}）",
            manifest.schema
        ));
    }
    for (index, item) in manifest.items.iter().enumerate() {
        if item.content_hash.trim().is_empty() {
            return Err(format!("第 {} 条缺少 content_hash", index + 1));
        }
        if let Some(file) = item.image_file.as_deref() {
            if !image_file_is_safe(file) {
                return Err(format!("第 {} 条图片文件名非法：{file}", index + 1));
            }
        }
    }
    Ok(())
}

/// 包内按 content_hash 去重（同一哈希只导一条，保留最先出现的那条）。
pub fn unique_by_hash(items: &[ExportItem]) -> (Vec<ExportItem>, i64) {
    let mut seen: HashSet<&str> = HashSet::new();
    let mut kept = Vec::with_capacity(items.len());
    let mut skipped = 0i64;
    for item in items {
        if seen.insert(item.content_hash.as_str()) {
            kept.push(item.clone());
        } else {
            skipped += 1;
        }
    }
    (kept, skipped)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(
        id: &str,
        hash: &str,
        kind: ClipKind,
        text: Option<&str>,
        image: Option<&str>,
    ) -> ClipRow {
        ClipRow {
            id: id.to_string(),
            kind,
            text: text.map(str::to_string),
            preview: "预览".to_string(),
            image_file: image.map(str::to_string),
            image_width: Some(8),
            image_height: Some(6),
            content_hash: hash.to_string(),
            source_bundle_id: Some("com.apple.Terminal".to_string()),
            source_app_name: Some("Terminal".to_string()),
            copy_count: 3,
            is_pinned: true,
            created_at: 1_765_000_000.0,
            pinned_at: Some(1_765_000_100.0),
            stack_position: Some(2),
            truncated: false,
            rtf: Some(r"{\rtf1 Hello}".to_string()),
            html: Some("<p>Hello</p>".to_string()),
            rtf_dropped: false,
            ocr_text: Some("发票 INV-2026".to_string()),
            ocr_state: OcrState::Done,
            is_secret: false,
            sort_order: None,
            edited_at: None,
            tags: Vec::new(),
            collection_ids: Vec::new(),
        }
    }

    #[test]
    fn stamp_uses_shanghai_offset() {
        assert_eq!(stamp(0.0), "19700101-080000");
        // 2024-01-02T03:04:05+08:00
        assert_eq!(stamp(1_704_135_845.0), "20240102-030405");
        assert_eq!(
            bundle_name(1_704_135_845.0),
            "yilan-clipboard-20240102-030405"
        );
        // 非有限值不 panic
        assert_eq!(stamp(f64::NAN), "19700101-080000");
    }

    #[test]
    fn existing_bundle_gets_sequence_suffix() {
        assert_eq!(unique_bundle_name("a", |_| false), "a");
        assert_eq!(unique_bundle_name("a", |name| name == "a"), "a-2");
        let taken = ["a".to_string(), "a-2".to_string()];
        assert_eq!(
            unique_bundle_name("a", |name| taken.iter().any(|item| item == name)),
            "a-3"
        );
        assert_eq!(
            backup_name(1_704_135_845.0, |_| false),
            "backup-20240102-030405.db"
        );
        assert_eq!(
            backup_name(1_704_135_845.0, |name| name == "backup-20240102-030405.db"),
            "backup-20240102-030405-2.db"
        );
    }

    #[test]
    fn manifest_round_trips_through_json() {
        let rows = vec![
            row("id-1", "hash-1", ClipKind::Text, Some("hello"), None),
            row("id-2", "hash-2", ClipKind::Image, None, Some("hash-2.png")),
        ];
        let manifest = ExportManifest::build(&rows, 1_765_000_000.0);
        assert_eq!(manifest.item_count, 2);
        let json = serde_json::to_string_pretty(&manifest).expect("序列化");
        // 字段名保持 snake_case，且不含栈位置（会话态不导出）
        assert!(json.contains("\"content_hash\""));
        assert!(json.contains("\"image_file\""));
        assert!(!json.contains("stack_position"));
        let parsed: ExportManifest = serde_json::from_str(&json).expect("反序列化");
        assert_eq!(parsed, manifest);
    }

    #[test]
    fn row_and_item_map_losslessly_except_stack() {
        let source = row("id-1", "hash-1", ClipKind::Image, None, Some("hash-1.png"));
        let item = ExportItem::from_row(&source);
        let back = item.to_row("id-1".to_string());
        assert_eq!(back.stack_position, None);
        let mut expected = source.clone();
        expected.stack_position = None;
        assert_eq!(back, expected);
        // 缺省 copy_count 归一为 1，避免导入 0 次
        let mut bare = item.clone();
        bare.copy_count = 0;
        assert_eq!(bare.to_row("x".to_string()).copy_count, 1);
    }

    #[test]
    fn validate_rejects_unknown_schema_and_bad_images() {
        let rows = vec![row(
            "id-1",
            "hash-1",
            ClipKind::Image,
            None,
            Some("hash-1.png"),
        )];
        let mut manifest = ExportManifest::build(&rows, 1.0);
        assert!(validate(&manifest).is_ok());

        manifest.schema = SCHEMA_VERSION + 1;
        assert!(validate(&manifest)
            .unwrap_err()
            .contains("不支持的备份版本"));

        let mut manifest = ExportManifest::build(&rows, 1.0);
        manifest.items[0].content_hash = "  ".to_string();
        assert!(validate(&manifest).unwrap_err().contains("content_hash"));

        let mut manifest = ExportManifest::build(&rows, 1.0);
        manifest.items[0].image_file = Some("../evil.png".to_string());
        assert!(validate(&manifest).unwrap_err().contains("图片文件名非法"));

        assert!(image_file_is_safe("abc.png"));
        assert!(!image_file_is_safe(""));
        assert!(!image_file_is_safe("a/b.png"));
        assert!(!image_file_is_safe(".."));
    }

    #[test]
    fn duplicate_hashes_in_bundle_are_skipped() {
        let items = vec![
            ExportItem::from_row(&row("a", "h1", ClipKind::Text, Some("x"), None)),
            ExportItem::from_row(&row("b", "h2", ClipKind::Text, Some("y"), None)),
            ExportItem::from_row(&row("c", "h1", ClipKind::Text, Some("z"), None)),
        ];
        let (kept, skipped) = unique_by_hash(&items);
        assert_eq!(kept.len(), 2);
        assert_eq!(skipped, 1);
        assert_eq!(kept[0].content_hash, "h1");
    }
}
