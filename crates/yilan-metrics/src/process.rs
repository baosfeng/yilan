//! 进程流量探针：独立线程按设置间隔取一帧 nettop，差分后发布 Top10 并写出每拍增量历史。
//!
//! nettop 给的是进程**累计**字节：第一帧只当基线（不写历史）；之后每拍对上一帧做差分：
//! Top10 沿用同名合并 + 截断；历史写 per-PID 增量（零增量也写，表示这一拍没有流量）。
//! 关闭开关时线程不 spawn nettop、清空实时缓存、重置基线；平台不支持时 `sample()` 返回 None。

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use yilan_core::network::{top_process_rates, ProcessCounters};
use yilan_core::network_history::{
    process_byte_deltas, ProcessByteDelta, PROCESS_NET_MAX_INTERVAL_SECS,
    PROCESS_NET_MIN_INTERVAL_SECS,
};
use yilan_core::ProcessTraffic;

/// 默认探针间隔（nettop 单次约 1s）。
pub const PROBE_INTERVAL: Duration = Duration::from_secs(5);
/// 设置轮询切片：关闭 / 改间隔在切片内生效（在途 nettop 最多等其 5s 超时）。
const CONFIG_POLL: Duration = Duration::from_millis(250);

/// 探针与采样线程共享的 Top 列表槽位。
pub type TrafficCache = Arc<Mutex<Vec<ProcessTraffic>>>;

/// 每拍读取的探针配置（来自 `systemMonitor.processNet.*`）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProbeConfig {
    pub enabled: bool,
    pub interval_secs: u64,
}

impl Default for ProbeConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            interval_secs: 5,
        }
    }
}

pub fn cache() -> TrafficCache {
    Arc::new(Mutex::new(Vec::new()))
}

/// 启动探针线程；`config` 每拍读取开关与间隔，`on_deltas` 接收每拍 per-PID 增量（写历史）。
/// 开关关闭时不会调用 `sample()`（不 spawn nettop）。
pub fn spawn_probe<C, H>(slot: TrafficCache, config: C, mut on_deltas: H)
where
    C: Fn() -> ProbeConfig + Send + 'static,
    H: FnMut(u64, &[ProcessByteDelta]) + Send + 'static,
{
    std::thread::spawn(move || {
        let mut previous: Option<(Vec<ProcessCounters>, u64)> = None;
        loop {
            let cfg = config();
            if !cfg.enabled {
                previous = None;
                if let Ok(mut guard) = slot.lock() {
                    guard.clear();
                }
                std::thread::sleep(CONFIG_POLL);
                continue;
            }
            if let Some(frame) = yilan_platform::process_net::sample() {
                let now_ms = now_ms();
                if let Some((prev, prev_at)) = previous.as_ref() {
                    let dt_ms = now_ms.saturating_sub(*prev_at);
                    let top = top_process_rates(prev, &frame, dt_ms);
                    if let Ok(mut guard) = slot.lock() {
                        *guard = top;
                    }
                    // 首帧 no previous：只做基线，不写历史（也不伪造累计值）。
                    let deltas = process_byte_deltas(prev, &frame);
                    if !deltas.is_empty() {
                        on_deltas(now_ms, &deltas);
                    }
                }
                previous = Some((frame, now_ms));
            }
            let interval = probe_interval(cfg);
            let deadline = Instant::now() + interval;
            loop {
                std::thread::sleep(CONFIG_POLL);
                let next = config();
                if !next.enabled || next.interval_secs != cfg.interval_secs {
                    break;
                }
                if Instant::now() >= deadline {
                    break;
                }
            }
        }
    });
}

fn probe_interval(cfg: ProbeConfig) -> Duration {
    Duration::from_secs(cfg.interval_secs.clamp(
        PROCESS_NET_MIN_INTERVAL_SECS as u64,
        PROCESS_NET_MAX_INTERVAL_SECS as u64,
    ))
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn probe_interval_is_clamped_to_setting_range() {
        let interval = |secs| {
            probe_interval(ProbeConfig {
                enabled: true,
                interval_secs: secs,
            })
        };
        assert_eq!(interval(0), Duration::from_secs(3));
        assert_eq!(interval(5), Duration::from_secs(5));
        assert_eq!(interval(999), Duration::from_secs(60));
    }
}
