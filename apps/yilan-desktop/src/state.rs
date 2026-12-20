//! 采样节拍、设置状态与菜单栏标题。
//!
//! 设置本体（v2 读写、原子落盘、写入顺序）在 `crate::settings`；这里只保留
//! 「采样线程 / 托盘」需要的那一层适配，避免两处各持一份设置。

use std::collections::BTreeMap;
use std::sync::mpsc::RecvTimeoutError;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tauri::{AppHandle, Emitter, Listener, Manager};
use yilan_core::menubar::MetricId;
use yilan_core::network_history::NetworkHistorySample;
use yilan_core::settings2::notify::SystemAlertRules;
use yilan_core::system_alert::{AlertEngine, AlertKind, Reading};
use yilan_core::{MetricsSnapshot, WifiLink};
use yilan_metrics::{NetworkSampler, Sampler};

use crate::settings::SettingsStore;

pub const METRICS_EVENT: &str = "metrics:tick";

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
    // 历史库与剪贴板共用 ClipboardState.store（同一个 clipboard.db）；取不到就不写历史。
    let history_store = app
        .try_state::<Arc<crate::clipboard::ClipboardState>>()
        .and_then(|state| state.store.clone());
    // 进程 Top 与进程网络历史由独立探针线程填充（nettop 单次约 1s），不占 1s 节拍。
    // 开关关闭时探针不 spawn nettop；间隔 / 开关每拍从设置读取。
    let probe_settings = Arc::clone(&settings);
    let probe_store = history_store.clone();
    let mut probe_history_failed = false;
    yilan_metrics::process::spawn_probe(
        Arc::clone(&traffic),
        move || {
            let current = probe_settings.current();
            yilan_metrics::process::ProbeConfig {
                enabled: current.system_monitor.process_net.enabled,
                interval_secs: current.system_monitor.process_net.interval_secs.max(0) as u64,
            }
        },
        move |ts_ms, deltas| {
            let Some(store) = probe_store.as_ref() else {
                return;
            };
            let samples: Vec<NetworkHistorySample> = deltas
                .iter()
                .map(|delta| NetworkHistorySample {
                    ts_ms,
                    pid: delta.pid,
                    name: delta.name.clone(),
                    bundle: None,
                    rx_bytes: delta.rx_bytes,
                    tx_bytes: delta.tx_bytes,
                })
                .collect();
            match store.network_history_insert(&samples) {
                Ok(()) => probe_history_failed = false,
                Err(err) => {
                    if !probe_history_failed {
                        eprintln!("yilan: 进程网络历史写入失败（后续失败不再重复记录）：{err}");
                        probe_history_failed = true;
                    }
                }
            }
        },
    );
    // 温度由独立线程 5s 刷新（IOHID 单次约 20ms），1s 节拍只读缓存。
    let thermal = yilan_metrics::spawn_thermal_probe();
    // 菜单栏 Token 三项：TokenState 在 start_sampling 之前已 manage；缺失时按 None 渲染 —。
    let token_state = app
        .try_state::<Arc<crate::token::TokenState>>()
        .map(|state| state.inner().clone());

    // 设置变更即时唤醒：改密度 / 布局 / 采样周期后不等本次 sleep 结束。
    // 只关心采样与菜单栏相关的段，剪贴板等高频 patch 不打断节拍。
    let (wake_tx, wake_rx) = std::sync::mpsc::sync_channel::<()>(1);
    let _ = app.listen(
        crate::settings::commands::SETTINGS_CHANGED_EVENT,
        move |event| {
            let payload = event.payload();
            if payload.contains("menuBar")
                || payload.contains("general")
                || payload.contains("systemMonitor")
            {
                let _ = wake_tx.try_send(());
            }
        },
    );

    std::thread::spawn(move || {
        let mut sampler = Sampler::with_caches(wifi, traffic, thermal);
        let mut history_failure_logged = false;
        let mut history_unavailable_logged = false;
        // M16.4 · S7：白名单温度 / 风扇历史 10s 节流；开关关闭时不采样。
        let mut sensor_gate = yilan_core::sensor_history::SensorHistoryGate::default();
        let mut sensor_history_failure_logged = false;
        // 阈值告警引擎：只在设置变化时重建，正常 tick 不读盘、也不清掉连续越线计时。
        let mut rules = SystemAlertRules::default();
        let mut engine = AlertEngine::new(rules.rules());
        // M16.4：SMART 探针惰性启动 —— 只有启用 smartStatus 规则后才起线程跑 diskutil。
        let mut smart: Option<yilan_metrics::SmartCache> = None;
        let mut histories = Histories::default();
        let base_icon = tray_icon_rgba();
        let mut icon_works = base_icon.is_some();
        let mut showing_spark = false;
        #[cfg(debug_assertions)]
        let mut selftest = selftest::Selftest::from_env();
        loop {
            while wake_rx.try_recv().is_ok() {}
            let snap = sampler.snapshot();
            let current = settings.current();
            let token = token_state.as_ref().and_then(|state| state.menubar_token());
            histories.record(&snap, token.as_ref());
            // M13.9：每个 tick 落库（INSERT OR REPLACE + 保留期裁剪）；失败只记一次日志，不影响面板 / 菜单栏。
            match history_store.as_deref() {
                Some(store) => {
                    if let Some(sample) =
                        yilan_core::metrics::MetricHistorySample::from_snapshot(&snap)
                    {
                        let retention_days =
                            current.system_monitor.history_retention_days.max(0) as u32;
                        match store.history_insert_with_retention(&sample, retention_days) {
                            Ok(()) => history_failure_logged = false,
                            Err(err) => {
                                if !history_failure_logged {
                                    eprintln!(
                                        "yilan: 系统历史写入失败（后续失败不再重复记录）：{err}"
                                    );
                                    history_failure_logged = true;
                                }
                            }
                        }
                    }
                }
                None => {
                    if !history_unavailable_logged {
                        eprintln!("yilan: 历史库不可用（剪贴板 store 未打开），系统指标不落库");
                        history_unavailable_logged = true;
                    }
                }
            }
            // M16.4 · S7：白名单传感器（CPU×2 / GPU / SSD 温度 + 风扇×4）每 10s 落一条历史；
            // 成功才推进闸门；无读数 / 枚举失败不写行（不写假 0），失败只记一次日志。
            if current.system_monitor.sensor_history_enabled && sensor_gate.due(snap.sampled_at_ms)
            {
                if let (Some(store), Some(sensor_snap)) =
                    (history_store.as_deref(), snap.sensors.as_ref())
                {
                    let readings = yilan_core::sensor_history::sensor_history_readings(sensor_snap);
                    if !readings.is_empty() {
                        match store.sensor_history_insert(snap.sampled_at_ms, &readings) {
                            Ok(()) => {
                                sensor_gate.mark(snap.sampled_at_ms);
                                sensor_history_failure_logged = false;
                            }
                            Err(err) => {
                                if !sensor_history_failure_logged {
                                    eprintln!(
                                        "yilan: 传感器历史写入失败（后续失败不再重复记录）：{err}"
                                    );
                                    sensor_history_failure_logged = true;
                                }
                            }
                        }
                    }
                }
            }
            let config = settings.menubar_config();
            let options = yilan_core::menubar::RenderOptions {
                density: &current.menu_bar.density,
                layout: &current.menu_bar.layout,
                template: &current.menu_bar.template,
                label_style: &current.menu_bar.label_style,
                custom_labels: &current.menu_bar.custom_labels,
                metric_templates: &current.menu_bar.metric_templates,
                sparkline_metric: &current.menu_bar.sparkline_metric,
                // M19：showsCPU 已并入 menuBar.metrics（加载时归一），渲染层恒传 false。
                shows_cpu: false,
            };
            let mut title = yilan_core::menubar::render_title_with_token(
                &config,
                &options,
                &snap,
                token.as_ref(),
            );
            // 托盘 sparkline：有历史就按配置选指标生成 RGBA 模板图标；
            // 系统 / Tauri 拒绝时退化为标题里的趋势箭头（只退化一次，不反复尝试）。
            let spark = yilan_core::menubar::sparkline_metric_for(&config, &options)
                .map(|metric| histories.series(metric))
                .filter(|samples| samples.len() >= 2);
            if let Some(samples) = spark {
                if icon_works {
                    if let Some((rgba, width, height)) = base_icon.as_ref() {
                        let (image, image_w, image_h) = yilan_core::menubar::compose_sparkline_icon(
                            rgba,
                            *width,
                            *height,
                            samples,
                            yilan_core::menubar::SPARKLINE_WIDTH,
                            yilan_core::menubar::SPARKLINE_HEIGHT,
                            2,
                        );
                        match apply_tray_icon(&app, image, image_w, image_h) {
                            Ok(()) => showing_spark = true,
                            Err(err) => {
                                icon_works = false;
                                eprintln!(
                                    "yilan: 托盘 sparkline 图标设置失败，降级为标题趋势箭头：{err}"
                                );
                            }
                        }
                    } else {
                        icon_works = false;
                    }
                }
                if !icon_works && !title.is_empty() {
                    title.push(' ');
                    title.push_str(yilan_core::menubar::trend_arrow(samples));
                }
            } else if showing_spark {
                // 指标被取消勾选 / 历史不足：恢复原托盘图标，不留上一轮的火花线。
                if let Some((rgba, width, height)) = base_icon.as_ref() {
                    match apply_tray_icon(&app, rgba.clone(), *width, *height) {
                        Ok(()) => showing_spark = false,
                        Err(err) => {
                            icon_works = false;
                            eprintln!("yilan: 恢复托盘原图标失败：{err}");
                        }
                    }
                }
            }
            set_tray_title(&app, &title);

            if current.notify.system_alert_rules != rules {
                rules = current.notify.system_alert_rules;
                engine = AlertEngine::new(rules.rules());
            }
            if rules.smart_status.enabled && smart.is_none() {
                smart = Some(yilan_metrics::spawn_smart_probe());
            }
            let smart_status = smart.as_ref().and_then(|cache| {
                cache
                    .lock()
                    .ok()
                    .and_then(|slot| slot.as_ref().map(|disk| disk.status))
            });
            // 默认路由探测只在 networkDown 启用时做（关闭时零额外系统调用）。
            let network_down = if rules.network_down.enabled {
                yilan_platform::net::has_default_route().map(|up| !up)
            } else {
                None
            };
            let real_reading = Reading::from_snapshot(&snap)
                .with_network_down(network_down)
                .with_smart_status(smart_status);
            #[cfg(debug_assertions)]
            let reading = match selftest.as_mut() {
                Some(state) => state.reading(),
                None => real_reading,
            };
            #[cfg(not(debug_assertions))]
            let reading = real_reading;
            for hit in engine.update(&reading, snap.sampled_at_ms) {
                let delivered = crate::notify::deliver::deliver_alert(&app, &hit);
                eprintln!(
                    "yilan: 系统告警{} {} {}（阈值 {}，持续 {}）→ {}",
                    match hit.kind {
                        AlertKind::Triggered => "命中",
                        AlertKind::Recovered => "恢复",
                    },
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
            let interval = Duration::from_millis(
                current.system_monitor.sample_interval.clamp(500, 5_000) as u64,
            );
            match wake_rx.recv_timeout(interval) {
                Ok(()) => {}
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => std::thread::sleep(interval),
            }
        }
    });
}

/// 菜单栏趋势历史（最多 24 点）：CPU 比例 / 内存比例 / 下载速率（字节/秒）。
#[derive(Default)]
struct Histories {
    series: BTreeMap<MetricId, Vec<f32>>,
}

impl Histories {
    fn record(
        &mut self,
        snap: &MetricsSnapshot,
        token: Option<&yilan_core::menubar::MenubarToken>,
    ) {
        // 每个指标独立记录 core 给出的可得值；None（尚未采集）不写假 0。
        for id in MetricId::ALL {
            if let Some(value) = yilan_core::menubar::sparkline_value_with_token(id, snap, token) {
                push_capped(self.series.entry(id).or_default(), value);
            }
        }
    }

    fn series(&self, metric: MetricId) -> &[f32] {
        self.series.get(&metric).map(Vec::as_slice).unwrap_or(&[])
    }
}

fn push_capped(samples: &mut Vec<f32>, value: f32) {
    if !value.is_finite() {
        return;
    }
    samples.push(value);
    if samples.len() > yilan_core::menubar::HISTORY_LEN {
        samples.remove(0);
    }
}

/// 原托盘模板图标的 RGBA + 尺寸；读不到则不显示火花线（标题趋势箭头仍可用）。
fn tray_icon_rgba() -> Option<(Vec<u8>, u32, u32)> {
    let image = tauri::image::Image::from_bytes(include_bytes!("../icons/tray.png")).ok()?;
    Some((image.rgba().to_vec(), image.width(), image.height()))
}

/// 设置托盘模板图标；没有托盘实例或系统拒绝时返回 Err。
fn apply_tray_icon(app: &AppHandle, rgba: Vec<u8>, width: u32, height: u32) -> Result<(), String> {
    let tray = app
        .tray_by_id(crate::tray::TRAY_ID)
        .ok_or_else(|| "找不到托盘实例".to_string())?;
    let image = tauri::image::Image::new_owned(rgba, width, height);
    tray.set_icon_templated(Some(image))
        .map_err(|err| err.to_string())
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
                ..Reading::default()
            }
        }
    }
}
