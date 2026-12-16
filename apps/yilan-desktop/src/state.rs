//! 采样节拍、设置状态与菜单栏标题。
//!
//! 设置本体（v2 读写、原子落盘、写入顺序）在 `crate::settings`；这里只保留
//! 「采样线程 / 托盘」需要的那一层适配，避免两处各持一份设置。

use std::sync::{Arc, Mutex};
use std::time::Duration;

use tauri::{AppHandle, Emitter, Manager};
use yilan_core::settings2::notify::SystemAlertRules;
use yilan_core::system_alert::{AlertEngine, Reading};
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
        // 阈值告警引擎：只在设置变化时重建，正常 tick 不读盘、也不清掉连续越线计时。
        let mut rules = SystemAlertRules::default();
        let mut engine = AlertEngine::new(rules.rules());
        #[cfg(debug_assertions)]
        let mut selftest = selftest::Selftest::from_env();
        loop {
            let snap = sampler.snapshot();
            set_tray_title(
                &app,
                &yilan_core::menubar::render_title(&settings.menubar_config(), &snap),
            );

            let current = settings.current();
            if current.notify.system_alert_rules != rules {
                rules = current.notify.system_alert_rules;
                engine = AlertEngine::new(rules.rules());
            }
            #[cfg(debug_assertions)]
            let reading = match selftest.as_mut() {
                Some(state) => state.reading(),
                None => Reading::from_snapshot(&snap),
            };
            #[cfg(not(debug_assertions))]
            let reading = Reading::from_snapshot(&snap);
            for hit in engine.update(&reading, snap.sampled_at_ms) {
                let delivered = crate::notify::deliver::deliver_alert(&app, &hit);
                eprintln!(
                    "yilan: 系统告警命中 {} {}（阈值 {}，持续 {}）→ {}",
                    hit.metric.as_str(),
                    hit.metric.format_value(hit.value),
                    hit.metric.format_value(hit.threshold),
                    yilan_core::system_alert::duration_text(hit.sustain_ms),
                    if delivered {
                        "已投递"
                    } else {
                        "未投递（未启用 / 未授权 / 节流）"
                    }
                );
            }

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

/// 调试档自检钩子：`YILAN_SYSTEM_ALERT_SELFTEST=1` 时用合成读数驱动告警引擎，
/// 不动真实快照（面板与菜单栏仍显示真数据）。
///
/// 时间线（1s 一拍，对应默认阈值 CPU 90% / 磁盘剩余 10% / 持续 10s / 冷却 300s）：
/// 0–14 拍越线 → 第 10 拍各触发一次；15–19 拍恢复；20–34 拍再次越线 → 冷却期内不重复；之后回真实读数。
#[cfg(debug_assertions)]
mod selftest {
    use yilan_core::system_alert::Reading;

    pub struct Selftest {
        tick: u64,
    }

    impl Selftest {
        pub fn from_env() -> Option<Self> {
            std::env::var("YILAN_SYSTEM_ALERT_SELFTEST")
                .ok()
                .map(|_| Self { tick: 0 })
        }

        pub fn reading(&mut self) -> Reading {
            let tick = self.tick;
            self.tick += 1;
            let breach = tick < 15 || (20..35).contains(&tick);
            match tick {
                0 => eprintln!("yilan: 系统告警自检开始（合成读数：CPU 95% / 磁盘剩余 4%）"),
                15 => eprintln!("yilan: 系统告警自检：恢复到阈值内"),
                20 => eprintln!("yilan: 系统告警自检：再次越线（冷却期内，不应重复）"),
                35 => eprintln!("yilan: 系统告警自检结束，回到真实读数"),
                _ => {}
            }
            Reading {
                cpu_percent: Some(if breach { 95.0 } else { 10.0 }),
                memory_percent: Some(35.0),
                disk_free_percent: Some(if breach { 4.0 } else { 60.0 }),
                // 温度不参与自检（保持阈值内），免得第三条告警混进来。
                thermal_celsius: Some(45.0),
            }
        }
    }
}
