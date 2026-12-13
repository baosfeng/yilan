//! 采样节拍、设置状态与菜单栏标题。
//!
//! 设置本体（v2 读写、原子落盘、写入顺序）在 `crate::settings`；这里只保留
//! 「采样线程 / 托盘」需要的那一层适配，避免两处各持一份设置。

use std::sync::{Arc, Mutex};
use std::time::Duration;

use tauri::{AppHandle, Emitter, Manager};
use yilan_core::WifiLink;
use yilan_metrics::{NetworkSampler, Sampler};

use crate::settings::SettingsStore;

pub const METRICS_EVENT: &str = "metrics:tick";

/// 采样节拍。
const TICK: Duration = Duration::from_secs(1);
/// Wi-Fi 探测命令本身约 1s 且可能拿不到，单独线程 + 10s 节流，不占 1s 节拍。
const WIFI_PROBE_INTERVAL: Duration = Duration::from_secs(10);

/// 设置状态的公开别名：`clipboard` 与命令层共用同一份实例。
pub use crate::settings::SettingsStore as SettingsState;

/// 注册设置状态；迁移已在 `lib.rs` 的 setup 里先跑过。
pub fn init_settings(app: &AppHandle) -> Arc<SettingsState> {
    let store = Arc::new(SettingsStore::new());
    app.manage(Arc::clone(&store));
    store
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
            set_tray_title(
                &app,
                &yilan_core::menubar::render_title(&settings.menubar_config(), &snap),
            );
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
