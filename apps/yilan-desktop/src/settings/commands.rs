//! 设置 / 自启 / 权限 / 关于的 Tauri 命令层（契约 §7）。
//!
//! 返回值一律是 core 的 v2 结构序列化结果（camelCase），命令层不做命名转换；
//! 写失败返回 `{ code, field, message }` 且内存/磁盘都保持旧值。

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::Serialize;
use serde_json::json;
use tauri::{AppHandle, Emitter, State};
use yilan_core::settings2::permissions::{self, PermissionInput, PermissionRow};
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
    if patch
        .get("clipboard")
        .and_then(|value| value.get("lockEnabled"))
        .and_then(|value| value.as_bool())
        == Some(false)
        && yilan_platform::paths::clipboard_lock_path().is_some_and(|path| path.is_file())
    {
        // 口令与静态加密绑定：关掉 lockEnabled 只能走清除口令（校验当前口令 → 解密）。
        return Err(SettingsError {
            code: "passcode_required".into(),
            field: "clipboard.lockEnabled".into(),
            message:
                "关闭口令锁屏会解除静态加密：请先在「剪贴板 → 口令锁屏」清除口令（需当前口令）"
                    .into(),
        });
    }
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
    if parsed == Section::Clipboard
        && yilan_platform::paths::clipboard_lock_path().is_some_and(|path| path.is_file())
    {
        return Err(SettingsError {
            code: "passcode_required".into(),
            field: "section".into(),
            message: "存在口令时不能重置剪贴板设置（含口令锁屏）：请先清除口令".into(),
        });
    }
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

/// M14.1 系统权限页快照：五类固定顺序（屏幕录制 / 辅助功能 / 通知 / 剪贴板 / 开机自启）。
/// 状态来源：`yilan_platform::permission::snapshot()` + 通知插件授权态 + `autostart::status()`；
/// 归一（缺项→unknown、剪贴板强制 not_applicable）在 core 的纯函数里。
#[tauri::command]
pub fn permissions_snapshot(app: AppHandle) -> Vec<PermissionRow> {
    let notification = notification_state(&app);
    let raw: Vec<PermissionInput> = yilan_platform::permission::snapshot()
        .into_iter()
        .map(|item| PermissionInput {
            kind: item.kind.to_string(),
            state: if item.kind == "notifications" {
                notification.to_string()
            } else {
                item.state.to_string()
            },
            actionable: item.actionable,
            deep_link: item.deep_link.map(str::to_string),
        })
        .collect();
    let autostart = yilan_platform::autostart::status();
    // 有 reason 表示登记态读取失败 / 降级：不把「读不到」伪装成未开启。
    let (state, detail) = if autostart.reason.is_some() {
        (None, autostart.reason.as_deref())
    } else {
        (Some(autostart.enabled), None)
    };
    permissions::normalize(&raw, state, detail)
}

/// 权限页「打开系统设置」深链（含开机自启的登录项入口）。未知 kind 返回 false 且不启动进程。
#[tauri::command]
pub fn permissions_open_settings(kind: String) -> bool {
    let Some(link) = yilan_core::settings2::permissions::deep_link(&kind) else {
        return false;
    };
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("/usr/bin/open")
            .arg(link)
            .status()
            .map(|status| status.success())
            .unwrap_or(false)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = link;
        false
    }
}

/// 权限申请结果：`requested` 表示本次确实调用了系统原生申请入口（可能已弹窗）。
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PermissionRequestResult {
    pub kind: String,
    pub requested: bool,
    pub state: String,
}

/// 用户显式点击「授权」时调用：屏幕录制 / 辅助功能走 macOS 原生申请；
/// 通知走通知插件（已有权限则跳过）；其余类型没有应用内申请入口，只回读当前状态。
#[tauri::command]
pub fn system_permission_request(app: AppHandle, kind: String) -> PermissionRequestResult {
    if kind == "notifications" {
        return request_notifications(&app, kind);
    }
    if let Some(outcome) = yilan_platform::permission::request(&kind) {
        return PermissionRequestResult {
            kind,
            requested: outcome.requested,
            state: outcome.state.to_string(),
        };
    }
    // clipboard / autostart / 未知类型：不适用，返回归一快照里的当前状态。
    let state = permissions_snapshot(app)
        .into_iter()
        .find(|row| row.kind == kind)
        .map(|row| row.state)
        .unwrap_or_else(|| "unknown".to_string());
    PermissionRequestResult {
        kind,
        requested: false,
        state,
    }
}

/// 通知权限：复用通知插件的读取 / 申请；已有权限直接跳过，不重复打扰。
fn request_notifications(app: &AppHandle, kind: String) -> PermissionRequestResult {
    use tauri_plugin_notification::NotificationExt;
    let before = notification_state(app);
    if before == "granted" {
        return PermissionRequestResult {
            kind,
            requested: false,
            state: before.to_string(),
        };
    }
    if let Err(err) = app.notification().request_permission() {
        eprintln!("yilan: 请求通知权限失败 {err}");
    }
    PermissionRequestResult {
        kind,
        requested: true,
        state: notification_state(app).to_string(),
    }
}

/// Token 设置页的「解压工具」状态：索引器用内嵌 libzstd 流式解码，不依赖外部命令。
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DecompressorInfo {
    pub name: String,
    pub available: bool,
    pub detail: String,
}

/// 一个 Token 数据源的会话目录（与索引线程同一份 `SourceRoots`）。
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TokenSourceDir {
    pub id: String,
    pub label: String,
    pub dir: String,
    pub present: bool,
}

/// Token 设置页数据：真实会话目录 + 索引器运行态 + 解压探针，全部来自现有索引线程。
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TokenSettingsOverview {
    pub sources: Vec<TokenSourceDir>,
    pub available: bool,
    pub error: Option<String>,
    pub indexing: bool,
    pub indexed_files: u32,
    pub total_files: u32,
    pub event_count: u64,
    pub last_scan_ms: Option<i64>,
    pub decompressor: DecompressorInfo,
}

#[tauri::command]
pub fn token_settings_overview(
    state: State<'_, Arc<crate::token::TokenState>>,
) -> TokenSettingsOverview {
    let status = state.status();
    TokenSettingsOverview {
        sources: token_source_dirs(&state.effective_roots()),
        available: status.available,
        error: status.error,
        indexing: status.indexing,
        indexed_files: status.indexed_files,
        total_files: status.total_files,
        event_count: status.event_count,
        last_scan_ms: status.last_scan_ms,
        decompressor: decompressor_status(),
    }
}

/// 四个来源的会话目录：生效根（启用过滤 + rootPath / harness 覆写）与索引线程同一份。
/// 来源被禁用时展示默认目录，但 present 只按生效根判断（禁用来源永不显示「已发现」）。
fn token_source_dirs(effective: &yilan_token::SourceRoots) -> Vec<TokenSourceDir> {
    let defaults = crate::token::index::roots_from_env();
    let present = effective.present();
    let root_of =
        |roots: &yilan_token::SourceRoots, source: yilan_core::token::TokenSource| match source {
            yilan_core::token::TokenSource::Dsh => roots.dsh.clone(),
            yilan_core::token::TokenSource::ClaudeCode => roots.claude_code.clone(),
            yilan_core::token::TokenSource::Codex => roots.codex.clone(),
            // 与 `token.source.opencode.rootPath` 同口径：storage 根（present 仍校验其下 message/ 存在）。
            yilan_core::token::TokenSource::OpenCode => roots.opencode_storage.clone(),
            yilan_core::token::TokenSource::Gemini => roots.gemini.clone(),
            yilan_core::token::TokenSource::Copilot => roots.copilot.clone(),
            yilan_core::token::TokenSource::OpenClaw => roots.openclaw.clone(),
        };
    yilan_core::token::TokenSource::ALL
        .iter()
        .map(|source| {
            let path = root_of(effective, *source).or_else(|| root_of(&defaults, *source));
            TokenSourceDir {
                id: source.as_str().to_string(),
                label: source.label().to_string(),
                dir: path
                    .as_deref()
                    .map(display_home_path)
                    .unwrap_or_else(|| "—".to_string()),
                present: present.iter().any(|(candidate, _)| candidate == source),
            }
        })
        .collect()
}

/// 展示用：HOME 前缀缩成 `~`（与 mock / 设置页其他路径文案一致）。
fn display_home_path(path: &Path) -> String {
    if let Some(home) = std::env::var_os("HOME") {
        if let Ok(rest) = path.strip_prefix(PathBuf::from(home)) {
            let rest = rest.display().to_string();
            return if rest.is_empty() {
                "~".to_string()
            } else {
                format!("~/{rest}")
            };
        }
    }
    path.display().to_string()
}

/// `printf 'probe\n' | zstd -q -c` 的 19 字节帧：验证内嵌解码器真能解 zstd。
const ZSTD_PROBE_FRAME: [u8; 19] = [
    0x28, 0xb5, 0x2f, 0xfd, 0x04, 0x58, 0x31, 0x00, 0x00, 0x70, 0x72, 0x6f, 0x62, 0x65, 0x0a, 0x64,
    0x55, 0xf8, 0x0c,
];

fn decompressor_status() -> DecompressorInfo {
    let available = yilan_token::scan_reader(&ZSTD_PROBE_FRAME[..], "probe").is_ok();
    DecompressorInfo {
        name: "zstd（内嵌 libzstd）".to_string(),
        available,
        detail: if available {
            "流式解码探针通过；无需外部解压工具"
        } else {
            "解码探针失败"
        }
        .to_string(),
    }
}

#[tauri::command]
pub fn notify_preview(app: AppHandle, event: String) -> bool {
    use yilan_core::settings2::NotificationEvent;
    match NotificationEvent::parse(&event) {
        Some(parsed) => crate::notify::deliver::deliver_preview(&app, parsed),
        None => false,
    }
}

/// 路径选择类型：设置页只暴露目录与单个文件两种选择器。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PickKind {
    Directory,
    File,
}

/// `kind` 缺省按目录；未知值中文报错（在打开任何原生面板之前拒绝）。
fn parse_pick_kind(kind: Option<&str>) -> Result<PickKind, String> {
    match kind.unwrap_or("directory") {
        "directory" => Ok(PickKind::Directory),
        "file" => Ok(PickKind::File),
        other => Err(format!("不支持的路径选择类型：{other}")),
    }
}

/// 系统路径选择（契约 §7）：`kind = directory | file`，取消返回 `null`；其它 kind 中文报错。
/// 真实原生对话框在 `yilan_platform::dialog`，这里只做分类与文件类型白名单。
/// `NSOpenPanel` 必须在主线程运行：Tauri 同步命令若已在主线程则直接调用，
/// 否则经 `run_on_main_thread` 投递并等结果（取消路径同样返回 `Ok(None)`）。
#[tauri::command]
pub fn settings_pick_directory(
    app: AppHandle,
    kind: Option<String>,
) -> Result<Option<String>, String> {
    let parsed = parse_pick_kind(kind.as_deref())?;
    let run = move || match parsed {
        PickKind::Directory => yilan_platform::dialog::pick_directory("选择目录"),
        PickKind::File => {
            yilan_platform::dialog::pick_file("选择音效文件", &yilan_core::sound::AUDIO_EXTENSIONS)
        }
    };
    if yilan_platform::dialog::is_main_thread() {
        return run();
    }
    let (sender, receiver) = std::sync::mpsc::channel();
    app.run_on_main_thread(move || {
        let _ = sender.send(run());
    })
    .map_err(|err| format!("无法打开路径选择器：{err}"))?;
    receiver
        .recv()
        .map_err(|_| "路径选择器未返回结果".to_string())?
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

    #[test]
    fn embedded_zstd_probe_decodes_ready() {
        let info = decompressor_status();
        assert!(info.available, "内嵌 zstd 探针必须通过：{}", info.detail);
        assert!(info.detail.contains("通过"));
        assert!(info.name.contains("zstd"));
    }

    #[test]
    fn token_overview_serializes_camel_case() {
        let overview = TokenSettingsOverview {
            sources: vec![TokenSourceDir {
                id: "dsh".into(),
                label: "DSH".into(),
                dir: "~/.dsh/sessions".into(),
                present: true,
            }],
            available: true,
            error: None,
            indexing: false,
            indexed_files: 3,
            total_files: 4,
            event_count: 5,
            last_scan_ms: Some(6),
            decompressor: DecompressorInfo {
                name: "zstd".into(),
                available: true,
                detail: "ok".into(),
            },
        };
        let value = serde_json::to_value(&overview).unwrap();
        for key in [
            "sources",
            "indexedFiles",
            "totalFiles",
            "eventCount",
            "lastScanMs",
            "decompressor",
        ] {
            assert!(value.get(key).is_some(), "缺字段 {key}");
        }
        assert!(value.get("indexed_files").is_none());
    }

    #[test]
    fn pick_kind_defaults_to_directory_and_rejects_unknown() {
        assert_eq!(parse_pick_kind(None), Ok(PickKind::Directory));
        assert_eq!(parse_pick_kind(Some("directory")), Ok(PickKind::Directory));
        assert_eq!(parse_pick_kind(Some("file")), Ok(PickKind::File));
        let error = parse_pick_kind(Some("bogus")).unwrap_err();
        assert!(error.contains("不支持的路径选择类型"), "{error}");
    }

    #[test]
    fn changed_sections_reports_harness_as_a_writable_root() {
        let sections = changed_sections(&json!({ "harness": { "sessionsRootPath": "/tmp/dsh" } }));
        assert_eq!(
            sections,
            vec!["harness".to_string()],
            "harness 顶层键原样进 settings:changed"
        );
        assert!(
            super::super::WRITABLE_ROOTS.contains(&"harness"),
            "settings_patch 校验的顶层白名单含 harness"
        );
    }

    #[test]
    fn token_source_dirs_include_all_seven_sources_in_order() {
        let paths = token_source_dirs(&yilan_token::SourceRoots::from_home(Path::new(
            "/tmp/demo-home",
        )));
        let ids: Vec<_> = paths.iter().map(|row| row.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "dsh",
                "claude-code",
                "codex",
                "opencode",
                "gemini",
                "copilot",
                "openclaw"
            ]
        );
        let labels: Vec<_> = paths.iter().map(|row| row.label.as_str()).collect();
        assert!(labels.contains(&"Gemini CLI"));
        assert!(labels.contains(&"GitHub Copilot CLI"));
        assert!(labels.contains(&"OpenClaw"));
        let gemini = paths.iter().find(|row| row.id == "gemini").unwrap();
        // 用 Path 组件比较：Windows 输出反斜杠，字符串后缀 ".gemini/tmp" 会误判。
        assert!(
            Path::new(&gemini.dir).ends_with(Path::new(".gemini").join("tmp")),
            "{}",
            gemini.dir
        );
        let copilot = paths.iter().find(|row| row.id == "copilot").unwrap();
        assert!(
            Path::new(&copilot.dir).ends_with(".copilot"),
            "{}",
            copilot.dir
        );
        let openclaw = paths.iter().find(|row| row.id == "openclaw").unwrap();
        assert!(
            Path::new(&openclaw.dir).ends_with(".openclaw"),
            "{}",
            openclaw.dir
        );
        assert!(paths.iter().all(|row| !row.present));
    }
}

/// 打开设置窗口（前端页头「设置」入口与托盘右键菜单都用这条）。
#[tauri::command]
pub fn settings_open(app: tauri::AppHandle) -> Result<bool, String> {
    crate::settings::window::open(&app).map(|_| true)
}
