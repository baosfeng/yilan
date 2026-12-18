//! 剪贴板数据模型与 JSON 契约（全部 snake_case）。

use serde::{Deserialize, Serialize};

use crate::clipboard::limits;

/// 条目类型（DB 与 JSON 共用）。
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ClipKind {
    Text,
    Image,
    File,
}

impl ClipKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Image => "image",
            Self::File => "file",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "text" => Some(Self::Text),
            "image" => Some(Self::Image),
            "file" => Some(Self::File),
            _ => None,
        }
    }
}

/// 图片 OCR 状态（M16.1）：`none` 未识别，`pending` 已入队，`done` 已回写，
/// `failed` 识别失败（保留既有文本，可被下一次复制重新入队）。
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum OcrState {
    #[default]
    None,
    Pending,
    Done,
    Failed,
}

impl OcrState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Pending => "pending",
            Self::Done => "done",
            Self::Failed => "failed",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "none" => Some(Self::None),
            "pending" => Some(Self::Pending),
            "done" => Some(Self::Done),
            "failed" => Some(Self::Failed),
            _ => None,
        }
    }
}

/// 列表过滤条件：未知值统一归一为 all。
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ClipFilter {
    #[default]
    All,
    Text,
    Image,
    File,
}

impl ClipFilter {
    pub fn parse(value: Option<&str>) -> Self {
        match value.unwrap_or("all").trim().to_ascii_lowercase().as_str() {
            "text" => Self::Text,
            "image" => Self::Image,
            "file" => Self::File,
            _ => Self::All,
        }
    }

    pub fn kind(self) -> Option<ClipKind> {
        match self {
            Self::All => None,
            Self::Text => Some(ClipKind::Text),
            Self::Image => Some(ClipKind::Image),
            Self::File => Some(ClipKind::File),
        }
    }
}

/// 文本内容的语义分类（只用于展示标签）。
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TextKind {
    Url,
    Email,
    Color,
    Json,
    Command,
    Plain,
}

/// 采集模式：轮询 / 按需。
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CaptureMode {
    #[default]
    Polling,
    OnDemand,
}

impl CaptureMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Polling => "polling",
            Self::OnDemand => "on_demand",
        }
    }

    pub fn parse(value: &str) -> Self {
        if value.trim() == "on_demand" {
            Self::OnDemand
        } else {
            Self::Polling
        }
    }
}

/// 全局快捷键组合（默认 ⌥⌘V）。
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Hotkey {
    #[serde(default)]
    pub modifiers: Vec<String>,
    #[serde(default = "default_hotkey_key")]
    pub key: String,
}

fn default_hotkey_key() -> String {
    "v".to_string()
}

impl Default for Hotkey {
    fn default() -> Self {
        Self {
            modifiers: vec!["alt".to_string(), "meta".to_string()],
            key: default_hotkey_key(),
        }
    }
}

/// 剪贴板设置段（settings.json 的 clipboard 字段）。
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct ClipSettings {
    pub capture_mode: String,
    pub paused: bool,
    pub paused_until: f64,
    pub hotkey: Hotkey,
    pub max_items: i64,
    pub retention_days: i64,
    pub max_bytes: i64,
    pub ignored_bundle_ids: Vec<String>,
    pub sort_mode: String,
    /// M16.4 · G13：置顶项位置（top / bottom，默认 top）。
    pub pin_to: String,
    pub ignored_patterns: Vec<String>,
    pub quick_mode_enabled: bool,
    pub show_special_symbols: bool,
    /// M16.4 · G6：链接预览开关（默认 true）。
    pub link_preview_enabled: bool,
    /// M16.4 · G9 阶段 A：口令锁屏开关（默认 false）。
    pub lock_enabled: bool,
    /// M16.4 · G9 阶段 A：空闲自动锁定秒数（默认 300，clamp 30..=3600）。
    pub lock_timeout_secs: i64,
}

impl Default for ClipSettings {
    fn default() -> Self {
        Self {
            capture_mode: CaptureMode::Polling.as_str().to_string(),
            paused: false,
            paused_until: 0.0,
            hotkey: Hotkey::default(),
            max_items: limits::DEFAULT_MAX_ITEMS,
            retention_days: limits::DEFAULT_RETENTION_DAYS,
            max_bytes: limits::DEFAULT_MAX_BYTES,
            ignored_bundle_ids: Vec::new(),
            sort_mode: crate::clipboard::sort::ClipSortMode::default()
                .as_str()
                .to_string(),
            pin_to: crate::clipboard::sort::ClipPinTo::default()
                .as_str()
                .to_string(),
            ignored_patterns: Vec::new(),
            quick_mode_enabled: true,
            show_special_symbols: true,
            link_preview_enabled: true,
            lock_enabled: false,
            lock_timeout_secs: crate::clipboard::lock::LOCK_TIMEOUT_DEFAULT_SECS,
        }
    }
}

impl ClipSettings {
    /// 非法值归一化：条数 / 保留期 ≤0 回默认；容量 0 = 不限、负值回默认。
    pub fn normalized(&self) -> Self {
        let mut next = self.clone();
        next.capture_mode = CaptureMode::parse(&next.capture_mode).as_str().to_string();
        if next.max_items <= 0 {
            next.max_items = limits::DEFAULT_MAX_ITEMS;
        }
        if next.retention_days <= 0 {
            next.retention_days = limits::DEFAULT_RETENTION_DAYS;
        }
        if next.max_bytes < 0 {
            next.max_bytes = limits::DEFAULT_MAX_BYTES;
        }
        if next.paused_until.is_nan() || next.paused_until < 0.0 {
            next.paused_until = 0.0;
        }
        next.ignored_bundle_ids.retain(|id| !id.trim().is_empty());
        next.sort_mode = crate::clipboard::sort::ClipSortMode::parse(Some(&next.sort_mode))
            .as_str()
            .to_string();
        next.pin_to = crate::clipboard::sort::ClipPinTo::parse(Some(&next.pin_to))
            .as_str()
            .to_string();
        next.ignored_patterns
            .retain(|pattern| !pattern.trim().is_empty());
        if next.hotkey.key.trim().is_empty() || next.hotkey.modifiers.is_empty() {
            next.hotkey = Hotkey::default();
        }
        next.lock_timeout_secs = crate::clipboard::lock::clamp_timeout(next.lock_timeout_secs);
        next
    }

    /// 真实暂停状态：paused_until 到点后开关仍为 true，但已不再暂停。
    pub fn is_paused(&self, now: f64) -> bool {
        self.paused && (self.paused_until <= 0.0 || now < self.paused_until)
    }
}

/// 采集写入的草稿（哈希、摘要、图片文件已就绪）。
#[derive(Clone, Debug, PartialEq)]
pub struct ClipDraft {
    pub kind: ClipKind,
    pub text: Option<String>,
    pub preview: String,
    pub image_file: Option<String>,
    pub image_width: Option<i64>,
    pub image_height: Option<i64>,
    pub content_hash: String,
    pub source_bundle_id: Option<String>,
    pub source_app_name: Option<String>,
    pub truncated: bool,
    /// 富文本原文（RTF），与正文同一条目（M12.4）。
    pub rtf: Option<String>,
    /// 富文本原文（HTML），与正文同一条目（M12.4）。
    pub html: Option<String>,
    /// 采集时本来有富格式但被丢弃（超阈值 / 非 UTF-8），粘贴退回纯文本。
    pub rtf_dropped: bool,
}

/// 持久化行：图片路径存相对文件名，由上层拼绝对路径。
#[derive(Clone, Debug, PartialEq)]
pub struct ClipRow {
    pub id: String,
    pub kind: ClipKind,
    pub text: Option<String>,
    pub preview: String,
    pub image_file: Option<String>,
    pub image_width: Option<i64>,
    pub image_height: Option<i64>,
    pub content_hash: String,
    pub source_bundle_id: Option<String>,
    pub source_app_name: Option<String>,
    pub copy_count: i64,
    pub is_pinned: bool,
    pub created_at: f64,
    pub pinned_at: Option<f64>,
    pub stack_position: Option<i64>,
    pub truncated: bool,
    pub rtf: Option<String>,
    pub html: Option<String>,
    pub rtf_dropped: bool,
    /// 图片 OCR 文本（M16.1）；未识别 / 无文字 / 非图片为 None。
    pub ocr_text: Option<String>,
    pub ocr_state: OcrState,
    pub sort_order: Option<i64>,
    pub edited_at: Option<f64>,
    pub tags: Vec<String>,
    pub collection_ids: Vec<i64>,
    /// 敏感条目标记（M16.4 · G8）：库内仍明文，展示/下发按此掩码。
    pub is_secret: bool,
}

/// 命令返回给前端的条目：图片路径为绝对路径。
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ClipItem {
    pub id: String,
    pub kind: ClipKind,
    pub text: Option<String>,
    pub preview: String,
    pub image_path: Option<String>,
    pub thumb_path: Option<String>,
    pub image_width: Option<i64>,
    pub image_height: Option<i64>,
    /// 图片原图字节数；文本 / 文件条目为 None。
    #[serde(default)]
    pub size_bytes: Option<u64>,
    pub text_kind: Option<TextKind>,
    pub content_hash: String,
    pub source_bundle_id: Option<String>,
    pub source_app_name: Option<String>,
    pub copy_count: i64,
    pub is_pinned: bool,
    pub created_at: f64,
    pub pinned_at: Option<f64>,
    pub stack_position: Option<i64>,
    pub truncated: bool,
    /// 有 RTF / HTML 原文（只下发标记，正文留在库里）。
    #[serde(default)]
    pub has_rich: bool,
    /// 采集时富格式被降级丢弃。
    #[serde(default)]
    pub rtf_dropped: bool,
    /// 标签（M12.5），按名字升序。
    #[serde(default)]
    pub tags: Vec<String>,
    /// 所属集合 id（M12.5），升序。
    #[serde(default)]
    pub collection_ids: Vec<i64>,
    /// 手动排序位（M12.7）；None = 未手动排序，回落 created_at 倒序。
    #[serde(default)]
    pub sort_order: Option<i64>,
    /// 最近一次用户编辑正文的时间（M12.7）。
    #[serde(default)]
    pub edited_at: Option<f64>,
    /// 图片 OCR 文本（M16.1）；旧前端缺省为 null。
    #[serde(default)]
    pub ocr_text: Option<String>,
    /// 图片 OCR 状态（M16.1）；旧数据缺省为 none。
    #[serde(default)]
    pub ocr_state: OcrState,
    /// 搜索命中范围（M16.2 · G5）：preview 的 Unicode 标量下标（左闭右开）；无搜索时为空。
    #[serde(default)]
    pub ranges: Vec<[u32; 2]>,
    /// 敏感条目标记（M16.4 · G8）：为 true 时 text / preview / ocr_text / link 已由后端掩码。
    #[serde(default)]
    pub secret: bool,
    /// 链接视觉预览（M16.4 · G6）：仅 status=ok 的文本 URL 条目有值。
    #[serde(default)]
    pub link: Option<ClipLinkMeta>,
}

/// 链接预览缓存项（M16.4 · G6）：对应 store 的 clip_url_meta 表。
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct ClipLinkMeta {
    #[serde(default)]
    pub content_hash: String,
    pub url: String,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub site: Option<String>,
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default)]
    pub image: Option<String>,
    #[serde(default)]
    pub fetched_at: f64,
    #[serde(default)]
    pub status: String,
}

/// 口令锁屏状态（M16.4 · G9 阶段 A）。
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct ClipLockStatus {
    pub locked: bool,
    pub enabled: bool,
    pub has_passcode: bool,
    pub timeout_secs: i64,
    #[serde(default)]
    pub retry_after_secs: u64,
    /// G9-B：口令存在即库与图片处于静态加密模式（锁定态也为 true）。
    #[serde(default)]
    pub encrypted: bool,
    /// 最近一次启用加密前的明文库备份路径（没有则 None）。
    #[serde(default)]
    pub backup_path: Option<String>,
}

/// 口令操作结果（设置 / 清除 / 解锁共用）：不抛字符串错误，给 UI 可展示中文。
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct ClipLockResult {
    pub ok: bool,
    pub message: String,
    #[serde(default)]
    pub retry_after_secs: u64,
}

impl ClipLockResult {
    pub fn ok(message: impl Into<String>) -> Self {
        Self {
            ok: true,
            message: message.into(),
            retry_after_secs: 0,
        }
    }

    pub fn failed(message: impl Into<String>, retry_after_secs: u64) -> Self {
        Self {
            ok: false,
            message: message.into(),
            retry_after_secs,
        }
    }
}

/// Paste Stack 快照。
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct ClipStack {
    pub ordered_ids: Vec<String>,
    pub total: i64,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PasteOutcome {
    Pasted,
    CopiedOnly,
    Failed,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ClipPasteResult {
    pub outcome: PasteOutcome,
    pub message: String,
    pub target_bundle_id: Option<String>,
}

impl ClipPasteResult {
    pub fn new(outcome: PasteOutcome, message: impl Into<String>, target: Option<String>) -> Self {
        Self {
            outcome,
            message: message.into(),
            target_bundle_id: target,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ClipboardAccess {
    Ok,
    Denied,
    Unknown,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ClipStatus {
    pub running: bool,
    pub paused: bool,
    pub paused_until: f64,
    pub capture_mode: String,
    pub db_ready: bool,
    pub item_count: i64,
    pub capacity_bytes: i64,
    pub image_dir_bytes: i64,
    pub accessibility: bool,
    pub clipboard_access: ClipboardAccess,
    /// 全局热键当前是否注册成功（M12.7）。
    #[serde(default)]
    pub hotkey_available: bool,
    /// ok / occupied / invalid。
    #[serde(default)]
    pub hotkey_state: String,
    /// 失败原因；ok 时为 None。
    #[serde(default)]
    pub hotkey_reason: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ClipChangedEvent {
    pub reason: String,
    pub item_count: i64,
}

/// 搜索命令返回：条目 + 可恢复错误（非法正则）。
///
/// `error` 有值时 `items` 一定为空数组，不会返回半截结果；`mode` 回显生效模式。
/// 单条搜索结果的命中范围（M16.2 · G5）：id 对应 items 里的条目，ranges 为 preview 的标量下标。
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct ClipHighlight {
    pub id: String,
    #[serde(default)]
    pub ranges: Vec<[u32; 2]>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ClipSearchResult {
    pub items: Vec<ClipItem>,
    pub error: Option<String>,
    pub mode: String,
    /// 命中高亮（M16.2 · G5）；旧后端无此字段时缺省为空数组。
    #[serde(default)]
    pub highlights: Vec<ClipHighlight>,
}

impl ClipSearchResult {
    pub fn ok(items: Vec<ClipItem>, mode: &str) -> Self {
        Self {
            items,
            error: None,
            mode: mode.to_string(),
            highlights: Vec::new(),
        }
    }

    pub fn failed(error: impl Into<String>, mode: &str) -> Self {
        Self {
            items: Vec::new(),
            error: Some(error.into()),
            mode: mode.to_string(),
            highlights: Vec::new(),
        }
    }
}

/// 导出结果：`dir` 为包目录绝对路径，UI 直接展示并给「在访达中显示」。
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ClipExportResult {
    pub ok: bool,
    pub dir: String,
    pub items: i64,
    pub images: i64,
    pub message: String,
}

impl ClipExportResult {
    pub fn failed(message: impl Into<String>) -> Self {
        Self {
            ok: false,
            dir: String::new(),
            items: 0,
            images: 0,
            message: message.into(),
        }
    }
}

/// 导入预检：先给用户看「将导入哪个包 / 多少条 / 多少张图」，确认后才真正写库。
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ClipImportPreview {
    pub ok: bool,
    pub dir: String,
    pub items: i64,
    pub images: i64,
    pub backup_path: String,
    pub message: String,
}

impl ClipImportPreview {
    pub fn failed(message: impl Into<String>) -> Self {
        Self {
            ok: false,
            dir: String::new(),
            items: 0,
            images: 0,
            backup_path: String::new(),
            message: message.into(),
        }
    }
}

/// 导入结果：合并去重、图片恢复数、失败回滚与自动备份路径。
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ClipImportResult {
    pub ok: bool,
    pub dir: String,
    pub imported: i64,
    pub skipped: i64,
    pub images: i64,
    pub backup_path: Option<String>,
    pub message: String,
}

impl ClipImportResult {
    pub fn failed(message: impl Into<String>, dir: &str, backup_path: Option<String>) -> Self {
        Self {
            ok: false,
            dir: dir.to_string(),
            imported: 0,
            skipped: 0,
            images: 0,
            backup_path,
            message: message.into(),
        }
    }
}

/// clipboard:changed 的 reason 取值。
pub mod reason {
    pub const CAPTURED: &str = "captured";
    pub const DELETED: &str = "deleted";
    pub const CLEARED: &str = "cleared";
    pub const PINNED: &str = "pinned";
    pub const PRUNED: &str = "pruned";
    pub const STACK: &str = "stack";
    pub const SWEEP: &str = "sweep";
    pub const IMPORTED: &str = "imported";
    pub const EDITED: &str = "edited";
    pub const ORGANIZED: &str = "organized";
    pub const REORDERED: &str = "reordered";
    pub const RESTORED: &str = "restored";
    pub const SNIPPETS: &str = "snippets";
    /// 后台图片 OCR 回写完成 / 失败（M16.1）。
    pub const OCR: &str = "ocr";
    /// 链接预览元数据抓取完成（M16.4）。
    pub const LINK: &str = "link";
    /// 敏感标记变更（M16.4）。
    pub const SECRET: &str = "secret";
}

/// 标签聚合项（M12.5）：count 只算未删除条目。
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct ClipTag {
    pub name: String,
    pub count: i64,
}

/// 集合（M12.5）。
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ClipCollection {
    pub id: i64,
    pub name: String,
    pub count: i64,
    pub created_at: f64,
}

/// 片段（M12.6）：body 可含 {{date}} 等占位符，渲染发生在粘贴 / 预览时。
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ClipSnippet {
    pub id: String,
    pub name: String,
    pub body: String,
    pub created_at: f64,
    pub updated_at: f64,
    pub use_count: i64,
}

/// 片段保存入参：id 为 None = 新建，带 id 且存在 = 更新。
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct ClipSnippetInput {
    pub id: Option<String>,
    pub name: String,
    pub body: String,
}

/// 编辑正文的结果（M12.7）：失败给可展示原因，不抛字符串错误。
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ClipEditResult {
    pub ok: bool,
    pub item: Option<ClipItem>,
    pub message: String,
}

impl ClipEditResult {
    pub fn ok(item: ClipItem, message: impl Into<String>) -> Self {
        Self {
            ok: true,
            item: Some(item),
            message: message.into(),
        }
    }

    pub fn failed(message: impl Into<String>) -> Self {
        Self {
            ok: false,
            item: None,
            message: message.into(),
        }
    }
}

/// 来源 App 的聚合项（M12.3 来源筛选列表）：bundle_id 为 None 表示拿不到来源。
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct ClipSource {
    #[serde(default)]
    pub bundle_id: Option<String>,
    #[serde(default)]
    pub app_name: Option<String>,
    #[serde(default)]
    pub count: i64,
}

impl ClipSource {
    /// 下拉里显示的文案：有名字用名字，没名字用 bundle id，都没有就是「—」。
    pub fn label(&self) -> String {
        match (self.app_name.as_deref(), self.bundle_id.as_deref()) {
            (Some(name), _) if !name.trim().is_empty() => name.trim().to_string(),
            (_, Some(bundle)) if !bundle.trim().is_empty() => bundle.trim().to_string(),
            _ => "—".to_string(),
        }
    }

    /// 传给筛选命令的值：空来源用哨兵，其余用 bundle id。
    pub fn filter_value(&self) -> String {
        match self.bundle_id.as_deref().map(str::trim) {
            Some(bundle) if !bundle.is_empty() => bundle.to_string(),
            _ => crate::clipboard::source::UNKNOWN_SOURCE.to_string(),
        }
    }
}
