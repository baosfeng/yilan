//! 系统指标采样：CPU / 内存 / 进程数。
//!
//! 采样口径与平台无关，具体读数交给 sysinfo；本层只负责「把读数变成快照」。

use std::time::{SystemTime, UNIX_EPOCH};

use sysinfo::{CpuRefreshKind, MemoryRefreshKind, ProcessesToUpdate, RefreshKind, System};
use yilan_core::MetricsSnapshot;

pub struct Sampler {
    sys: System,
}

impl Sampler {
    pub fn new() -> Self {
        let mut sys = System::new_with_specifics(
            RefreshKind::nothing()
                .with_cpu(CpuRefreshKind::everything())
                .with_memory(MemoryRefreshKind::everything()),
        )
        .expect("sysinfo: 初始化系统信息失败");
        // 首次读数没有基线，先采一次，避免第一个快照恒为 0。
        sys.refresh_cpu_usage();
        std::thread::sleep(std::time::Duration::from_millis(120));
        Self { sys }
    }

    pub fn snapshot(&mut self) -> MetricsSnapshot {
        self.sys.refresh_cpu_usage();
        self.sys.refresh_memory();
        self.sys.refresh_processes(ProcessesToUpdate::All, true);

        let cpu_per_core = self.sys.cpus().iter().map(|c| c.usage() / 100.0).collect();
        let total = self.sys.total_memory();
        let used = self.sys.used_memory();

        MetricsSnapshot {
            cpu: self.sys.global_cpu_usage() / 100.0,
            cpu_per_core,
            mem_used: used,
            mem_total: total,
            process_count: self.sys.processes().len(),
            sampled_at_ms: now_ms(),
        }
    }
}

impl Default for Sampler {
    fn default() -> Self {
        Self::new()
    }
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
    fn snapshot_has_sane_ranges() {
        let mut sampler = Sampler::new();
        let snap = sampler.snapshot();
        assert!(
            (0.0..=1.0).contains(&snap.cpu),
            "cpu out of range: {}",
            snap.cpu
        );
        assert!(snap.mem_total > 0);
        assert!(snap.mem_used <= snap.mem_total);
        assert!(!snap.cpu_per_core.is_empty());
    }
}
