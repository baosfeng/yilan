//! 设置 / 自启 / 权限 / 关于的 Tauri 命令层（契约 §7）。
//!
//! 返回值一律是 core 的 v2 结构序列化结果（camelCase），命令层不做命名转换；
//! 写失败返回 `{ code, field, message }` 且内存/磁盘都保持旧值。

use std::sync::Arc;

use serde::Serialize;
use serde_json::json;
use tauri::{AppHandle, Emitter, State};
use yilan_core::settings2::{Section, SettingsV2};

use super::migrate::MigrationStatus;
use super::{SettingsError, SettingsStore};

pub const SETTINGS_CHANGED_EVENT: &str = "settings:changed";
pub const AUTOSTART_CHANGED_EVENT: &str = "autostart:changed";

fn emit_changed(app: &AppHandle, sections: Vec<String>) {
    if let Err(err) = app.emit(SETTINGS_CHANGED_EVENT, sections) {
        eprintln!("yilan: 广播设置变更失败 {err}");
    }
}

fn changed_sections(patch: &serde_json::Value) -> Vec<String> {
    patch
        .as_object()
        .map(|object| object.keys().cloned().collect())
        .unwrap_or_default()
}

#[tauri::command]
pub fn settings_get(store: State<'_, Arc<SettingsStore>>) -> SettingsV2 {
    store.current()
}

#[tauri::command]
pub fn settings_patch(
    app: AppHandle,
    store: State<'_, Arc<SettingsStore>>,
    patch: serde_json::Value,
) -> Result<SettingsV2, SettingsError> {
    let sections = changed_sections(&patch);
    let next = store.patch(&patch)?;
    emit_changed(&app, sections);
    Ok(next)
}

#[tauri::command]
pub fn settings_reset_section(
    app: AppHandle,
    store: State<'_, Arc<SettingsStore>>,
    section: String,
) -> Result<SettingsV2, SettingsError> {
    let parsed = parse_section(&section).ok_or_else(|| SettingsError {
        code: "unknown_section".into(),
        field: "section".into(),
        message: format!("{section} 不是已知分类"),
    })?;
    let next = store.reset_section(parsed)?;
    emit_changed(&app, vec![section]);
    Ok(next)
}

/// M1 命令保留（同一写入口）：`enabled` 即 v2 的 `menuBar.metrics`。
#[tauri::command]
pub fn settings_set_menubar(
    app: AppHandle,
    store: State<'_, Arc<SettingsStore>>,
    enabled: Vec<String>,
    unit_compact: bool,
) -> SettingsV2 {
    let config = yilan_core::menubar::MenubarConfig {
        enabled: yilan_core::menubar::parse_enabled(&enabled),
        unit_compact,
    };
    let next = store.update_menubar(config);
    emit_changed(&app, vec!["menuBar".into()]);
    next
}

#[tauri::command]
pub fn settings_migration_status(store: State<'_, Arc<SettingsStore>>) -> MigrationStatus {
    super::migrate::status(store.path(), &store.current())
}

#[tauri::command]
pub fn settings_restore_backup(
    app: AppHandle,
    store: State<'_, Arc<SettingsStore>>,
) -> Result<SettingsV2, SettingsError> {
    let next = store.restore_backup()?;
    emit_changed(&app, vec!["backup".into()]);
    Ok(next)
}

/// 自启：读系统登记态（契约 §6「读系统登记态为准，偏好只记意图」）。
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AutostartDto {
    pub enabled: bool,
    pub reason: Option<String>,
}

impl From<yilan_platform::autostart::AutostartState> for AutostartDto {
    fn from(state: yilan_platform::autostart::AutostartState) -> Self {
        Self {
            enabled: state.enabled,
            reason: state.reason,
        }
    }
}

#[tauri::command]
pub fn autostart_get() -> AutostartDto {
    yilan_platform::autostart::status().into()
}

#[tauri::command]
pub fn autostart_set(
    app: AppHandle,
    store: State<'_, Arc<SettingsStore>>,
    enabled: bool,
) -> AutostartDto {
    let state = yilan_platform::autostart::set(enabled);
    // 偏好只记「实际生效」的意图：注册失败回滚成 false，开关不会显示为开。
    let _ = store.patch(&json!({ "general": { "launchAtStartup": state.enabled } }));
    let _ = app.emit(AUTOSTART_CHANGED_EVENT, state.enabled);
    state.into()
}

#[tauri::command]
pub fn system_permission_status(
    app: AppHandle,
) -> Vec<yilan_platform::permission::PermissionSnapshot> {
    let mut snapshot = yilan_platform::permission::snapshot();
    let notification = notification_state(&app);
    for item in snapshot.iter_mut() {
        if item.kind == "notifications" {
            item.state = notification;
        }
    }
    snapshot
}

#[tauri::command]
pub fn system_permission_open(kind: String) -> bool {
    yilan_platform::permission::open_settings(&kind)
}

/// 契约 §7 的命令名是 `system_permission_open`，任务书写作 `_open_settings`；两个名字都注册。
#[tauri::command]
pub fn system_permission_open_settings(kind: String) -> bool {
    yilan_platform::permission::open_settings(&kind)
}

#[tauri::command]
pub fn notify_preview(app: AppHandle, event: String) -> bool {
    use yilan_core::settings2::NotificationEvent;
    match NotificationEvent::parse(&event) {
        Some(parsed) => crate::notify::deliver::deliver_preview(&app, parsed),
        None => false,
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AboutInfo {
    pub version: String,
    pub build: String,
    pub repo: String,
}

#[tauri::command]
pub fn about_info() -> AboutInfo {
    AboutInfo {
        version: env!("CARGO_PKG_VERSION").to_string(),
        build: option_env!("YILAN_BUILD").unwrap_or("dev").to_string(),
        repo: option_env!("CARGO_PKG_REPOSITORY")
            .unwrap_or("")
            .to_string(),
    }
}

fn notification_state(app: &AppHandle) -> &'static str {
    use tauri_plugin_notification::{NotificationExt, PermissionState};
    match app.notification().permission_state() {
        Ok(PermissionState::Granted) => "granted",
        Ok(PermissionState::Denied) => "denied",
        _ => "unknown",
    }
}

/// 分类解析；兼容设置窗口侧栏的分类 id（providers / notifications / capture）。
pub fn parse_section(text: &str) -> Option<Section> {
    match text.trim() {
        "general" => Some(Section::General),
        "appearance" => Some(Section::Appearance),
        "clipboard" => Some(Section::Clipboard),
        "capture" | "snip" => Some(Section::Snip),
        "transfer" => Some(Section::Transfer),
        "token" => Some(Section::Token),
        "providers" | "billing" => Some(Section::Billing),
        "notifications" | "notify" => Some(Section::Notify),
        "system" => Some(Section::System),
        "about" => Some(Section::About),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_sidebar_section_parses() {
        for id in [
            "general",
            "appearance",
            "providers",
            "clipboard",
            "capture",
            "transfer",
            "notifications",
            "token",
            "system",
            "about",
        ] {
            assert!(parse_section(id).is_some(), "{id} 应可解析");
        }
        assert_eq!(parse_section("nope"), None);
    }

    #[test]
    fn settings_payload_uses_camel_case_roots() {
        let value = SettingsV2::default().to_value();
        for root in ["menuBar", "systemMonitor", "general", "migration"] {
            assert!(value.get(root).is_some(), "缺少 v2 根字段 {root}");
        }
        assert!(value.get("menubar").is_none(), "不得再输出旧根名");
    }
}

/// 打开设置窗口（前端页头「设置」入口与托盘右键菜单都用这条）。
#[tauri::command]
pub fn settings_open(app: tauri::AppHandle) -> Result<bool, String> {
    crate::settings::window::open(&app).map(|_| true)
}
