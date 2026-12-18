/// 系统页按需命令边界：页面只调这一层；DEV（无 Tauri 宿主）下给内存 mock。
import { invoke } from "@tauri-apps/api/core";
import { isMockMode } from "../mock";
import type { DiskSmart, ProcessDetail, ProcessTreeNode } from "../types";

/// 浏览器里预览用的假进程树（结构与真数据一致，用于布局自检）。
function mockTree(): ProcessTreeNode[] {
  const node = (pid: number, ppid: number, name: string, cpu: number, mem: number, children: ProcessTreeNode[] = []): ProcessTreeNode => ({
    pid, ppid, name, cpu, mem, children,
  });
  return [
    node(1, 0, "launchd", 0.01, 12_000_000, [
      node(420, 1, "WindowServer", 0.08, 320_000_000, [
        node(421, 420, "Google Chrome", 0.12, 1_240_000_000, [
          node(422, 421, "Google Chrome Helper (Renderer)", 0.05, 420_000_000),
          node(423, 421, "Google Chrome Helper (GPU)", 0.02, 180_000_000),
        ]),
      ]),
      node(610, 1, "node", 0.04, 260_000_000, [node(611, 610, "worker", 0.03, 90_000_000)]),
      node(700, 1, "com.apple.WebKit.Networking", 0.01, 80_000_000),
    ]),
  ];
}

function mockDetail(pid: number): ProcessDetail {
  return {
    pid,
    ppid: 1,
    name: "Google Chrome",
    cpu: 0.12,
    mem: 1_240_000_000,
    threads: 32,
    open_files: 148,
    start_ms: Date.now() - 3_600_000,
    exe: "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
    cmd: "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome --no-startup-window",
  };
}

/// 全机进程树（已排序、已截断）。
export async function systemProcessTree(): Promise<ProcessTreeNode[]> {
  if (isMockMode) return mockTree();
  return invoke<ProcessTreeNode[]>("system_process_tree");
}

/// 单进程详情；进程已退出返回 null。
export async function systemProcessDetail(pid: number): Promise<ProcessDetail | null> {
  if (isMockMode) return mockDetail(pid);
  return invoke<ProcessDetail | null>("system_process_detail", { pid });
}

/// 整盘 SMART；不可得时 status 为 unknown。
export async function systemDiskSmart(): Promise<DiskSmart> {
  if (isMockMode) return { status: "verified", device: "disk3" };
  return invoke<DiskSmart>("system_disk_smart");
}

/* ---- M13.9 系统指标历史（契约 docs/24） ---- */

export type HistoryRange = "1h" | "6h" | "24h" | "7d";

/// 与 Rust `MetricHistoryPoint` 一一对应（serde 默认 snake_case）。
export interface MetricHistoryPoint {
  ts_ms: number;
  cpu: number;
  mem_ratio: number;
  mem_used: number;
  mem_total: number;
  /// 桶内 AVG；整桶缺失时为 null（不填 0）。
  rx_bps: number | null;
  tx_bps: number | null;
  disk_read_bps: number | null;
  disk_write_bps: number | null;
  samples: number;
  /// M16.3 新序列：桶内 AVG，整桶缺失为 null（不填 0）。
  swap_used: number | null;
  swap_total: number | null;
  pressure_pct: number | null;
  gpu_usage: number | null;
  gpu_power_w: number | null;
  battery_percent: number | null;
  fan_rpm_avg: number | null;
  mem_compressed: number | null;
}

/// 与 Rust `MetricHistory` 一一对应。
export interface MetricHistory {
  range: HistoryRange;
  from_ms: number;
  to_ms: number;
  bucket_ms: number;
  points: MetricHistoryPoint[];
}

/// 可画曲线的历史序列键。
export type HistoryMetricKey =
  | "cpu"
  | "mem_ratio"
  | "rx_bps"
  | "tx_bps"
  | "disk_read_bps"
  | "disk_write_bps"
  | "swap_used"
  | "swap_total"
  | "pressure_pct"
  | "gpu_usage"
  | "gpu_power_w"
  | "battery_percent"
  | "fan_rpm_avg"
  | "mem_compressed";

export interface HistorySeriesSpec {
  key: HistoryMetricKey;
  label: string;
  color: string;
}

export const HISTORY_RANGES: HistoryRange[] = ["1h", "6h", "24h", "7d"];

/// 桶宽与 Rust `HistoryRange::bucket_ms` 同口径；24h = 288 点。
const HISTORY_BUCKETS: Record<HistoryRange, { spanMs: number; bucketMs: number }> = {
  "1h": { spanMs: 3_600_000, bucketMs: 15_000 },
  "6h": { spanMs: 21_600_000, bucketMs: 90_000 },
  "24h": { spanMs: 86_400_000, bucketMs: 300_000 },
  "7d": { spanMs: 604_800_000, bucketMs: 3_600_000 },
};

/// 浏览器预览（isMockMode）用的确定性合成历史：不写进 mock.ts，不影响真实数据路径。
function mockHistory(range: HistoryRange): MetricHistory {
  const { spanMs, bucketMs } = HISTORY_BUCKETS[range];
  const now = Date.now();
  const from = now - spanMs;
  const slots = Math.floor(spanMs / bucketMs);
  const total = 16 * 1024 ** 3;
  const points: MetricHistoryPoint[] = [];
  for (let i = 0; i < slots; i++) {
    const phase = i / Math.max(1, slots / 12);
    const cpu = Math.min(0.98, Math.max(0.02, 0.28 + 0.16 * Math.sin(phase) + 0.05 * Math.sin(phase * 3.1)));
    const memRatio = Math.min(0.95, Math.max(0.2, 0.58 + 0.06 * Math.sin(phase / 2 + 0.7)));
    const rx = Math.max(0, 2_200_000 + 1_600_000 * Math.sin(phase * 1.7) + 600_000 * Math.sin(phase * 5.3));
    const tx = Math.max(0, 420_000 + 260_000 * Math.sin(phase * 1.3 + 1) + 90_000 * Math.sin(phase * 4.1));
    points.push({
      ts_ms: from + i * bucketMs,
      cpu,
      mem_ratio: memRatio,
      mem_used: memRatio * total,
      mem_total: total,
      rx_bps: rx,
      tx_bps: tx,
      disk_read_bps: Math.max(0, 900_000 + 700_000 * Math.sin(phase * 0.9)),
      disk_write_bps: Math.max(0, 320_000 + 280_000 * Math.sin(phase * 1.4 + 2)),
      samples: 1,
      swap_used: Math.max(0, 1_200_000_000 + 300_000_000 * Math.sin(phase / 3)),
      swap_total: 2_147_483_648,
      pressure_pct: Math.max(0, 38 + 14 * Math.sin(phase / 2 + 0.4)),
      gpu_usage: Math.max(0, 0.22 + 0.14 * Math.sin(phase * 1.2 + 0.6)),
      gpu_power_w: Math.max(0, 4.2 + 1.8 * Math.sin(phase * 0.8)),
      battery_percent: Math.max(0, 78 - 6 * Math.sin(phase / 4)),
      fan_rpm_avg: Math.max(0, 1_300 + 380 * Math.sin(phase / 2 + 1.1)),
      mem_compressed: Math.max(0, 420_000_000 + 90_000_000 * Math.sin(phase / 2)),
    });
  }
  return { range, from_ms: from, to_ms: now, bucket_ms: bucketMs, points };
}

/// 系统指标历史（SQLite 降采样）：range 为 1h / 6h / 24h / 7d，后端保证每序列 ≤ 300 点。
/// 浏览器预览走本文件内的确定性合成数据；真实模式直接调用 system_history。
export async function systemHistory(range: HistoryRange): Promise<MetricHistory> {
  if (isMockMode) return mockHistory(range);
  return invoke<MetricHistory>("system_history", { range });
}

/// M16.3 历史导出：dir 来自 settings_pick_directory；成功返回写入文件绝对路径，失败抛中文错误。
export type HistoryExportFormat = "csv" | "json";

export async function systemHistoryExport(
  range: HistoryRange,
  format: HistoryExportFormat,
  dir: string,
): Promise<string> {
  if (isMockMode) throw new Error("mock 模式不支持历史导出");
  return invoke<string>("system_history_export", { range, format, dir });
}