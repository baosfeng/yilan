//! 六个截图全局热键：注册 / 重注册 / 分发到启动模式。
//!
//! 键位到动作的纯映射在 `yilan_core::snip::hotkey`（非法 / 重复 / 缺省回落都在 core 判）；
//! 这里只做三件事：把 `Chord` 翻成系统键码注册、设置变更时重注册、把触发的动作交给
//! 现有入口（区域 / 窗口 / 滚动 / OCR 走覆盖层并按模式自动开始，全屏直接抓屏落盘，
//! 贴图优先找回穿透贴图、否则走恢复池）。

use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Listener, Manager, State};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};
#[cfg(target_os = "macos")]
use tauri_plugin_notification::{NotificationExt, PermissionState};
use yilan_core::settings2::features::SnipHotkeys;
use yilan_core::snip::geometry::Rect;
use yilan_core::snip::hotkey::{Chord, Issue, Modifier, Plan, SnipAction};
use yilan_core::snip::hotkey_conflict::{configured_hotkeys, conflict_matrix};
use yilan_platform::snip::{capture_region, list_displays, SnipRect};

use super::{export, Phase, RectDto, SnipEvent, SnipMode, SnipState, UPDATED_EVENT};
use crate::settings::commands::SETTINGS_CHANGED_EVENT;
use crate::settings::SettingsStore;

/// 重注册完成后的广播：载荷是六个动作的最新状态（设置页据此刷新提示行）。
pub const HOTKEYS_EVENT: &str = "yilan://snip-hotkeys";
/// 触发了尚未落地的动作：面板 toast 与系统通知共用这条载荷。
pub const HINT_EVENT: &str = "yilan://snip-hotkey-hint";

/// 一个热键的注册结果（设置页一行提示的唯一数据源）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HotkeyStatus {
    /// 动作 slug：region / window / fullScreen / scroll / ocr / pin
    pub action: String,
    pub label: String,
    /// 生效的 accelerator 串（决策用）
    pub chord: String,
    /// 展示串：⌃⇧S
    pub display: String,
    /// ok / invalid / duplicate / occupied / unsupported
    pub state: String,
    pub detail: Option<String>,
    /// 该动作的行为是否已落地（false = 注册后只给「随 M11 落地」提示）
    pub implemented: bool,
    pub note: Option<String>,
}

/// 热键运行态：上一轮注册的键（重注册前逐个注销）+ 最近一次状态。
#[derive(Default)]
pub struct HotkeyRuntime {
    registered: Mutex<Vec<Shortcut>>,
    statuses: Mutex<Vec<HotkeyStatus>>,
    applied: Mutex<SnipHotkeys>,
}

impl HotkeyRuntime {
    pub fn statuses(&self) -> Vec<HotkeyStatus> {
        self.statuses
            .lock()
            .map(|statuses| statuses.clone())
            .unwrap_or_default()
    }

    fn take_registered(&self) -> Vec<Shortcut> {
        self.registered
            .lock()
            .map(|mut registered| std::mem::take(&mut *registered))
            .unwrap_or_default()
    }

    fn applied(&self) -> SnipHotkeys {
        self.applied
            .lock()
            .map(|hotkeys| hotkeys.clone())
            .unwrap_or_default()
    }

    fn replace(
        &self,
        registered: Vec<Shortcut>,
        statuses: Vec<HotkeyStatus>,
        applied: SnipHotkeys,
    ) {
        if let Ok(mut slot) = self.registered.lock() {
            *slot = registered;
        }
        if let Ok(mut slot) = self.statuses.lock() {
            *slot = statuses;
        }
        if let Ok(mut slot) = self.applied.lock() {
            *slot = applied;
        }
    }
}

/// 启动时注册六个键，并订阅设置变更（改 `snip.hotkeys` 后旧键失效、新键立即生效）。
pub fn install(app: &AppHandle, state: Arc<SnipState>, settings: Arc<SettingsStore>) {
    let runtime = Arc::new(HotkeyRuntime::default());
    app.manage(Arc::clone(&runtime));
    apply(app, &runtime, &state, &settings.current().snip.hotkey);
    spawn_selftest(app, Arc::clone(&settings), Arc::clone(&runtime));
    spawn_action_selftest(app, Arc::clone(&state));
    watch(app, state, settings, runtime);
}

/// 开发/自检逃生口（与 `YILAN_SNIP_SELFTEST` 同性质）。
///
/// `YILAN_SNIP_HOTKEY_SELFTEST="fullScreen=ctrl+shift+9;pin=region"`：启动 2.5s 后按
/// 设置页同一条 `SettingsStore::patch` 改键，再照 `settings_patch` 命令的样子 emit
/// `settings:changed`，用于验收「改键即时重注册、旧键失效」。`value` 也可以写动作 slug
/// （例 `pin=region` 表示把 pin 设成 region 当前的键）。
fn spawn_selftest(app: &AppHandle, settings: Arc<SettingsStore>, runtime: Arc<HotkeyRuntime>) {
    let Ok(spec) = std::env::var("YILAN_SNIP_HOTKEY_SELFTEST") else {
        return;
    };
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(2500));
        let before = settings.current().snip.hotkey;
        let mut patch = serde_json::Map::new();
        for part in spec.split(';') {
            let Some((field, value)) = part.split_once('=') else {
                continue;
            };
            let field = field.trim();
            if field.is_empty() {
                continue;
            }
            let value = value.trim();
            let current = settings.current().snip.hotkey;
            let resolved = SnipAction::ALL
                .into_iter()
                .find(|action| action.as_str() == value)
                .map(|action| action.configured(&current).to_string())
                .unwrap_or_else(|| value.to_string());
            patch.insert(field.to_string(), serde_json::json!(resolved));
        }
        if patch.is_empty() {
            return;
        }
        match settings.patch(&serde_json::json!({ "snip": { "hotkey": patch } })) {
            Ok(next) => {
                eprintln!(
                    "yilan: 热键自检已写入设置（fullScreen={}，pin={}）",
                    next.snip.hotkey.full_screen, next.snip.hotkey.pin
                );
                let _ = app.emit(SETTINGS_CHANGED_EVENT, vec!["snip".to_string()]);
                std::thread::sleep(Duration::from_millis(1200));
                for status in runtime.statuses() {
                    eprintln!(
                        "yilan: 热键自检 {} {} → {}（{}）",
                        status.label, status.display, status.state, status.chord
                    );
                }
                // 改键自检：旧键在插件里的注册态必须是 false、新键必须是 true
                // （OS 级热键随 unregister 一并撤销；不需要真实按键即可断言注册表）。
                for action in SnipAction::ALL {
                    let old = action.configured(&before).to_string();
                    let new = action.configured(&next.snip.hotkey).to_string();
                    if old == new {
                        continue;
                    }
                    let old_registered = Chord::parse(&old)
                        .and_then(|chord| to_shortcut(&chord))
                        .is_some_and(|shortcut| app.global_shortcut().is_registered(shortcut));
                    // 只有状态 ok 的动作才算「新键注册成功」；改键后变成 duplicate 的动作
                    // 即使该键被别的动作占着，它自己并没有注册。
                    let new_ok = runtime
                        .statuses()
                        .into_iter()
                        .find(|status| status.action == action.as_str())
                        .is_some_and(|status| status.state == "ok");
                    let new_registered = new_ok
                        && Chord::parse(&new)
                            .and_then(|chord| to_shortcut(&chord))
                            .is_some_and(|shortcut| app.global_shortcut().is_registered(shortcut));
                    eprintln!(
                        "yilan: 热键自检 {} 改键 {} → {}：旧键已注册={}，新键已注册={}",
                        action.label(),
                        old,
                        new,
                        old_registered,
                        new_registered
                    );
                }
            }
            Err(error) => eprintln!("yilan: 热键自检写设置失败 {error}"),
        }
    });
}

/// 动作自检：`YILAN_SNIP_HOTKEY_ACTION_SELFTEST=pin` 不经全局键盘（不抢用户输入），
/// 直接调 [`perform`]，用于隔离环境验证 ⌃⇧P 的恢复链路。只接受 `pin`：其余动作会拉起
/// 覆盖层或抓屏，自检不该碰用户屏幕。
fn spawn_action_selftest(app: &AppHandle, state: Arc<SnipState>) {
    let Ok(raw) = std::env::var("YILAN_SNIP_HOTKEY_ACTION_SELFTEST") else {
        return;
    };
    let action = SnipAction::ALL
        .into_iter()
        .find(|item| item.as_str() == raw.trim());
    let Some(action) = action else {
        eprintln!("yilan: 热键动作自检：未知动作 {raw}");
        return;
    };
    if action == SnipAction::Pin {
        let app = app.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(2500));
            #[cfg(target_os = "macos")]
            {
                // 先把现有贴图关进恢复池，再走 ⌃⇧P 同一条动作分发。
                let ids: Vec<u64> = state
                    .pin_registry()
                    .lock()
                    .map(|pins| pins.pins().iter().map(|pin| pin.id).collect())
                    .unwrap_or_default();
                for id in ids {
                    match state.pin_close(id, false) {
                        Ok(()) => eprintln!("yilan: 热键动作自检：贴图 {id} 已关闭进恢复池"),
                        Err(error) => {
                            eprintln!("yilan: 热键动作自检：贴图 {id} 进恢复池失败 {error}")
                        }
                    }
                }
                std::thread::sleep(Duration::from_millis(300));
            }
            perform(&app, &state, action);
        });
        return;
    }
    eprintln!("yilan: 热键动作自检只支持 pin（其余动作会拉起覆盖层或抓屏）");
}

/// 任何写设置的入口（设置页 / 恢复备份 / 托盘）都会 emit `settings:changed`。
fn watch(
    app: &AppHandle,
    state: Arc<SnipState>,
    settings: Arc<SettingsStore>,
    runtime: Arc<HotkeyRuntime>,
) {
    let app_handle = app.clone();
    app.listen(SETTINGS_CHANGED_EVENT, move |_event| {
        let next = settings.current().snip.hotkey;
        if runtime.applied() == next {
            return;
        }
        eprintln!("yilan: 截图热键配置变化，重注册");
        apply(&app_handle, &runtime, &state, &next);
    });
}

/// 重注册：先注销上一轮成功注册的六个键（只动自己的，不碰剪贴板的 ⌥⌘V），再按新配置注册。
pub fn apply(
    app: &AppHandle,
    runtime: &HotkeyRuntime,
    state: &Arc<SnipState>,
    hotkeys: &SnipHotkeys,
) -> Vec<HotkeyStatus> {
    let previous = runtime.take_registered();
    if !previous.is_empty() {
        eprintln!("yilan: 截图热键注销上一轮 {} 个键", previous.len());
    }
    for shortcut in previous {
        if let Err(error) = app.global_shortcut().unregister(shortcut) {
            eprintln!("yilan: 截图热键注销失败（{error}）");
        }
    }
    let plan = Plan::resolve(hotkeys);
    // 应用内冲突矩阵（D4）：注册失败时区分「被其他应用占用」与「与应用内热键冲突」。
    let clipboard_hotkey = app
        .try_state::<Arc<SettingsStore>>()
        .map(|store| store.current().clipboard.hotkey)
        .unwrap_or_default();
    let matrix = conflict_matrix(&configured_hotkeys(hotkeys, &clipboard_hotkey));
    let mut registered: Vec<Shortcut> = Vec::new();
    let mut statuses: Vec<HotkeyStatus> = Vec::with_capacity(plan.entries.len());
    for entry in &plan.entries {
        let action = entry.action;
        let mut status = HotkeyStatus {
            action: action.as_str().to_string(),
            label: action.label().to_string(),
            chord: entry
                .chord
                .as_ref()
                .map(Chord::accelerator)
                .unwrap_or_else(|| entry.raw.clone()),
            display: entry.display(),
            state: "ok".to_string(),
            detail: None,
            implemented: action.implemented(),
            note: action.pending_note().map(str::to_string),
        };
        if let Some(issue) = &entry.issue {
            status.state = issue.code().to_string();
            status.detail = Some(match issue {
                Issue::Duplicate { .. } => {
                    crate::hotkey_check::in_app_duplicate_detail(&matrix, action.as_str())
                        .unwrap_or_else(|| issue.message())
                }
                Issue::Invalid { .. } => issue.message(),
            });
        } else if let Some(chord) = entry.chord.as_ref() {
            match to_shortcut(chord) {
                None => {
                    status.state = "unsupported".to_string();
                    status.detail = Some(format!("不支持的按键 {}", chord.key));
                }
                Some(shortcut) => {
                    let handler_state = Arc::clone(state);
                    match app
                        .global_shortcut()
                        .on_shortcut(shortcut, move |app, _key, event| {
                            if event.state() == ShortcutState::Pressed {
                                perform(app, &handler_state, action);
                            }
                        }) {
                        Ok(()) => registered.push(shortcut),
                        Err(error) => {
                            match crate::hotkey_check::in_app_duplicate_detail(
                                &matrix,
                                action.as_str(),
                            ) {
                                Some(detail) => {
                                    status.state = "duplicate".to_string();
                                    status.detail = Some(detail);
                                }
                                None => {
                                    status.state = "occupied".to_string();
                                    status.detail = Some(crate::hotkey_check::occupied_detail(
                                        &error.to_string(),
                                    ));
                                }
                            }
                        }
                    }
                }
            }
        }
        match &status.detail {
            Some(detail) => eprintln!(
                "yilan: 截图热键 {} {} → {}（{detail}）",
                status.label, status.display, status.state
            ),
            None => eprintln!(
                "yilan: 截图热键 {} {} → {}",
                status.label, status.display, status.state
            ),
        }
        statuses.push(status);
    }
    runtime.replace(registered, statuses.clone(), hotkeys.clone());
    if let Err(error) = app.emit(HOTKEYS_EVENT, &statuses) {
        eprintln!("yilan: 广播截图热键状态失败 {error}");
    }
    statuses
}

/// 动作分发：已落地动作交给现有入口，未落地动作给可见提示（不静默）。
fn perform(app: &AppHandle, state: &Arc<SnipState>, action: SnipAction) {
    match action {
        SnipAction::Region => start(state),
        SnipAction::Window => {
            // 覆盖层无选区时本来就进入窗口悬停 / 单击选中 / Tab 循环态，直接拉起即可。
            eprintln!(
                "yilan: 窗口截图热键：覆盖层进入窗口点选态（悬停高亮 / 单击选中 / Tab 循环）"
            );
            start(state);
        }
        SnipAction::FullScreen => {
            let app = app.clone();
            let state = Arc::clone(state);
            // 抓屏 + 编码 + 落盘约 0.2–0.5s，别占住事件循环。
            std::thread::spawn(move || capture_full_screen(&app, &state));
        }
        SnipAction::Pin => restore_pin(state),
        SnipAction::Scroll => start_mode(state, SnipMode::Scroll),
        SnipAction::Ocr => start_mode(state, SnipMode::Ocr),
    }
}

/// 托盘 / 应用菜单共用入口：按动作走同一套启动路径（只转发，不改注册与冲突逻辑）。
pub(crate) fn perform_action(app: &AppHandle, state: &Arc<SnipState>, action: SnipAction) {
    perform(app, state, action);
}

/// 热键与命令共用入口：未授权时开系统设置深链。
pub fn start(state: &Arc<SnipState>) {
    start_mode(state, SnipMode::Region);
}

/// 按入口模式拉起覆盖层：滚动模式框选后自动开始滚动截图；OCR 模式框选后自动识别。
pub fn start_mode(state: &Arc<SnipState>, mode: SnipMode) {
    start_with(state, mode, 0);
}

/// 延时截图（托盘「延时截图」3 / 5 / 10 秒）：权限检查同热键，延时分支由后端先收起面板。
pub fn start_delay(state: &Arc<SnipState>, delay_ms: u64) {
    start_with(state, SnipMode::Region, delay_ms);
}

fn start_with(state: &Arc<SnipState>, mode: SnipMode, delay_ms: u64) {
    if !state.permission_granted() {
        eprintln!("yilan: 截图需要屏幕录制权限，正在打开系统设置");
        yilan_platform::snip::permission::open_screen_recording_settings();
        return;
    }
    let begun = if delay_ms == 0 {
        state.begin_with_mode(mode)
    } else {
        state.begin_mode_with_delay(mode, delay_ms)
    };
    if let Err(error) = begun {
        eprintln!(
            "yilan: 开始截图会话失败（{}，mode={}，delay_ms={}）",
            error.code(),
            mode.as_str(),
            delay_ms
        );
    }
}

/// 全屏：不建覆盖层，直接抓主屏整屏 → 落盘 + 按 1MB 预算复制（与覆盖层确认同一条出口）。
fn capture_full_screen(app: &AppHandle, state: &Arc<SnipState>) {
    if !state.permission_granted() {
        eprintln!("yilan: 全屏截图需要屏幕录制权限，正在打开系统设置");
        yilan_platform::snip::permission::open_screen_recording_settings();
        return;
    }
    let displays = list_displays();
    // 主屏原点恒为 (0,0)；找不到就退回列表第一块（单屏机器两者相同）。
    let Some(display) = displays
        .iter()
        .find(|display| display.frame.x == 0.0 && display.frame.y == 0.0)
        .copied()
        .or_else(|| displays.first().copied())
    else {
        eprintln!("yilan: 全屏截图失败：没有可用屏幕");
        return;
    };
    // 已有覆盖层 / 倒计时 HUD 时先撤掉，否则会被截进去。
    state.close_overlays_blocking();
    std::thread::sleep(Duration::from_millis(80));
    let image = match capture_region(display.id, &display.frame) {
        Ok(image) => image,
        Err(error) => {
            eprintln!("yilan: 全屏截图抓屏失败（{}）{error}", error.code());
            return;
        }
    };
    match export::publish_with_settings(
        &image.png,
        display.scale(),
        export::now_ms(),
        state.port.as_ref(),
        Rect::new(
            display.frame.x,
            display.frame.y,
            display.frame.w,
            display.frame.h,
        ),
        display.id,
        "fullScreen",
    ) {
        Ok(exported) => {
            eprintln!(
                "yilan: 全屏截图已保存 {}（{}x{}px，{} 字节）并复制到剪贴板",
                exported.path.display(),
                exported.pixel_w,
                exported.pixel_h,
                exported.bytes
            );
            super::commands::notify_snip_captured(app, &exported.path);
            let event = SnipEvent {
                session_id: format!("snip-fullscreen-{}", export::now_ms()),
                phase: Phase::Done.as_str(),
                permission: true,
                display_id: Some(display.id),
                selection: Some(RectDto::from(SnipRect::new(
                    display.frame.x,
                    display.frame.y,
                    display.frame.w,
                    display.frame.h,
                ))),
                path: Some(exported.path.to_string_lossy().into_owned()),
                pixel_w: Some(exported.pixel_w),
                pixel_h: Some(exported.pixel_h),
                reason: None,
            };
            if let Err(error) = app.emit(UPDATED_EVENT, &event) {
                eprintln!("yilan: 广播全屏截图结果失败 {error}");
            }
        }
        Err(error) => eprintln!("yilan: 全屏截图落盘失败 {error}"),
    }
}

/// 贴图热键：若有鼠标穿透的贴图，先把它们找回普通态；否则恢复最近关闭的一张。
fn restore_pin(state: &Arc<SnipState>) {
    #[cfg(target_os = "macos")]
    {
        match state.pin_unlock_click_through() {
            Ok(0) => {}
            Ok(count) => {
                eprintln!("yilan: 贴图热键找回 {count} 张鼠标穿透贴图为普通态");
                return;
            }
            Err(error) => eprintln!("yilan: 贴图热键找回穿透贴图失败 {error}"),
        }
        match state.pin_restore() {
            Ok(Some(id)) => eprintln!("yilan: 贴图热键恢复了贴图 id={id}"),
            Ok(None) => hint(
                state.app(),
                "截图并贴图",
                "恢复池里没有可恢复的贴图（关闭贴图后才会进恢复池）",
            ),
            Err(error) => eprintln!("yilan: 贴图热键恢复失败 {error}"),
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = state;
        eprintln!("yilan: 贴图热键仅支持 macOS");
    }
}

/// 可见反馈：日志（一定留痕）+ 事件（面板 toast 可订阅）+ 系统通知（授权时弹）。
/// 托盘热键异常提示复用同一条反馈通道（系统通知仅 macOS 有实现）。
pub(crate) fn hint(app: &AppHandle, title: &str, body: &str) {
    eprintln!("yilan: 截图热键提示 · {title}：{body}");
    if let Err(error) = app.emit(
        HINT_EVENT,
        serde_json::json!({ "title": title, "body": body }),
    ) {
        eprintln!("yilan: 广播截图热键提示失败 {error}");
    }
    #[cfg(target_os = "macos")]
    {
        // 未签名的 debug 二进制会被 macOS 拒收通知（usernoted -67034）；把权限与结果都写进日志，
        // 打包签名后的 app 才看得到横幅。事件 `yilan://snip-hotkey-hint` 始终广播。
        let permission = match app.notification().permission_state() {
            Ok(PermissionState::Granted) => "granted",
            Ok(PermissionState::Denied) => "denied",
            Ok(PermissionState::Prompt) => "prompt",
            _ => "unknown",
        };
        match app
            .notification()
            .builder()
            .title(format!("一览 · {title}"))
            .body(body)
            .show()
        {
            Ok(()) => eprintln!("yilan: 截图热键提示已投系统通知（通知权限 {permission}）"),
            Err(error) => {
                eprintln!("yilan: 截图热键提示通知投递失败（通知权限 {permission}，{error}）")
            }
        }
    }
}

/// core `Chord` → 系统键码；`None` = 该键名不在支持范围。
fn to_shortcut(chord: &Chord) -> Option<Shortcut> {
    let mut modifiers = Modifiers::empty();
    for modifier in &chord.modifiers {
        modifiers |= match modifier {
            Modifier::Ctrl => Modifiers::CONTROL,
            Modifier::Alt => Modifiers::ALT,
            Modifier::Shift => Modifiers::SHIFT,
            Modifier::Meta => Modifiers::META,
        };
    }
    Some(Shortcut::new(Some(modifiers), code_for_key(&chord.key)?))
}

fn code_for_key(key: &str) -> Option<Code> {
    if let Some(number) = key
        .strip_prefix('f')
        .and_then(|rest| rest.parse::<u8>().ok())
    {
        return function_code(number);
    }
    Some(match key {
        "a" => Code::KeyA,
        "b" => Code::KeyB,
        "c" => Code::KeyC,
        "d" => Code::KeyD,
        "e" => Code::KeyE,
        "f" => Code::KeyF,
        "g" => Code::KeyG,
        "h" => Code::KeyH,
        "i" => Code::KeyI,
        "j" => Code::KeyJ,
        "k" => Code::KeyK,
        "l" => Code::KeyL,
        "m" => Code::KeyM,
        "n" => Code::KeyN,
        "o" => Code::KeyO,
        "p" => Code::KeyP,
        "q" => Code::KeyQ,
        "r" => Code::KeyR,
        "s" => Code::KeyS,
        "t" => Code::KeyT,
        "u" => Code::KeyU,
        "v" => Code::KeyV,
        "w" => Code::KeyW,
        "x" => Code::KeyX,
        "y" => Code::KeyY,
        "z" => Code::KeyZ,
        "0" => Code::Digit0,
        "1" => Code::Digit1,
        "2" => Code::Digit2,
        "3" => Code::Digit3,
        "4" => Code::Digit4,
        "5" => Code::Digit5,
        "6" => Code::Digit6,
        "7" => Code::Digit7,
        "8" => Code::Digit8,
        "9" => Code::Digit9,
        _ => return None,
    })
}

fn function_code(number: u8) -> Option<Code> {
    Some(match number {
        1 => Code::F1,
        2 => Code::F2,
        3 => Code::F3,
        4 => Code::F4,
        5 => Code::F5,
        6 => Code::F6,
        7 => Code::F7,
        8 => Code::F8,
        9 => Code::F9,
        10 => Code::F10,
        11 => Code::F11,
        12 => Code::F12,
        13 => Code::F13,
        14 => Code::F14,
        15 => Code::F15,
        16 => Code::F16,
        17 => Code::F17,
        18 => Code::F18,
        19 => Code::F19,
        20 => Code::F20,
        _ => return None,
    })
}

/// 设置页读状态：六个动作的最新注册结果（未注册过返回空表）。
#[tauri::command]
pub fn snip_hotkeys_status(runtime: State<'_, Arc<HotkeyRuntime>>) -> Vec<HotkeyStatus> {
    runtime.statuses()
}

/// 保存设置后由设置页调用：按当前配置立即重注册（幂等；不依赖事件通道）。
#[tauri::command]
pub fn snip_hotkeys_sync(
    app: AppHandle,
    state: State<'_, Arc<SnipState>>,
    settings: State<'_, Arc<SettingsStore>>,
    runtime: State<'_, Arc<HotkeyRuntime>>,
) -> Vec<HotkeyStatus> {
    let hotkeys = settings.current().snip.hotkey;
    apply(&app, runtime.inner().as_ref(), state.inner(), &hotkeys)
}
