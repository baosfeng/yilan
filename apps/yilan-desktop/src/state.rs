//! 采样节拍、设置状态与菜单栏标题。
//!
//! 职责边界：这里是唯一把「采样线程 / 托盘 / 设置文件」接起来的地方，
//! 取值与排版全部来自 `yilan-core` / `yilan-metrics` / `yilan-platform`。

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tauri::{AppHandle, Emitter, Manager};
use yilan_core::clipboard::ClipSettings;
use yilan_core::menubar::{parse_enabled, render_title, MenubarConfig};
use yilan_core::{Settings, WifiLink};
use yilan_metrics::{NetworkSampler, Sampler};
use yilan_platform::paths;

pub const METRICS_EVENT: &str = "metrics:tick";

/// 采样节拍。
const TICK: Duration = Duration::from_secs(1);
/// Wi-Fi 探测命令本身约 1s 且可能拿不到，单独线程 + 10s 节流，不占 1s 节拍。
const WIFI_PROBE_INTERVAL: Duration = Duration::from_secs(10);

pub struct SettingsState {
    path: Option<PathBuf>,
    settings: Mutex<Settings>,
}

impl SettingsState {
    pub fn new() -> Self {
        let path = paths::settings_path();
        let settings = Settings::load_or_default(path.as_deref());
        Self {
            path,
            settings: Mutex::new(settings),
        }
    }

    pub fn current(&self) -> Settings {
        self.settings
            .lock()
            .map(|slot| slot.clone())
            .unwrap_or_default()
    }

    /// 更新菜单栏配置：内存先生效，再落盘；写失败只记一条日志，不影响运行时表现。
    pub fn update_menubar(&self, config: MenubarConfig) -> Settings {
        let mut next = self.current();
        next.menubar = config;
        self.save(next)
    }

    /// 剪贴板设置：归一化后内存生效并落盘。
    pub fn update_clipboard(&self, clipboard: ClipSettings) -> ClipSettings {
        let mut next = self.current();
        next.clipboard = clipboard.normalized();
        let saved = self.save(next);
        saved.clipboard
    }

    pub fn current_clipboard(&self) -> ClipSettings {
        self.current().clipboard
    }

    fn save(&self, next: Settings) -> Settings {
        if let Ok(mut slot) = self.settings.lock() {
            *slot = next.clone();
        }
        if let Some(path) = self.path.as_deref() {
            if let Err(err) = next.save(path) {
                eprintln!("yilan: 保存设置失败 {err}");
            }
        }
        next
    }
}

impl Default for SettingsState {
    fn default() -> Self {
        Self::new()
    }
}

pub fn init_settings(app: &AppHandle) -> Arc<SettingsState> {
    let state = Arc::new(SettingsState::new());
    app.manage(Arc::clone(&state));
    state
}

#[tauri::command]
pub fn settings_get(state: tauri::State<'_, Arc<SettingsState>>) -> Settings {
    state.current()
}

/// 菜单栏指标改配置：`enabled` 传指标 id 数组，未知 id 由白名单丢弃。
#[tauri::command]
pub fn settings_set_menubar(
    enabled: Vec<String>,
    unit_compact: bool,
    state: tauri::State<'_, Arc<SettingsState>>,
) -> Settings {
    state.update_menubar(MenubarConfig {
        enabled: parse_enabled(&enabled),
        unit_compact,
    })
}

pub fn start_sampling(app: AppHandle, settings: Arc<SettingsState>) {
    let wifi = NetworkSampler::wifi_cache();
    let traffic = yilan_metrics::process::cache();
    spawn_wifi_probe(Arc::clone(&wifi));
    // 进程 Top 由独立探针线程填充（nettop 单次约 1s），不占 1s 节拍。
    yilan_metrics::process::spawn_probe(Arc::clone(&traffic));
    // 温度由独立线程 5s 刷新（IOHID 单次约 20ms），1s 节拍只读缓存。
    let thermal = yilan_metrics::spawn_thermal_probe();

    std::thread::spawn(move || {
        let mut sampler = Sampler::with_caches(wifi, traffic, thermal);
        loop {
            let snap = sampler.snapshot();
            set_tray_title(&app, &render_title(&settings.current().menubar, &snap));
            let _ = app.emit(METRICS_EVENT, &snap);
            std::thread::sleep(TICK);
        }
    });
}

fn spawn_wifi_probe(cache: Arc<Mutex<Option<WifiLink>>>) {
    std::thread::spawn(move || loop {
        if let Some(link) = yilan_platform::wifi::probe() {
            if let Ok(mut slot) = cache.lock() {
                *slot = Some(link);
            }
        }
        std::thread::sleep(WIFI_PROBE_INTERVAL);
    });
}

fn set_tray_title(app: &AppHandle, title: &str) {
    if let Some(tray) = app.tray_by_id(crate::tray::TRAY_ID) {
        let _ = if title.is_empty() {
            tray.set_title(None::<String>)
        } else {
            tray.set_title(Some(title))
        };
    }
}
