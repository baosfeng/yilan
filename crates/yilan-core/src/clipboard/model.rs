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
        if next.hotkey.key.trim().is_empty() || next.hotkey.modifiers.is_empty() {
            next.hotkey = Hotkey::default();
        }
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
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ClipChangedEvent {
    pub reason: String,
    pub item_count: i64,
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
}
