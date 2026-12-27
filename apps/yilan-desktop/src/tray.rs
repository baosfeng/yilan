use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Deserialize;
use tauri::menu::{MenuBuilder, MenuItemBuilder, SubmenuBuilder};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{App, AppHandle, Emitter, Listener, Manager};
use yilan_core::settings2::features::{Hotkey, SnipHotkeys};
use yilan_core::settings2::SettingsV2;
use yilan_core::snip::hotkey::{Plan, SnipAction};
use yilan_platform::clipboard::hotkey::HotkeySpec;

pub const TRAY_ID: &str = "main";

/// 菜单 → 主面板动作事件名（D2/D3 接口约定；payload 为动作字符串，当前只有 `shortcuts`）。
pub const MENU_ACTION_EVENT: &str = "menu:action";

/// 托盘 / 应用菜单共用项 id：构建与分发只认这一套常量。
pub const MENU_PANEL: &str = "panel";
pub const MENU_PANEL_NETWORK: &str = "panel-network";
pub const MENU_PANEL_BILLING: &str = "panel-billing";
pub const MENU_PANEL_TOKEN: &str = "panel-token";
pub const MENU_PANEL_SYSTEM: &str = "panel-system";
/// 旧「截图…」入口 id，保留兼容并映射到区域截图。
pub const MENU_SNIP: &str = "snip";
pub const MENU_SNIP_REGION: &str = "snip-region";
pub const MENU_SNIP_FULLSCREEN: &str = "snip-fullscreen";
pub const MENU_SNIP_WINDOW: &str = "snip-window";
pub const MENU_SNIP_SCROLL: &str = "snip-scroll";
pub const MENU_SNIP_OCR: &str = "snip-ocr";
pub const MENU_SNIP_PIN: &str = "snip-pin";
pub const MENU_SNIP_DELAY: &str = "snip-delay";
pub const MENU_SNIP_DELAY_3: &str = "snip-delay-3s";
pub const MENU_SNIP_DELAY_5: &str = "snip-delay-5s";
pub const MENU_SNIP_DELAY_10: &str = "snip-delay-10s";
pub const MENU_PIN_MANAGER: &str = "pin-manager";
pub const MENU_SNIP_HISTORY: &str = "snip-history";
pub const MENU_CLIPBOARD: &str = "clipboard";
pub const MENU_SHORTCUTS: &str = "shortcuts";
pub const MENU_SETTINGS: &str = "settings";
pub const MENU_QUIT: &str = "quit";
/// 热键异常提示项（禁用，不参与动作分发）。
const MENU_HOTKEY_ALERT: &str = "hotkey-alert";

/// 菜单动作（托盘右键菜单与 macOS 应用菜单共用同一套 id → 动作）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuAction {
    Panel(Option<&'static str>),
    Snip(SnipAction),
    /// 延时截图：值 = 倒计时秒数（3 / 5 / 10）。
    SnipDelay(u64),
    PinManager,
    SnipHistory,
    Clipboard,
    Shortcuts,
    Settings,
    Quit,
}

impl MenuAction {
    /// 未知 id 返回 `None`：分隔符 / 子菜单容器 / 禁用提示项不会误触发动作。
    pub fn parse(id: &str) -> Option<Self> {
        let action = match id {
            MENU_PANEL => Self::Panel(None),
            MENU_PANEL_NETWORK => Self::Panel(Some("network")),
            MENU_PANEL_BILLING => Self::Panel(Some("billing")),
            MENU_PANEL_TOKEN => Self::Panel(Some("token")),
            MENU_PANEL_SYSTEM => Self::Panel(Some("system")),
            MENU_SNIP | MENU_SNIP_REGION => Self::Snip(SnipAction::Region),
            MENU_SNIP_FULLSCREEN => Self::Snip(SnipAction::FullScreen),
            MENU_SNIP_WINDOW => Self::Snip(SnipAction::Window),
            MENU_SNIP_SCROLL => Self::Snip(SnipAction::Scroll),
            MENU_SNIP_OCR => Self::Snip(SnipAction::Ocr),
            MENU_SNIP_PIN => Self::Snip(SnipAction::Pin),
            MENU_SNIP_DELAY_3 => Self::SnipDelay(3),
            MENU_SNIP_DELAY_5 => Self::SnipDelay(5),
            MENU_SNIP_DELAY_10 => Self::SnipDelay(10),
            MENU_PIN_MANAGER => Self::PinManager,
            MENU_SNIP_HISTORY => Self::SnipHistory,
            MENU_CLIPBOARD => Self::Clipboard,
            MENU_SHORTCUTS => Self::Shortcuts,
            MENU_SETTINGS => Self::Settings,
            MENU_QUIT => Self::Quit,
            _ => return None,
        };
        Some(action)
    }
}

/// 托盘 / 应用菜单统一分发：命中已知 id 返回 true。
pub(crate) fn handle_menu_id(app: &AppHandle, id: &str) -> bool {
    let Some(action) = MenuAction::parse(id) else {
        return false;
    };
    dispatch(app, action);
    true
}

fn dispatch(app: &AppHandle, action: MenuAction) {
    match action {
        MenuAction::Panel(tab) => crate::panel::show(app, None, tab),
        MenuAction::Snip(kind) => run_snip(app, kind),
        MenuAction::SnipDelay(seconds) => start_snip_delay(app, seconds * 1_000),
        MenuAction::PinManager => open_snip_sheet(app, "pin-manager"),
        MenuAction::SnipHistory => open_snip_sheet(app, "history"),
        MenuAction::Clipboard => open_clipboard_panel(app),
        MenuAction::Shortcuts => open_shortcuts(app),
        MenuAction::Settings => {
            if let Err(error) = crate::settings::window::open(app) {
                eprintln!("yilan: 打开设置窗口失败：{error}");
            }
        }
        MenuAction::Quit => app.exit(0),
    }
}

/// 「快捷键速查…」：打开主面板并通知前端展开速查浮层（事件 `menu:action`，payload `shortcuts`）。
pub(crate) fn open_shortcuts(app: &AppHandle) {
    crate::panel::show(app, None, None);
    if let Err(error) = app.emit_to(crate::panel::PANEL_LABEL, MENU_ACTION_EVENT, "shortcuts") {
        eprintln!("yilan: 广播快捷键速查事件失败：{error}");
    }
}

/// 截图动作：复用 snip::hotkey 的启动路径（权限检查 / 覆盖层 / 全屏抓屏 / 贴图恢复）。
fn run_snip(app: &AppHandle, action: SnipAction) {
    let Some(state) = app.try_state::<Arc<crate::snip::SnipState>>() else {
        return;
    };
    let state = Arc::clone(state.inner());
    crate::snip::hotkey::perform_action(app, &state, action);
}

fn open_snip_sheet(app: &AppHandle, kind: &str) {
    if let Err(error) = crate::snip::sheets::open(app, kind) {
        eprintln!("yilan: 打开截图浮层失败（{kind}）：{error}");
    }
}

/// 「剪贴板…」：唤起独立的剪贴板底部弹出条窗口（不再是主面板页签）。
fn open_clipboard_panel(app: &AppHandle) {
    if let Some(state) = app.try_state::<Arc<crate::clipboard::ClipboardState>>() {
        crate::clipboard::popup::show(app, state.inner());
    }
}

/// 「延时截图」子菜单：复用热键的权限检查与延时启动入口（后端延时分支会先收起面板）。
fn start_snip_delay(app: &AppHandle, delay_ms: u64) {
    let Some(state) = app.try_state::<Arc<crate::snip::SnipState>>() else {
        return;
    };
    let state = Arc::clone(state.inner());
    crate::snip::hotkey::start_delay(&state, delay_ms);
}

/// 菜单项文案：标签 + 可见键位（`\t` 让 macOS 把键位右对齐，不注册为 accelerator）。
pub(crate) fn menu_text(label: &str, shortcut: Option<String>) -> String {
    match shortcut {
        Some(shortcut) if !shortcut.is_empty() => format!("{label}\t{shortcut}"),
        _ => label.to_string(),
    }
}

/// 截图动作当前键位展示串：与热键注册同一份 core 解析（空配置回落默认，非法回显原始串）。
pub(crate) fn snip_shortcut(action: SnipAction, hotkeys: &SnipHotkeys) -> String {
    let plan = Plan::resolve(hotkeys);
    plan.entry(action)
        .map(|entry| entry.display())
        .unwrap_or_else(|| action.default_chord().to_string())
}

/// 剪贴板热键展示串（⌥⌘V）；解析失败回显原始键名。
pub(crate) fn clipboard_shortcut(hotkey: &Hotkey) -> String {
    // settings2 的 Hotkey 与 core clipboard::Hotkey 字段同形；展示口径复用平台解析。
    let clipboard_hotkey = yilan_core::clipboard::Hotkey {
        modifiers: hotkey.modifiers.clone(),
        key: hotkey.key.clone(),
    };
    HotkeySpec::parse(&clipboard_hotkey)
        .map(|spec| spec.label())
        .unwrap_or_else(|| hotkey.key.trim().to_ascii_uppercase())
}

fn current_settings(app: &AppHandle) -> SettingsV2 {
    app.try_state::<Arc<crate::settings::SettingsStore>>()
        .map(|store| store.current())
        .unwrap_or_default()
}

/// 构建托盘右键菜单：分组 = 面板入口 / 截图动作 / 贴图与剪贴板 / 速查与设置 / 退出。
fn build_tray_menu(app: &AppHandle) -> tauri::Result<tauri::menu::Menu<tauri::Wry>> {
    let settings = current_settings(app);
    let hotkeys = &settings.snip.hotkey;
    let delay_3s = MenuItemBuilder::with_id(MENU_SNIP_DELAY_3, "3 秒").build(app)?;
    let delay_5s = MenuItemBuilder::with_id(MENU_SNIP_DELAY_5, "5 秒").build(app)?;
    let delay_10s = MenuItemBuilder::with_id(MENU_SNIP_DELAY_10, "10 秒").build(app)?;
    let delay_menu = SubmenuBuilder::with_id(app, MENU_SNIP_DELAY, "延时截图")
        .items(&[&delay_3s, &delay_5s, &delay_10s])
        .build()?;

    // 顶层只留常用入口：截图动作收进「截图」子菜单，四页直达收进「面板页签」子菜单。
    let region = MenuItemBuilder::with_id(
        MENU_SNIP_REGION,
        with_shortcut("区域截图", SnipAction::Region, hotkeys),
    )
    .build(app)?;
    let window = MenuItemBuilder::with_id(
        MENU_SNIP_WINDOW,
        with_shortcut("窗口截图", SnipAction::Window, hotkeys),
    )
    .build(app)?;
    let fullscreen = MenuItemBuilder::with_id(
        MENU_SNIP_FULLSCREEN,
        with_shortcut("全屏截图", SnipAction::FullScreen, hotkeys),
    )
    .build(app)?;
    let scroll = MenuItemBuilder::with_id(
        MENU_SNIP_SCROLL,
        with_shortcut("滚动截图", SnipAction::Scroll, hotkeys),
    )
    .build(app)?;
    let pin = MenuItemBuilder::with_id(
        MENU_SNIP_PIN,
        with_shortcut("截图并贴图", SnipAction::Pin, hotkeys),
    )
    .build(app)?;
    let ocr = MenuItemBuilder::with_id(
        MENU_SNIP_OCR,
        with_shortcut("OCR 识别", SnipAction::Ocr, hotkeys),
    )
    .build(app)?;
    let snip_menu = SubmenuBuilder::with_id(app, "snip-menu", "截图")
        .items(&[&region, &window, &fullscreen, &scroll, &pin, &ocr, &delay_menu])
        .build()?;

    let net = MenuItemBuilder::with_id(MENU_PANEL_NETWORK, "网络").build(app)?;
    let bill = MenuItemBuilder::with_id(MENU_PANEL_BILLING, "额度").build(app)?;
    let tok = MenuItemBuilder::with_id(MENU_PANEL_TOKEN, "Token").build(app)?;
    let sys = MenuItemBuilder::with_id(MENU_PANEL_SYSTEM, "系统").build(app)?;
    let tabs_menu = SubmenuBuilder::with_id(app, "panel-tabs-menu", "面板页签")
        .items(&[&net, &bill, &tok, &sys])
        .build()?;

    let clipboard_item = MenuItemBuilder::with_id(
        MENU_CLIPBOARD,
        menu_text(
            "剪贴板…",
            Some(clipboard_shortcut(&settings.clipboard.hotkey)),
        ),
    )
    .build(app)?;

    let mut builder = MenuBuilder::new(app);
    if let Some(alert) = hotkey_alert_line(app) {
        let alert_item = MenuItemBuilder::with_id(MENU_HOTKEY_ALERT, alert)
            .enabled(false)
            .build(app)?;
        builder = builder.item(&alert_item);
    }
    builder
        .text(MENU_PANEL, "主面板")
        .item(&tabs_menu)
        .separator()
        .item(&snip_menu)
        .item(&clipboard_item)
        .text(MENU_SNIP_HISTORY, "截图历史…")
        .text(MENU_PIN_MANAGER, "贴图管理…")
        .separator()
        .text(MENU_SHORTCUTS, menu_text("快捷键速查…", Some("⌘/".into())))
        .text(MENU_SETTINGS, menu_text("设置…", Some("⌘,".into())))
        .separator()
        .text(MENU_QUIT, "退出")
        .build()
}

fn with_shortcut(label: &str, action: SnipAction, hotkeys: &SnipHotkeys) -> String {
    menu_text(label, Some(snip_shortcut(action, hotkeys)))
}

fn hotkey_alert_line(app: &AppHandle) -> Option<String> {
    app.try_state::<HotkeyAlerts>()
        .and_then(|alerts| alerts.current_line())
}

/// 重建托盘右键菜单（热键设置变更 / 热键异常状态变化后调用）。
pub(crate) fn rebuild_tray_menu(app: &AppHandle) {
    let Some(tray) = app.tray_by_id(TRAY_ID) else {
        return;
    };
    match build_tray_menu(app) {
        Ok(menu) => {
            if let Err(error) = tray.set_menu(Some(menu)) {
                eprintln!("yilan: 重建托盘菜单失败：{error}");
            }
        }
        Err(error) => eprintln!("yilan: 构建托盘菜单失败：{error}"),
    }
}

/// 启动时主动同步一次剪贴板热键状态：初始注册失败只写日志、不单独广播状态事件，
/// 托盘异常提示要在启动后就可见（之后的状态变化由 `clipboard:status` 监听跟进）。
pub(crate) fn sync_clipboard_hotkey(app: &AppHandle) {
    let Some(state) = app.try_state::<Arc<crate::clipboard::ClipboardState>>() else {
        return;
    };
    let status = state.status();
    let payload = ClipboardStatusPayload {
        hotkey_state: status.hotkey_state,
        hotkey_reason: status.hotkey_reason,
    };
    let display = clipboard_shortcut(&current_settings(app).clipboard.hotkey);
    update_hotkey_problem(
        app,
        AlertSource::Clipboard,
        clipboard_problem(&payload, &display),
    );
}

pub fn install(app: &App) -> tauri::Result<()> {
    app.manage(HotkeyAlerts::default());
    // 菜单栏用 18pt 模板图标（透明底 + 纯 alpha 形状，M19 三流归一 glyph）。
    // Tauri 按 1x 像素绘制自选图标；`tray@2x.png` 只作设计源，传 36px 会被系统压到 22pt 变虚。
    let icon = tauri::image::Image::from_bytes(include_bytes!("../icons/tray.png"))?;

    #[cfg(target_os = "macos")]
    let builder = TrayIconBuilder::with_id(TRAY_ID).icon_templated(icon);
    #[cfg(not(target_os = "macos"))]
    let builder = TrayIconBuilder::with_id(TRAY_ID).icon(icon);

    // 右键菜单：左键仍走「开关面板」，菜单只在右键出现（show_menu_on_left_click(false)），
    // 否则 macOS 上左键会被菜单接管，M1 的托盘交互会失效。
    let menu = build_tray_menu(app.handle())?;
    builder
        .tooltip(hotkey_alert_line(app.handle()).unwrap_or_else(|| "一览".into()))
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| {
            handle_menu_id(app, event.id().as_ref());
        })
        .title("")
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                rect,
                ..
            } = event
            {
                toggle_panel(tray.app_handle(), rect);
            }
        })
        .build(app)?;

    watch(app);
    Ok(())
}

/// 订阅设置变更（菜单键位文案跟随）与两路热键状态事件（异常提示 + 去重通知）。
fn watch(app: &App) {
    let handle = app.handle().clone();
    app.listen(
        crate::settings::commands::SETTINGS_CHANGED_EVENT,
        move |event| {
            if !sections_affect_menu(event.payload()) {
                return;
            }
            let next = handle.clone();
            let _ = handle.run_on_main_thread(move || {
                rebuild_tray_menu(&next);
                #[cfg(target_os = "macos")]
                crate::menu::refresh(&next);
            });
        },
    );
    let handle = app.handle().clone();
    app.listen(crate::snip::hotkey::HOTKEYS_EVENT, move |event| {
        let statuses = match serde_json::from_str::<Vec<SnipStatusPayload>>(event.payload()) {
            Ok(statuses) => statuses,
            Err(error) => {
                eprintln!("yilan: 解析截图热键状态失败：{error}");
                return;
            }
        };
        update_hotkey_problem(&handle, AlertSource::Snip, snip_problem(&statuses));
    });
    let handle = app.handle().clone();
    app.listen(crate::clipboard::STATUS_EVENT, move |event| {
        let status = match serde_json::from_str::<ClipboardStatusPayload>(event.payload()) {
            Ok(status) => status,
            Err(error) => {
                eprintln!("yilan: 解析剪贴板状态失败：{error}");
                return;
            }
        };
        let display = clipboard_shortcut(&current_settings(&handle).clipboard.hotkey);
        let problem = clipboard_problem(&status, &display);
        update_hotkey_problem(&handle, AlertSource::Clipboard, problem);
    });
}

/// 只有影响菜单文案的段变更才重建（热键 / 剪贴板 / 恢复备份）；其它段广播不动菜单。
fn sections_affect_menu(payload: &str) -> bool {
    match serde_json::from_str::<Vec<String>>(payload) {
        Ok(sections) => sections.iter().any(|section| {
            matches!(
                section.as_str(),
                "snip" | "capture" | "clipboard" | "backup"
            )
        }),
        Err(_) => true,
    }
}

/// 热键异常：一条面向用户的原因说明 + 「状态 + 显示键位」去重键。
#[derive(Debug, Clone, PartialEq, Eq)]
struct HotkeyProblem {
    message: String,
    dedup: String,
}

#[derive(Debug, Clone, Deserialize)]
struct SnipStatusPayload {
    label: String,
    display: String,
    state: String,
    detail: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
struct ClipboardStatusPayload {
    hotkey_state: String,
    hotkey_reason: Option<String>,
}

/// 截图热键状态表 → 第一条异常（多条时追加总数）；全部 ok 返回 None。
fn snip_problem(statuses: &[SnipStatusPayload]) -> Option<HotkeyProblem> {
    let failed: Vec<&SnipStatusPayload> = statuses.iter().filter(|s| s.state != "ok").collect();
    let first = failed.first()?;
    let reason = first.detail.clone().unwrap_or_else(|| first.state.clone());
    let mut message = format!("{} {}：{reason}", first.label, first.display);
    if failed.len() > 1 {
        message = format!("{message}（共 {} 项）", failed.len());
    }
    let dedup = failed
        .iter()
        .map(|status| format!("{}:{}", status.state, status.display))
        .collect::<Vec<_>>()
        .join(",");
    Some(HotkeyProblem { message, dedup })
}

/// 剪贴板状态 → 热键异常（ok 返回 None）；display 是当前设置的展示串。
fn clipboard_problem(status: &ClipboardStatusPayload, display: &str) -> Option<HotkeyProblem> {
    if status.hotkey_state == "ok" {
        return None;
    }
    let reason = status
        .hotkey_reason
        .as_deref()
        .map(str::trim)
        .filter(|reason| !reason.is_empty())
        .unwrap_or(&status.hotkey_state);
    let target = if display.is_empty() {
        "剪贴板快捷键".to_string()
    } else {
        format!("剪贴板快捷键 {display}")
    };
    Some(HotkeyProblem {
        message: format!("{target}：{reason}"),
        dedup: format!("{}:{display}", status.hotkey_state),
    })
}

/// 热键异常状态（托盘 tooltip + 菜单首项 + 去重通知）：snip / clipboard 两路各自更新。
#[derive(Default)]
struct HotkeyAlerts {
    inner: Mutex<HotkeyAlertState>,
}

#[derive(Default)]
struct HotkeyAlertState {
    snip: Option<HotkeyProblem>,
    clipboard: Option<HotkeyProblem>,
    /// 两路来源各自上次已通知过的去重键（状态 + 显示键位）；对应来源恢复 ok 后清空。
    notified_snip: Option<String>,
    notified_clipboard: Option<String>,
}

impl HotkeyAlertState {
    fn current_line(&self) -> Option<String> {
        let mut messages = Vec::new();
        if let Some(problem) = &self.snip {
            messages.push(problem.message.clone());
        }
        if let Some(problem) = &self.clipboard {
            messages.push(problem.message.clone());
        }
        if messages.is_empty() {
            return None;
        }
        Some(format!("⚠︎ 快捷键异常：{}", messages.join("；")))
    }
}

#[derive(Clone, Copy)]
enum AlertSource {
    Snip,
    Clipboard,
}

impl HotkeyAlerts {
    fn current_line(&self) -> Option<String> {
        self.inner
            .lock()
            .ok()
            .and_then(|state| state.current_line())
    }

    /// 更新一路来源；返回（当前提示行，需要通知的一次性正文）。
    /// 去重按来源各自「状态 + 显示键位」：另一路新增/恢复不会让已提示过的异常再弹一次。
    fn update(
        &self,
        source: AlertSource,
        problem: Option<HotkeyProblem>,
    ) -> (Option<String>, Option<String>) {
        let Ok(mut state) = self.inner.lock() else {
            return (None, None);
        };
        let notify = match source {
            AlertSource::Snip => {
                state.snip = problem;
                let current = state.snip.clone();
                take_notice(&mut state.notified_snip, current.as_ref())
            }
            AlertSource::Clipboard => {
                state.clipboard = problem;
                let current = state.clipboard.clone();
                take_notice(&mut state.notified_clipboard, current.as_ref())
            }
        };
        (state.current_line(), notify)
    }
}

/// 某一路异常是否需要通知一次：新异常或键位/状态变化才提示，恢复 ok 时清空去重键。
fn take_notice(notified: &mut Option<String>, problem: Option<&HotkeyProblem>) -> Option<String> {
    let Some(problem) = problem else {
        *notified = None;
        return None;
    };
    if notified.as_deref() == Some(problem.dedup.as_str()) {
        return None;
    }
    *notified = Some(problem.dedup.clone());
    Some(problem.message.clone())
}

/// 热键状态变化落到托盘：tooltip + 菜单首项；首次出现 / 换键位时通知一次。
fn update_hotkey_problem(app: &AppHandle, source: AlertSource, problem: Option<HotkeyProblem>) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        let Some(alerts) = handle.try_state::<HotkeyAlerts>() else {
            return;
        };
        let (line, notify) = alerts.update(source, problem);
        if let Some(tray) = handle.tray_by_id(TRAY_ID) {
            let tooltip = line.as_deref().unwrap_or("一览");
            if let Err(error) = tray.set_tooltip(Some(tooltip)) {
                eprintln!("yilan: 更新托盘提示失败：{error}");
            }
        }
        rebuild_tray_menu(&handle);
        if let Some(body) = notify {
            crate::snip::hotkey::hint(&handle, "快捷键异常", &body);
        }
    });
}

/// 窗口失焦到下一次托盘点击之间的静默期：
/// 先 blur 后 click，若不做窗口判断，点击托盘想把面板收起来会被重新弹开。
static LAST_BLUR_MS: AtomicU64 = AtomicU64::new(0);

pub fn note_focus_lost() {
    LAST_BLUR_MS.store(now_ms(), Ordering::Relaxed);
}

fn recently_blurred() -> bool {
    let last = LAST_BLUR_MS.load(Ordering::Relaxed);
    last != 0 && now_ms().saturating_sub(last) < 250
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn toggle_panel(app: &AppHandle, rect: tauri::Rect) {
    let Some(win) = app.get_webview_window(crate::panel::PANEL_LABEL) else {
        return;
    };

    if win.is_visible().unwrap_or(false) {
        crate::panel::hide(app);
        return;
    }

    if recently_blurred() {
        return;
    }

    crate::panel::show(app, Some(rect), None);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_menu_id_maps_to_an_action() {
        assert_eq!(MenuAction::parse(MENU_PANEL), Some(MenuAction::Panel(None)));
        assert_eq!(
            MenuAction::parse(MENU_PANEL_NETWORK),
            Some(MenuAction::Panel(Some("network")))
        );
        assert_eq!(
            MenuAction::parse(MENU_PANEL_BILLING),
            Some(MenuAction::Panel(Some("billing")))
        );
        assert_eq!(
            MenuAction::parse(MENU_PANEL_TOKEN),
            Some(MenuAction::Panel(Some("token")))
        );
        assert_eq!(
            MenuAction::parse(MENU_PANEL_SYSTEM),
            Some(MenuAction::Panel(Some("system")))
        );
        assert_eq!(
            MenuAction::parse(MENU_SNIP),
            Some(MenuAction::Snip(SnipAction::Region))
        );
        assert_eq!(
            MenuAction::parse(MENU_SNIP_REGION),
            Some(MenuAction::Snip(SnipAction::Region))
        );
        assert_eq!(
            MenuAction::parse(MENU_SNIP_FULLSCREEN),
            Some(MenuAction::Snip(SnipAction::FullScreen))
        );
        assert_eq!(
            MenuAction::parse(MENU_SNIP_WINDOW),
            Some(MenuAction::Snip(SnipAction::Window))
        );
        assert_eq!(
            MenuAction::parse(MENU_SNIP_SCROLL),
            Some(MenuAction::Snip(SnipAction::Scroll))
        );
        assert_eq!(
            MenuAction::parse(MENU_SNIP_OCR),
            Some(MenuAction::Snip(SnipAction::Ocr))
        );
        assert_eq!(
            MenuAction::parse(MENU_SNIP_PIN),
            Some(MenuAction::Snip(SnipAction::Pin))
        );
        assert_eq!(
            MenuAction::parse(MENU_SNIP_DELAY_3),
            Some(MenuAction::SnipDelay(3))
        );
        assert_eq!(
            MenuAction::parse(MENU_SNIP_DELAY_5),
            Some(MenuAction::SnipDelay(5))
        );
        assert_eq!(
            MenuAction::parse(MENU_SNIP_DELAY_10),
            Some(MenuAction::SnipDelay(10))
        );
        assert_eq!(
            MenuAction::parse(MENU_PIN_MANAGER),
            Some(MenuAction::PinManager)
        );
        assert_eq!(
            MenuAction::parse(MENU_SNIP_HISTORY),
            Some(MenuAction::SnipHistory)
        );
        assert_eq!(
            MenuAction::parse(MENU_CLIPBOARD),
            Some(MenuAction::Clipboard)
        );
        assert_eq!(
            MenuAction::parse(MENU_SHORTCUTS),
            Some(MenuAction::Shortcuts)
        );
        assert_eq!(MenuAction::parse(MENU_SETTINGS), Some(MenuAction::Settings));
        assert_eq!(MenuAction::parse(MENU_QUIT), Some(MenuAction::Quit));
    }

    #[test]
    fn unknown_menu_id_is_ignored() {
        // 菜单里以后加分隔符 / 子菜单：未知 id 不能触发任何动作。
        assert_eq!(MenuAction::parse(""), None);
        assert_eq!(MenuAction::parse("transfer"), None);
        assert_eq!(MenuAction::parse("Snip"), None);
        // 子菜单容器与热键异常提示项本身不触发动作。
        assert_eq!(MenuAction::parse(MENU_SNIP_DELAY), None);
        assert_eq!(MenuAction::parse(MENU_HOTKEY_ALERT), None);
        assert_eq!(MenuAction::parse("snip-delay-7s"), None);
    }

    #[test]
    fn menu_text_appends_visible_shortcut() {
        assert_eq!(menu_text("区域截图", Some("⌃⇧S".into())), "区域截图\t⌃⇧S");
        assert_eq!(menu_text("退出", None), "退出");
        assert_eq!(menu_text("退出", Some(String::new())), "退出");
    }

    #[test]
    fn snip_and_clipboard_shortcuts_follow_settings() {
        let mut hotkeys = SnipHotkeys::default();
        assert_eq!(snip_shortcut(SnipAction::Region, &hotkeys), "⌃⇧S");
        assert_eq!(snip_shortcut(SnipAction::FullScreen, &hotkeys), "⌃⇧F");
        hotkeys.region = "cmd+shift+9".into();
        assert_eq!(snip_shortcut(SnipAction::Region, &hotkeys), "⇧⌘9");
        hotkeys.window = "".into();
        assert_eq!(
            snip_shortcut(SnipAction::Window, &hotkeys),
            "⌃⇧W",
            "空配置回落默认键"
        );
        hotkeys.scroll = "not-a-chord".into();
        assert_eq!(
            snip_shortcut(SnipAction::Scroll, &hotkeys),
            "not-a-chord",
            "非法串回显原始配置便于用户识别"
        );
        let hotkey = Hotkey::default();
        assert_eq!(clipboard_shortcut(&hotkey), "⌥⌘V");
        let custom = Hotkey {
            modifiers: vec!["ctrl".into(), "shift".into()],
            key: "k".into(),
        };
        assert_eq!(clipboard_shortcut(&custom), "⌃⇧K");
    }

    fn snip_status(
        label: &str,
        display: &str,
        state: &str,
        detail: Option<&str>,
    ) -> SnipStatusPayload {
        SnipStatusPayload {
            label: label.into(),
            display: display.into(),
            state: state.into(),
            detail: detail.map(str::to_string),
        }
    }

    #[test]
    fn snip_problem_reads_first_failure_and_counts_rest() {
        let ok = snip_status("区域截图", "⌃⇧S", "ok", None);
        assert_eq!(snip_problem(std::slice::from_ref(&ok)), None);
        let occupied = snip_status("窗口截图", "⌃⇧W", "occupied", Some("被其他应用占用"));
        let problem = snip_problem(&[ok.clone(), occupied]).expect("应有异常");
        assert_eq!(problem.message, "窗口截图 ⌃⇧W：被其他应用占用");
        assert_eq!(problem.dedup, "occupied:⌃⇧W");
        let failed = snip_status("窗口截图", "⌃⇧W", "occupied", Some("被其他应用占用"));
        let duplicate = snip_status("滚动截图", "⌃⇧W", "duplicate", None);
        let problem = snip_problem(&[ok, failed, duplicate]).expect("应有异常");
        assert_eq!(problem.message, "窗口截图 ⌃⇧W：被其他应用占用（共 2 项）");
        assert_eq!(problem.dedup, "occupied:⌃⇧W,duplicate:⌃⇧W");
    }

    #[test]
    fn clipboard_problem_only_when_state_not_ok() {
        let ok = ClipboardStatusPayload {
            hotkey_state: "ok".into(),
            hotkey_reason: None,
        };
        assert_eq!(clipboard_problem(&ok, "⌥⌘V"), None);
        let occupied = ClipboardStatusPayload {
            hotkey_state: "occupied".into(),
            hotkey_reason: Some("快捷键 ⌥⌘V 注册失败".into()),
        };
        let problem = clipboard_problem(&occupied, "⌥⌘V").expect("应有异常");
        assert_eq!(problem.message, "剪贴板快捷键 ⌥⌘V：快捷键 ⌥⌘V 注册失败");
        assert_eq!(problem.dedup, "occupied:⌥⌘V");
        let invalid = ClipboardStatusPayload {
            hotkey_state: "invalid".into(),
            hotkey_reason: None,
        };
        let problem = clipboard_problem(&invalid, "").expect("应有异常");
        assert_eq!(problem.message, "剪贴板快捷键：invalid");
    }

    #[test]
    fn alerts_notify_once_per_state_and_display() {
        let alerts = HotkeyAlerts::default();
        let problem = HotkeyProblem {
            message: "区域截图 ⌃⇧S：被占用".into(),
            dedup: "occupied:⌃⇧S".into(),
        };
        let (line, notify) = alerts.update(AlertSource::Snip, Some(problem.clone()));
        assert_eq!(line.as_deref(), Some("⚠︎ 快捷键异常：区域截图 ⌃⇧S：被占用"));
        assert_eq!(notify.as_deref(), Some("区域截图 ⌃⇧S：被占用"));
        let (_, notify) = alerts.update(AlertSource::Snip, Some(problem.clone()));
        assert_eq!(notify, None, "同状态不重复通知");
        let (line, notify) = alerts.update(AlertSource::Snip, None);
        assert_eq!(line, None);
        assert_eq!(notify, None);
        let (_, notify) = alerts.update(AlertSource::Snip, Some(problem));
        assert_eq!(
            notify.as_deref(),
            Some("区域截图 ⌃⇧S：被占用"),
            "恢复后再次异常重新提示"
        );
        // 两路来源合并显示；新异常通知一次，另一路恢复不重复提示已提示过的截图异常。
        let clip = HotkeyProblem {
            message: "剪贴板快捷键 ⌥⌘V：被占用".into(),
            dedup: "occupied:⌥⌘V".into(),
        };
        let (line, notify) = alerts.update(AlertSource::Clipboard, Some(clip.clone()));
        assert_eq!(notify.as_deref(), Some("剪贴板快捷键 ⌥⌘V：被占用"));
        let line = line.expect("仍有异常");
        assert!(line.contains("区域截图 ⌃⇧S"), "{line}");
        assert!(line.contains("剪贴板快捷键 ⌥⌘V"), "{line}");
        let (_, notify) = alerts.update(AlertSource::Clipboard, Some(clip));
        assert_eq!(notify, None, "剪贴板同状态不重复通知");
        let (line, notify) = alerts.update(AlertSource::Clipboard, None);
        assert_eq!(notify, None, "剪贴板恢复不重复提示已提示过的截图异常");
        let line = line.expect("仍有截图异常");
        assert!(line.contains("区域截图 ⌃⇧S"), "{line}");
        assert!(!line.contains("剪贴板"), "{line}");
    }

    #[test]
    fn only_menu_affecting_sections_trigger_rebuild() {
        assert!(sections_affect_menu(r#"["snip"]"#));
        assert!(sections_affect_menu(r#"["capture"]"#));
        assert!(sections_affect_menu(r#"["clipboard"]"#));
        assert!(sections_affect_menu(r#"["backup"]"#));
        assert!(!sections_affect_menu(r#"["panel"]"#));
        assert!(!sections_affect_menu("[]"));
        assert!(sections_affect_menu("not json"), "解析失败保守重建");
    }
}
