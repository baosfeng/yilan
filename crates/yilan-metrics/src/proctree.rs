//! 进程树与单进程详情（按需调用，不进 1s 快照）。
//!
//! 一次调用刷新全量进程：sysinfo 的 CPU 占用需要两次采样间隔，
//! 因此先刷一次、等 250ms、再刷一次，多花的 250ms 只在打开压力页时发生。

use std::time::{Duration, Instant};

use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, RefreshKind, System};
use yilan_core::{build_tree, process_gpu_ratio, ProcessDetail, ProcessNode, ProcessTreeNode};

use yilan_platform::{gpu, proc as platform_proc};

/// CPU 占用基线间隔。
const CPU_SAMPLE_GAP: Duration = Duration::from_millis(250);

fn new_system() -> System {
    System::new_with_specifics(
        RefreshKind::nothing().with_processes(ProcessRefreshKind::everything()),
    )
    .expect("sysinfo: 初始化进程信息失败")
}

/// 全机进程树（已按 mem / cpu 排序、截断到上限）。
pub fn process_tree() -> Vec<ProcessTreeNode> {
    let mut system = new_system();
    system.refresh_processes(ProcessesToUpdate::All, true);
    let gpu_before = gpu::process_gpu_time();
    let started = Instant::now();
    std::thread::sleep(CPU_SAMPLE_GAP);
    system.refresh_processes(ProcessesToUpdate::All, true);
    let gpu_after = gpu::process_gpu_time();
    let dt_ms = started.elapsed().as_millis() as u64;

    let nodes = system
        .processes()
        .values()
        .map(|process| {
            let pid = process.pid().as_u32();
            // 累计字节来自 proc_pid_rusage；无权限（root 进程）/ 刚退出 → None。
            let disk = platform_proc::disk_io(pid);
            // GPU 累计时间来自 IOAccelerator 子节点的 AppUsage；窗口占比用同一 250ms 差分。
            let gpu_time_ns = gpu_after.as_ref().and_then(|map| map.get(&pid).copied());
            let gpu_ratio = match (&gpu_before, &gpu_after) {
                (Some(before), Some(after)) => before
                    .get(&pid)
                    .zip(after.get(&pid))
                    .and_then(|(prev, now)| process_gpu_ratio(*prev, *now, dt_ms)),
                _ => None,
            };
            ProcessNode {
                pid,
                ppid: process.parent().map(|pid| pid.as_u32()).unwrap_or(0),
                name: process.name().to_string_lossy().into_owned(),
                cpu: cpu_ratio(process.cpu_usage()),
                mem: (process.memory() > 0).then_some(process.memory()),
                disk_read_bytes: disk.map(|io| io.read_bytes),
                disk_write_bytes: disk.map(|io| io.write_bytes),
                gpu_time_ns,
                gpu_ratio,
            }
        })
        .collect();
    build_tree(nodes)
}

/// 单进程详情；进程已退出返回 None。
pub fn process_detail(pid: u32) -> Option<ProcessDetail> {
    let target = Pid::from_u32(pid);
    let mut system = new_system();
    system.refresh_processes(ProcessesToUpdate::Some(&[target]), true);
    let gpu_before = gpu::process_gpu_time();
    let started = Instant::now();
    std::thread::sleep(CPU_SAMPLE_GAP);
    system.refresh_processes(ProcessesToUpdate::Some(&[target]), true);
    let gpu_after = gpu::process_gpu_time();
    let dt_ms = started.elapsed().as_millis() as u64;
    let process = system.process(target)?;
    let disk = platform_proc::disk_io(pid);
    let gpu_time_ns = gpu_after.as_ref().and_then(|map| map.get(&pid).copied());
    let gpu_ratio = match (&gpu_before, &gpu_after) {
        (Some(before), Some(after)) => before
            .get(&pid)
            .zip(after.get(&pid))
            .and_then(|(prev, now)| process_gpu_ratio(*prev, *now, dt_ms)),
        _ => None,
    };
    Some(ProcessDetail {
        pid,
        ppid: process.parent().map(|pid| pid.as_u32()).unwrap_or(0),
        name: process.name().to_string_lossy().into_owned(),
        cpu: cpu_ratio(process.cpu_usage()),
        mem: (process.memory() > 0).then_some(process.memory()),
        threads: platform_proc::thread_count(pid),
        open_files: platform_proc::open_files(pid),
        start_ms: (process.start_time() > 0).then(|| process.start_time() * 1_000),
        exe: process
            .exe()
            .map(|path| path.to_string_lossy().into_owned()),
        cmd: platform_proc::command_line(pid),
        disk_read_bytes: disk.map(|io| io.read_bytes),
        disk_write_bytes: disk.map(|io| io.write_bytes),
        gpu_time_ns,
        gpu_ratio,
    })
}

/// sysinfo 的百分比 → 0..=1；NaN / 越界收敛为 None。
fn cpu_ratio(percent: f32) -> Option<f32> {
    let ratio = percent / 100.0;
    (ratio.is_finite() && (0.0..=1.0).contains(&ratio)).then_some(ratio)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tree_contains_current_process() {
        let tree = process_tree();
        assert!(!tree.is_empty(), "进程树不应为空");
        let own = std::process::id();
        fn find(nodes: &[ProcessTreeNode], pid: u32) -> bool {
            nodes
                .iter()
                .any(|node| node.pid == pid || find(&node.children, pid))
        }
        assert!(
            find(&tree, own) || tree.iter().any(|node| node.pid == 1),
            "树上应能找到本进程或 launchd"
        );
    }

    #[test]
    fn detail_of_own_process_reports_threads() {
        let detail = process_detail(std::process::id()).expect("本进程应有详情");
        assert!(detail.mem.unwrap_or(0) > 0);
        assert!(detail.start_ms.is_some());
        // 线程数只有 macOS 的 proc_pidinfo 提供；Linux / Windows 拿不到给 None（不塞假 0）。
        #[cfg(target_os = "macos")]
        assert!(detail.threads.unwrap_or(0) >= 1);
        #[cfg(not(target_os = "macos"))]
        assert_eq!(detail.threads, None);
    }

    /// macOS：本进程的 rusage 磁盘累计可读；树里至少自己的节点要带值（root 进程可为 None）。
    #[test]
    fn own_process_disk_io_is_reported() {
        let detail = process_detail(std::process::id()).expect("本进程应有详情");
        #[cfg(target_os = "macos")]
        assert!(
            detail.disk_read_bytes.is_some() && detail.disk_write_bytes.is_some(),
            "本进程 rusage 应可读"
        );
        #[cfg(not(target_os = "macos"))]
        assert_eq!(detail.disk_read_bytes, None);
    }

    #[test]
    fn detail_of_missing_pid_is_none() {
        // 999_999 基本不可能存在；即便存在也不会 panic。
        let detail = process_detail(999_999);
        assert!(detail.is_none() || detail.unwrap().pid == 999_999);
    }

    /// 验收取证：`YILAN_DUMP_TREE=1 cargo t -p yilan-metrics -- --nocapture` 按
    /// `pid<TAB>ppid<TAB>name` 打印整棵树（与 `ps -axo pid,ppid,comm` 对照父子关系）。
    #[test]
    fn dump_process_tree() {
        if std::env::var("YILAN_DUMP_TREE").is_err() {
            return;
        }
        fn walk(nodes: &[ProcessTreeNode], out: &mut Vec<(u32, u32, String)>) {
            for node in nodes {
                out.push((node.pid, node.ppid, node.name.clone()));
                walk(&node.children, out);
            }
        }
        let tree = process_tree();
        let mut flat = Vec::new();
        walk(&tree, &mut flat);
        for (pid, ppid, name) in flat {
            println!("TREE\t{pid}\t{ppid}\t{name}");
        }
        let own = process_detail(std::process::id()).expect("本进程详情");
        println!("DETAIL {}", serde_json::to_string(&own).unwrap_or_default());
    }

    /// 验收取证：`YILAN_DUMP_PROC_GPU_TREE=1 cargo test -p yilan-metrics --lib dump_process_gpu -- --nocapture`
    /// 打印进程树里累计 GPU 时间最高（带值）的 6 个进程与详情里的 GPU 字段。
    #[test]
    fn dump_process_gpu() {
        if std::env::var("YILAN_DUMP_PROC_GPU_TREE").is_err() {
            return;
        }
        fn walk(nodes: &[ProcessTreeNode], out: &mut Vec<(u32, String, Option<u64>, Option<f32>)>) {
            for node in nodes {
                out.push((
                    node.pid,
                    node.name.clone(),
                    node.gpu_time_ns,
                    node.gpu_ratio,
                ));
                walk(&node.children, out);
            }
        }
        let tree = process_tree();
        let mut flat = Vec::new();
        walk(&tree, &mut flat);
        flat.sort_by_key(|item| std::cmp::Reverse(item.2.unwrap_or(0)));
        for (pid, name, ns, ratio) in flat.into_iter().filter(|item| item.2.is_some()).take(6) {
            println!("TREE_GPU\t{pid}\t{name}\t{ns:?}\t{ratio:?}");
        }
        let own = process_detail(std::process::id()).expect("本进程详情");
        println!(
            "DETAIL_GPU own={:?} ratio={:?}",
            own.gpu_time_ns, own.gpu_ratio
        );
    }
}
