//! 进程流量探针：独立线程每 5s 取一帧 nettop，与上一帧差分后发布 Top10。
//!
//! nettop 给的是进程**累计**字节，所以第一帧只当基线，启动后约 6s 才有榜单；
//! 平台不支持时 `sample()` 返回 None，线程空转，槽位保持空表。

use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use yilan_core::network::{top_process_rates, ProcessCounters};
use yilan_core::ProcessTraffic;

/// 探针间隔（nettop 单次约 1s）。
pub const PROBE_INTERVAL: Duration = Duration::from_secs(5);

/// 探针与采样线程共享的 Top 列表槽位。
pub type TrafficCache = Arc<Mutex<Vec<ProcessTraffic>>>;

pub fn cache() -> TrafficCache {
    Arc::new(Mutex::new(Vec::new()))
}

/// 启动探针线程；拿不到数据的平台不会起子进程。
pub fn spawn_probe(slot: TrafficCache) {
    std::thread::spawn(move || {
        let mut previous: Option<(Vec<ProcessCounters>, u64)> = None;
        loop {
            if let Some(frame) = yilan_platform::process_net::sample() {
                let now_ms = now_ms();
                if let Some((prev, prev_at)) = previous.as_ref() {
                    let dt_ms = now_ms.saturating_sub(*prev_at);
                    let top = top_process_rates(prev, &frame, dt_ms);
                    if let Ok(mut guard) = slot.lock() {
                        *guard = top;
                    }
                }
                previous = Some((frame, now_ms));
            }
            std::thread::sleep(PROBE_INTERVAL);
        }
    });
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}
