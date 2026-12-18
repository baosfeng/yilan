//! 设置 v2 存储层：唯一真源 `<config_dir>/yilan/settings.json`（契约 §4 + 文末「已拍板」段）。
//!
//! 写入协议（顺序不可反）：校验 → 写 `settings.json.tmp` → 上一版留 `settings.json.bak`
//! → `rename` 覆盖 → **落盘成功后才更新内存**。rename 失败时内存保持旧值，命令返回错误，
//! 磁盘与内存不分叉（契约 §4.2 第 1 条）。
//!
//! 本模块只做读写与归一，不依赖 Tauri；命令层在 [`commands`]，迁移执行在 [`migrate`]。

pub mod commands;
mod compat;
pub mod migrate;
pub mod window;

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::Serialize;
use serde_json::Value;
use yilan_core::settings2::{Section, SettingsV2};
use yilan_platform::paths;

#[cfg(test)]
const SETTINGS_FILE: &str = "settings.json";
const SETTINGS_TMP: &str = "settings.json.tmp";
const SETTINGS_BAK: &str = "settings.json.bak";

/// 可由 `settings_patch` 写入的顶层字段（camelCase，与 core 的 serde 一致）。
/// `version` / `migration` 由系统维护，禁止前端覆盖。
pub const WRITABLE_ROOTS: [&str; 16] = [
    "general",
    "appearance",
    "menuBar",
    "display",
    "settings",
    "scroll",
    "clipboard",
    "panel",
    "snip",
    "transfer",
    "token",
    "harness",
    "billing",
    "notify",
    "systemMonitor",
    "update",
];

/// 命令层错误：`{ code, field, message }`（契约 §7 `settings_patch` 失败返回）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsError {
    pub code: String,
    pub field: String,
    pub message: String,
}

impl SettingsError {
    fn new(code: &str, field: &str, message: impl Into<String>) -> Self {
        Self {
            code: code.to_string(),
            field: field.to_string(),
            message: message.into(),
        }
    }

    fn io(err: io::Error) -> Self {
        Self::new("write_failed", "$", err.to_string())
    }

    fn locked() -> Self {
        Self::new("locked", "$", "设置状态被占用")
    }

    fn no_config_dir() -> Self {
        Self::new("no_config_dir", "$", "拿不到配置目录，设置无法落盘")
    }
}

impl std::fmt::Display for SettingsError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{} ({})", self.message, self.field)
    }
}

impl std::error::Error for SettingsError {}

/// 进程内唯一的设置状态。
pub struct SettingsStore {
    path: Option<PathBuf>,
    inner: Mutex<SettingsV2>,
}

impl SettingsStore {
    pub fn new() -> Self {
        Self::at(paths::settings_path())
    }

    /// 指定路径（单测用）；`None` 表示没有配置目录，读走默认、写报错。
    pub fn at(path: Option<PathBuf>) -> Self {
        let settings = path.as_deref().map(read_settings).unwrap_or_default();
        Self {
            path,
            inner: Mutex::new(settings),
        }
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    pub fn current(&self) -> SettingsV2 {
        self.lock().map(|slot| slot.clone()).unwrap_or_default()
    }

    /// 深合并写入：对象逐层合并、数组与标量整体替换。
    pub fn patch(&self, patch: &Value) -> Result<SettingsV2, SettingsError> {
        validate_patch(patch, "")?;
        let mut guard = self.lock()?;
        let mut doc =
            serde_json::to_value(&*guard).unwrap_or_else(|_| SettingsV2::default().to_value());
        merge(&mut doc, patch);
        let parsed: SettingsV2 = serde_json::from_value(doc)
            .map_err(|err| SettingsError::new("invalid_value", "$", err.to_string()))?;
        self.commit(&mut guard, parsed.normalized())
    }

    /// 全量替换（迁移、恢复备份用）。
    pub fn replace(&self, next: SettingsV2) -> Result<SettingsV2, SettingsError> {
        let mut guard = self.lock()?;
        self.commit(&mut guard, next.normalized())
    }

    /// 恢复某个分类的默认值；其余段保持不变。
    pub fn reset_section(&self, section: Section) -> Result<SettingsV2, SettingsError> {
        let mut guard = self.lock()?;
        let mut doc =
            serde_json::to_value(&*guard).unwrap_or_else(|_| SettingsV2::default().to_value());
        let defaults = SettingsV2::default().to_value();
        if let Some(object) = doc.as_object_mut() {
            for root in section_roots(section) {
                let value = defaults.get(*root).cloned().unwrap_or(Value::Null);
                object.insert((*root).to_string(), value);
            }
        }
        let parsed: SettingsV2 = serde_json::from_value(doc).map_err(|err| {
            SettingsError::new(
                "invalid_value",
                section_roots(section).first().unwrap_or(&"$"),
                err.to_string(),
            )
        })?;
        self.commit(&mut guard, parsed.normalized())
    }

    /// 从 `.bak` 恢复上一版（契约 §4.4「一键从备份恢复」）。
    pub fn restore_backup(&self) -> Result<SettingsV2, SettingsError> {
        let path = self
            .path
            .as_deref()
            .ok_or_else(SettingsError::no_config_dir)?;
        let bak = path.with_file_name(SETTINGS_BAK);
        let previous = read_settings(&bak);
        if !bak.exists() {
            return Err(SettingsError::new(
                "no_backup",
                "$",
                "没有可恢复的 settings.json.bak",
            ));
        }
        self.replace(previous)
    }

    /// 落盘成功后才改内存；失败原样返回错误，内存不动。
    fn commit(
        &self,
        guard: &mut SettingsV2,
        next: SettingsV2,
    ) -> Result<SettingsV2, SettingsError> {
        let path = self
            .path
            .as_deref()
            .ok_or_else(SettingsError::no_config_dir)?;
        write_atomic(path, &next).map_err(SettingsError::io)?;
        *guard = next.clone();
        Ok(next)
    }

    fn lock(&self) -> Result<std::sync::MutexGuard<'_, SettingsV2>, SettingsError> {
        self.inner.lock().map_err(|_| SettingsError::locked())
    }
}

impl Default for SettingsStore {
    fn default() -> Self {
        Self::new()
    }
}

/// 分类 → JSON 顶层字段；`general` 覆盖通用段的所有根（菜单栏样式与排序也在该页）。
pub fn section_roots(section: Section) -> &'static [&'static str] {
    match section {
        Section::General => &["general", "display", "scroll", "menuBar", "settings"],
        Section::Appearance => &["appearance"],
        // M16.4 · G13：panel.lastPosition 归剪贴板页（面板位置）一起恢复默认。
        Section::Clipboard => &["clipboard", "panel"],
        Section::Snip => &["snip"],
        Section::Transfer => &["transfer"],
        // harness.sessionsRootPath 是 Token 页「DSH 兼容根目录」的顶层键（契约第 68 行），随 Token 段重置。
        Section::Token => &["token", "harness"],
        Section::Billing => &["billing"],
        Section::Notify => &["notify"],
        Section::System => &["systemMonitor"],
        Section::About => &["update"],
    }
}

/// 读设置：文件缺失 / 解析失败回默认（core 口径）。
pub fn read_settings(path: &Path) -> SettingsV2 {
    read_value(path)
        .map(|value| SettingsV2::from_value(&value).normalized())
        .unwrap_or_default()
}

/// 读原始 JSON（迁移需要区分「无 version 的 v1」与「已是 v2」）。
pub fn read_value(path: &Path) -> Option<Value> {
    let text = fs::read_to_string(path).ok()?;
    serde_json::from_str(&text).ok()
}

/// 原子写：tmp 写完 → 旧版复制为 .bak → rename 覆盖。
pub fn write_atomic(path: &Path, next: &SettingsV2) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let text = serde_json::to_string_pretty(next).map_err(io::Error::other)?;
    let tmp = path.with_file_name(SETTINGS_TMP);
    let result = (|| -> io::Result<()> {
        let mut file = File::create(&tmp)?;
        file.write_all(text.as_bytes())?;
        file.write_all(b"\n")?;
        file.sync_all()?;
        if path.exists() {
            // 备份失败不阻断写入（旧版仍可从系统备份找回），但日志留痕。
            if let Err(err) = fs::copy(path, path.with_file_name(SETTINGS_BAK)) {
                eprintln!("yilan: 备份旧设置失败 {err}");
            }
        }
        fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

/// patch 顶层字段白名单校验；更深层交给 serde 类型检查。
fn validate_patch(value: &Value, path: &str) -> Result<(), SettingsError> {
    let Some(object) = value.as_object() else {
        return Err(SettingsError::new(
            "invalid_patch",
            path,
            "patch 必须是对象",
        ));
    };
    for (key, child) in object {
        let next = if path.is_empty() {
            key.clone()
        } else {
            format!("{path}.{key}")
        };
        if path.is_empty() && !WRITABLE_ROOTS.contains(&key.as_str()) {
            return Err(SettingsError::new(
                "unknown_field",
                &next,
                format!("{key} 不是可写的设置段"),
            ));
        }
        if child.is_object() {
            validate_patch(child, &next)?;
        }
    }
    Ok(())
}

/// 深合并：对象逐层合并，其余类型整体替换（数组顺序即语义，不合并）。
fn merge(target: &mut Value, patch: &Value) {
    match (target, patch) {
        (Value::Object(target), Value::Object(patch)) => {
            for (key, value) in patch {
                match target.get_mut(key) {
                    Some(slot) => merge(slot, value),
                    None => {
                        target.insert(key.clone(), value.clone());
                    }
                }
            }
        }
        (target, patch) => *target = patch.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};
    use yilan_core::clipboard::ClipSettings;

    fn temp_path(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir()
            .join(format!("yilan-settings-{tag}-{nanos}"))
            .join(SETTINGS_FILE)
    }

    fn store(tag: &str) -> (SettingsStore, PathBuf) {
        let path = temp_path(tag);
        (SettingsStore::at(Some(path.clone())), path)
    }

    #[test]
    fn atomic_write_keeps_backup_and_leaves_no_tmp() {
        let (store, path) = store("atomic");
        let mut first = SettingsV2::default();
        first.clipboard.max_items = 42;
        store.replace(first).unwrap();
        let mut second = store.current();
        second.clipboard.max_items = 77;
        store.replace(second).unwrap();

        assert!(
            !path.with_file_name(SETTINGS_TMP).exists(),
            "tmp 必须被 rename 掉"
        );
        let backup = read_settings(&path.with_file_name(SETTINGS_BAK));
        assert_eq!(backup.clipboard.max_items, 42, ".bak 保留上一版");
        assert_eq!(read_settings(&path).clipboard.max_items, 77);
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn patch_merges_nested_objects_and_normalizes() {
        let (store, path) = store("patch");
        store
            .patch(&serde_json::json!({
                "clipboard": { "maxItems": 0 },
                "notify": { "inAppVolume": 7.5 },
            }))
            .unwrap();
        let current = store.current();
        assert_eq!(current.clipboard.max_items, 500, "≤0 回默认");
        assert_eq!(current.notify.in_app_volume, 1.0, "音量夹紧到 1.0");
        assert_eq!(read_settings(&path), current, "落盘内容与内存一致");
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn patch_accepts_rust_serde_camel_case_for_clipboard_and_transfer() {
        let (store, path) = store("casing");
        let next = store
            .patch(&serde_json::json!({
                "clipboard": { "imageOCREnabled": false, "ignoredBundleIDs": ["com.apple.safari"] },
                "transfer": { "autoAccept": { "sizeThresholdMB": 12 } },
            }))
            .unwrap();
        assert!(
            !next.clipboard.image_ocr_enabled,
            "imageOCREnabled 必须被 serde 接受"
        );
        assert_eq!(next.clipboard.ignored_bundle_ids, vec!["com.apple.safari"]);
        assert_eq!(next.transfer.auto_accept.size_threshold_mb, 12);
        assert_eq!(read_settings(&path), next, "落盘内容与内存一致");
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn patch_rejects_unknown_root_and_keeps_state() {
        let (store, path) = store("unknown");
        let before = store.current();
        let error = store
            .patch(&serde_json::json!({ "menubar": { "enabled": [] } }))
            .unwrap_err();
        assert_eq!(error.code, "unknown_field");
        assert_eq!(error.field, "menubar");
        assert_eq!(store.current(), before);
        assert!(!path.exists(), "失败不落盘");
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn reset_section_only_touches_its_roots() {
        let (store, path) = store("reset");
        store
            .patch(&serde_json::json!({
                "clipboard": { "maxItems": 42 },
                "appearance": { "theme": "dark" },
            }))
            .unwrap();
        let reset = store.reset_section(Section::Appearance).unwrap();
        assert_eq!(reset.clipboard.max_items, 42, "别的段不受影响");
        assert_eq!(reset.appearance, Default::default());
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn panel_last_position_patch_normalizes_and_resets_with_clipboard() {
        let (store, path) = store("panel-last-position");
        assert!(WRITABLE_ROOTS.contains(&"panel"), "panel 必须是可写顶层段");
        let next = store
            .patch(&serde_json::json!({ "panel": { "lastPosition": "0.25, 0.75" } }))
            .unwrap();
        assert_eq!(next.panel.last_position, "0.25,0.75");
        assert_eq!(read_settings(&path).panel.last_position, "0.25,0.75");
        let broken = store
            .patch(&serde_json::json!({ "panel": { "lastPosition": "9,0.5" } }))
            .unwrap();
        assert_eq!(broken.panel.last_position, "0.5,0.5", "越界回默认");
        store
            .patch(&serde_json::json!({ "panel": { "lastPosition": "0.1,0.2" } }))
            .unwrap();
        let reset = store.reset_section(Section::Clipboard).unwrap();
        assert_eq!(
            reset.panel.last_position, "0.5,0.5",
            "剪贴板页恢复默认一并重置面板位置"
        );
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn patch_accepts_harness_sessions_root_and_trims() {
        let (store, path) = store("harness");
        assert!(
            WRITABLE_ROOTS.contains(&"harness"),
            "harness 必须是可写顶层段"
        );
        let next = store
            .patch(&serde_json::json!({
                "harness": { "sessionsRootPath": "  /tmp/dsh-sessions  " },
            }))
            .unwrap();
        assert_eq!(
            next.harness.sessions_root_path, "/tmp/dsh-sessions",
            "非空路径 trim 后生效"
        );
        assert_eq!(
            store.current().harness.sessions_root_path,
            "/tmp/dsh-sessions"
        );
        assert_eq!(
            read_settings(&path).harness.sessions_root_path,
            "/tmp/dsh-sessions",
            "落盘内容与内存一致"
        );
        let cleared = store
            .patch(&serde_json::json!({ "harness": { "sessionsRootPath": "   " } }))
            .unwrap();
        assert_eq!(
            cleared.harness.sessions_root_path, "",
            "全空白归一为空 = 用默认根"
        );
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn reset_token_section_also_resets_harness_root() {
        let (store, path) = store("reset-token");
        store
            .patch(&serde_json::json!({
                "token": { "selectedSource": "opencode", "autoIndex": { "enabled": false } },
                "harness": { "sessionsRootPath": "/tmp/dsh" },
                "clipboard": { "maxItems": 42 },
            }))
            .unwrap();
        let reset = store.reset_section(Section::Token).unwrap();
        assert_eq!(reset.token, Default::default(), "token 段回默认");
        assert_eq!(
            reset.harness,
            Default::default(),
            "Token 页的 DSH 兼容根目录 harness.sessionsRootPath 随 Token 段重置"
        );
        assert_eq!(reset.clipboard.max_items, 42, "别的段不受影响");
        assert!(section_roots(Section::Token).contains(&"harness"));
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn write_failure_keeps_memory_unchanged() {
        let base = temp_path("blocked");
        let parent = base.parent().unwrap().to_path_buf();
        fs::create_dir_all(&parent).unwrap();
        // 让 settings.json 的「父目录」变成一个普通文件，create_dir_all 必然失败。
        let blocked = parent.join("blocked").join(SETTINGS_FILE);
        fs::write(parent.join("blocked"), b"not a dir").unwrap();
        let store = SettingsStore::at(Some(blocked));
        let before = store.current();
        let mut next = before.clone();
        next.clipboard.max_items = 9;
        let error = store.replace(next).unwrap_err();
        assert_eq!(error.code, "write_failed");
        assert_eq!(store.current(), before, "落盘失败内存不动");
        let _ = fs::remove_dir_all(&parent);
    }

    #[test]
    fn restore_backup_returns_previous_version() {
        let (store, path) = store("restore");
        let mut first = SettingsV2::default();
        first.clipboard.max_items = 42;
        store.replace(first).unwrap();
        let mut second = store.current();
        second.clipboard.max_items = 77;
        store.replace(second).unwrap();
        let restored = store.restore_backup().unwrap();
        assert_eq!(restored.clipboard.max_items, 42);
        assert_eq!(read_settings(&path).clipboard.max_items, 42);
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn clipboard_adapter_round_trips_v1_settings() {
        let (store, path) = store("clipboard");
        let clip = ClipSettings {
            max_items: 123,
            capture_mode: "on_demand".into(),
            pin_to: "bottom".into(),
            link_preview_enabled: false,
            lock_enabled: true,
            lock_timeout_secs: 45,
            hotkey: yilan_core::clipboard::Hotkey {
                key: "b".into(),
                ..Default::default()
            },
            ..Default::default()
        };
        let saved = store.update_clipboard(clip.clone());
        assert_eq!(saved.max_items, 123);
        assert!(!saved.link_preview_enabled);
        assert!(saved.lock_enabled);
        assert_eq!(saved.lock_timeout_secs, 45);
        assert_eq!(saved.pin_to, "bottom");
        assert_eq!(store.current_clipboard(), saved);
        let on_disk = read_settings(&path);
        assert_eq!(on_disk.clipboard.max_items, 123);
        assert_eq!(on_disk.clipboard.capture_mode, "on_demand");
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }
}
