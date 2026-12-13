//! 进程榜：按 CPU / 内存排序的 Top N（压力二级页用）。
//!
//! 这里只做「已采集行 → 有序榜」的纯逻辑；读数由 `yilan-metrics` 从 sysinfo 取。
//! 榜单按 pid 保留（同名子进程各占一行），不做聚合。

use serde::{Deserialize, Serialize};

use crate::network::TOP_PROCESS_LIMIT;

/// 单个进程的瞬时占用。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct ProcessLoad {
    pub pid: u32,
    pub name: String,
    /// 瞬时 CPU 占用 0..=1；取不到为 None
    pub cpu: Option<f32>,
    /// 常驻内存字节；取不到为 None
    pub mem: Option<u64>,
}

/// 按 CPU 降序的前 10 条。
pub fn top_by_cpu(rows: &[ProcessLoad]) -> Vec<ProcessLoad> {
    rank(rows, |row| row.cpu.map(f64::from))
}

/// 按内存降序的前 10 条。
pub fn top_by_mem(rows: &[ProcessLoad]) -> Vec<ProcessLoad> {
    rank(rows, |row| row.mem.map(|mem| mem as f64))
}

/// 缺值（None）排在最后；同值按 pid 升序，保证每次采样顺序稳定。
fn rank(rows: &[ProcessLoad], key: fn(&ProcessLoad) -> Option<f64>) -> Vec<ProcessLoad> {
    let mut ranked: Vec<&ProcessLoad> = rows.iter().collect();
    ranked.sort_by(|left, right| {
        let order = match (key(left), key(right)) {
            (Some(left_key), Some(right_key)) => right_key
                .partial_cmp(&left_key)
                .unwrap_or(std::cmp::Ordering::Equal),
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (None, None) => std::cmp::Ordering::Equal,
        };
        order.then(left.pid.cmp(&right.pid))
    });
    ranked
        .into_iter()
        .take(TOP_PROCESS_LIMIT)
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(pid: u32, cpu: Option<f32>, mem: Option<u64>) -> ProcessLoad {
        ProcessLoad {
            pid,
            name: format!("p{pid}"),
            cpu,
            mem,
        }
    }

    #[test]
    fn top_processes_sort_truncate_and_missing_values() {
        let rows: Vec<ProcessLoad> = (1..=12)
            .map(|pid| {
                let cpu = if pid == 11 {
                    None
                } else {
                    Some(pid as f32 / 100.0)
                };
                let mem = if pid == 12 {
                    None
                } else {
                    Some(pid as u64 * 1_000)
                };
                row(pid, cpu, mem)
            })
            .collect();

        let cpu_top = top_by_cpu(&rows);
        assert_eq!(cpu_top.len(), TOP_PROCESS_LIMIT, "截断到 10 条");
        assert_eq!(cpu_top[0].pid, 12, "CPU 最高的排第一");
        assert!(
            cpu_top
                .windows(2)
                .all(|w| w[0].cpu.unwrap_or(f32::MIN) >= w[1].cpu.unwrap_or(f32::MIN)),
            "按 CPU 降序"
        );
        assert!(
            cpu_top.iter().all(|row| row.pid != 11),
            "缺值排最后，被截断掉"
        );

        let mem_top = top_by_mem(&rows);
        assert_eq!(mem_top[0].pid, 11, "内存最大的排第一（12 缺值）");
        assert!(
            mem_top.iter().all(|row| row.pid != 12),
            "内存缺值不占榜内位置"
        );
        assert!(mem_top.iter().all(|row| row.mem.is_some()));
        // 空输入不 panic
        assert!(top_by_cpu(&[]).is_empty());
        assert!(top_by_mem(&[]).is_empty());
    }
}
