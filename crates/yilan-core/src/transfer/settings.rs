//! 传送设置：接收目录、免配对窗口、体积阈值、历史条数的归一化与放行组合。
//!
//! 契约 §5 字段沿用老键语义（`receiveDirectoryPath` / `autoAccept.*` / `sizeThresholdMB`），
//! 便于从老版本迁移；默认值与安全边界一致：`enabled=false`、`sizeThresholdMB=0`。

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::transfer::history::HISTORY_LIMIT;
use crate::transfer::limits::MAX_FILE_BYTES;
use crate::transfer::policy::{
    decide, normalize_window_minutes, window_open, window_remaining_secs, Acceptance,
    DEFAULT_AUTO_WINDOW_MINUTES,
};

/// 历史条数默认 200（与 `HISTORY_LIMIT` 同源）。
pub const DEFAULT_HISTORY_LIMIT: u32 = HISTORY_LIMIT as u32;
/// 体积阈值上限 16 GiB（按 MB 计），超出无意义。
pub const MAX_SIZE_THRESHOLD_MB: u32 = (MAX_FILE_BYTES / (1024 * 1024)) as u32;

/// 免配对窗口：开关、时长分段（5/10/30）、本轮窗口起点。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AutoAccept {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default = "default_window_minutes")]
    pub minutes: u32,
    /// 0 = 未开启过窗口；开启时写当前时间戳。
    #[serde(default)]
    pub window_start: i64,
}

fn default_window_minutes() -> u32 {
    DEFAULT_AUTO_WINDOW_MINUTES
}

impl Default for AutoAccept {
    fn default() -> Self {
        Self {
            enabled: false,
            minutes: DEFAULT_AUTO_WINDOW_MINUTES,
            window_start: 0,
        }
    }
}

/// 完整传送设置。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TransferSettings {
    #[serde(rename = "receiveDirectoryPath", default)]
    pub receive_dir: Option<String>,
    #[serde(rename = "autoAccept", default)]
    pub auto_accept: AutoAccept,
    #[serde(rename = "sizeThresholdMB", default)]
    pub size_threshold_mb: u32,
    #[serde(rename = "historyLimit", default = "default_history_limit")]
    pub history_limit: u32,
}

fn default_history_limit() -> u32 {
    DEFAULT_HISTORY_LIMIT
}

impl Default for TransferSettings {
    fn default() -> Self {
        Self {
            receive_dir: None,
            auto_accept: AutoAccept::default(),
            size_threshold_mb: 0,
            history_limit: DEFAULT_HISTORY_LIMIT,
        }
    }
}

/// 设置校验失败。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SettingsError {
    ReceiveDirNotAbsolute(String),
}

impl SettingsError {
    pub fn message(&self) -> String {
        match self {
            Self::ReceiveDirNotAbsolute(path) => {
                format!("接收目录必须是绝对路径：{path}")
            }
        }
    }
}

impl std::fmt::Display for SettingsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message())
    }
}

impl std::error::Error for SettingsError {}

/// 只接受绝对路径（契约 §3-1）；不做 IO、不 canonicalize。
pub fn validate_receive_dir(raw: &str) -> Result<&str, SettingsError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || !Path::new(trimmed).is_absolute() {
        return Err(SettingsError::ReceiveDirNotAbsolute(raw.to_string()));
    }
    Ok(trimmed)
}

impl TransferSettings {
    /// 归一化：分钟数落 5/10/30、阈值 clamp 16 GiB、历史 1…200、空目录回 None。
    pub fn normalize(&mut self) {
        self.auto_accept.minutes = normalize_window_minutes(self.auto_accept.minutes);
        if !self.auto_accept.enabled {
            self.auto_accept.window_start = 0;
        }
        self.size_threshold_mb = self.size_threshold_mb.min(MAX_SIZE_THRESHOLD_MB);
        self.history_limit = self.history_limit.clamp(1, DEFAULT_HISTORY_LIMIT);
        let receive_dir = self
            .receive_dir
            .as_deref()
            .map(str::trim)
            .filter(|path| !path.is_empty())
            .map(str::to_string);
        self.receive_dir = match receive_dir.as_deref() {
            Some(path) if Path::new(path).is_absolute() => Some(path.to_string()),
            _ => None,
        };
    }

    /// 重新计时免配对窗口。
    pub fn restart_window(&mut self, now_ms: i64) {
        self.auto_accept.enabled = true;
        self.auto_accept.window_start = now_ms;
    }

    pub fn window_open(&self, now_ms: i64) -> bool {
        window_open(
            now_ms,
            self.auto_accept.window_start,
            self.auto_accept.minutes,
            self.auto_accept.enabled,
        )
    }

    pub fn window_remaining_secs(&self, now_ms: i64) -> i64 {
        window_remaining_secs(
            now_ms,
            self.auto_accept.window_start,
            self.auto_accept.minutes,
            self.auto_accept.enabled,
        )
    }

    pub fn within_threshold(&self, size_bytes: u64) -> bool {
        crate::transfer::policy::within_threshold(
            size_bytes,
            self.size_threshold_mb,
            self.size_threshold_mb > 0,
        )
    }

    /// 三条 OR 的组合入口：设置本身即「窗口 + 阈值」两条，配对由调用方补充。
    pub fn acceptance(&self, paired: bool, size_bytes: u64, now_ms: i64) -> Acceptance {
        decide(
            paired,
            self.window_open(now_ms),
            self.within_threshold(size_bytes),
        )
    }
}

#[cfg(test)]
#[path = "tests/settings.rs"]
mod tests;
