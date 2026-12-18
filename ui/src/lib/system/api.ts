/// 系统页按需命令边界：页面只调这一层；DEV（无 Tauri 宿主）下给内存 mock。
import { invoke } from "@tauri-apps/api/core";
import { isMockMode, mockMemoryParts } from "../mock";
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
  const mem = mockMemoryParts();
  const last = Math.max(0, slots - 1);
  /// 历史末点对齐实时 mock 卡：电池 / 压力 / 交换为卡上的固定值，内存取当前 tick 的同一口径。
  const anchor = {
    mem_ratio: mem.memUsed / mem.memTotal,
    swap_used: 1_610_612_736,
    swap_total: 4_294_967_296,
    pressure_pct: 34,
    battery_percent: 86,
  };
  const signal = (i: number) => {
    const phase = i / Math.max(1, slots / 12);
    return {
      mem_ratio: Math.min(0.95, Math.max(0.2, 0.58 + 0.06 * Math.sin(phase / 2 + 0.7))),
      swap_used: Math.max(0, 1_200_000_000 + 300_000_000 * Math.sin(phase / 3)),
      swap_total: 2_147_483_648,
      pressure_pct: Math.max(0, 38 + 14 * Math.sin(phase / 2 + 0.4)),
      battery_percent: Math.max(0, 78 - 6 * Math.sin(phase / 4)),
    };
  };
  const end = signal(last);
  /// 线性收尾到 anchor：末点与实时卡一致，且不在最后一段突然跳变。
  const aligned = (i: number) => {
    const current = signal(i);
    const t = last > 0 ? i / last : 1;
    const at = <K extends keyof typeof anchor>(key: K) => current[key] + (anchor[key] - end[key]) * t;
    return {
      mem_ratio: at("mem_ratio"),
      swap_used: at("swap_used"),
      swap_total: at("swap_total"),
      pressure_pct: at("pressure_pct"),
      battery_percent: at("battery_percent"),
    };
  };
  const points: MetricHistoryPoint[] = [];
  for (let i = 0; i < slots; i++) {
    const phase = i / Math.max(1, slots / 12);
    const cpu = Math.min(0.98, Math.max(0.02, 0.28 + 0.16 * Math.sin(phase) + 0.05 * Math.sin(phase * 3.1)));
    const v = aligned(i);
    const rx = Math.max(0, 2_200_000 + 1_600_000 * Math.sin(phase * 1.7) + 600_000 * Math.sin(phase * 5.3));
    const tx = Math.max(0, 420_000 + 260_000 * Math.sin(phase * 1.3 + 1) + 90_000 * Math.sin(phase * 4.1));
    points.push({
      ts_ms: from + i * bucketMs,
      cpu,
      mem_ratio: v.mem_ratio,
      mem_used: v.mem_ratio * mem.memTotal,
      mem_total: mem.memTotal,
      rx_bps: rx,
      tx_bps: tx,
      disk_read_bps: Math.max(0, 900_000 + 700_000 * Math.sin(phase * 0.9)),
      disk_write_bps: Math.max(0, 320_000 + 280_000 * Math.sin(phase * 1.4 + 2)),
      samples: 1,
      swap_used: v.swap_used,
      swap_total: v.swap_total,
      pressure_pct: v.pressure_pct,
      gpu_usage: Math.max(0, 0.22 + 0.14 * Math.sin(phase * 1.2 + 0.6)),
      gpu_power_w: Math.max(0, 4.2 + 1.8 * Math.sin(phase * 0.8)),
      battery_percent: v.battery_percent,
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
/* ---- M16.4 进程级网络历史（契约 docs/m16/m164-net-history.md） ---- */

/// 与 Rust `NetworkProcessSummary` 一一对应。
export interface NetworkProcessSummary {
  pid: number;
  name: string;
  bundle: string | null;
  rx_bytes: number;
  tx_bytes: number;
  rx_bps: number;
  tx_bps: number;
  last_ts_ms: number;
}

/// 与 Rust `NetworkAppSummary` 一一对应（同名合并）。
export interface NetworkAppSummary {
  name: string;
  rx_bytes: number;
  tx_bytes: number;
  rx_bps: number;
  tx_bps: number;
  process_count: number;
  last_ts_ms: number;
}

/// 与 Rust `NetworkSeriesPoint` 一一对应（选中进程 / 应用的降采样桶）。
export interface NetworkSeriesPoint {
  ts_ms: number;
  rx_bytes: number;
  tx_bytes: number;
  rx_bps: number;
  tx_bps: number;
}

/// 与 Rust `NetworkProcessHistory` 一一对应。
export interface NetworkProcessHistory {
  minutes: number;
  from_ms: number;
  to_ms: number;
  bucket_ms: number;
  processes: NetworkProcessSummary[];
  apps: NetworkAppSummary[];
  series: NetworkSeriesPoint[];
}

/// 浏览器预览的确定性进程网络历史：含同名多 PID（Google Chrome Helper ×2）。
function mockNetworkHistory(
  minutes: number,
  selection: { pid?: number; name?: string } = {},
): NetworkProcessHistory {
  const clamped = Math.min(60, Math.max(1, Math.round(minutes)));
  const span = clamped * 60_000;
  const bucket = Math.max(5_000, Math.ceil(span / 300));
  const slots = Math.max(1, Math.ceil(span / bucket));
  const now = Date.now();
  const from = now - span;
  const seeds = [
    { pid: 4210, name: "Google Chrome", base: 1_800_000, phase: 0.2 },
    { pid: 4211, name: "Google Chrome Helper", base: 900_000, phase: 1.1 },
    { pid: 4212, name: "Google Chrome Helper", base: 600_000, phase: 2.4 },
    { pid: 4300, name: "Safari", base: 420_000, phase: 0.7 },
    { pid: 4400, name: "node", base: 640_000, phase: 1.9 },
    { pid: 4500, name: "Spotify", base: 210_000, phase: 2.8 },
    { pid: 4600, name: "Dropbox", base: 130_000, phase: 3.3 },
    { pid: 4700, name: "com.apple.WebKit.Networking", base: 90_000, phase: 0.4 },
  ];
  const rateAt = (seed: (typeof seeds)[number], slot: number) =>
    Math.max(0, seed.base * (0.55 + 0.45 * Math.sin(slot / 6 + seed.phase)));
  const txAt = (rx: number) => rx * 0.3;
  const bytesFor = (rate: number) => Math.round((rate * bucket) / 1000);
  const lastSlot = slots - 1;
  const processes: NetworkProcessSummary[] = seeds.map((seed) => {
    let rx = 0;
    let tx = 0;
    for (let slot = 0; slot < slots; slot++) {
      const r = rateAt(seed, slot);
      rx += bytesFor(r);
      tx += bytesFor(txAt(r));
    }
    const last = rateAt(seed, lastSlot);
    return {
      pid: seed.pid,
      name: seed.name,
      bundle: null,
      rx_bytes: rx,
      tx_bytes: tx,
      rx_bps: last,
      tx_bps: txAt(last),
      last_ts_ms: now,
    };
  });
  processes.sort((a, b) => b.rx_bps + b.tx_bps - (a.rx_bps + a.tx_bps) || a.pid - b.pid);
  const appMap = new Map<string, NetworkAppSummary>();
  for (const seed of seeds) {
    const proc = processes.find((row) => row.pid === seed.pid)!;
    const entry = appMap.get(seed.name) ?? {
      name: seed.name,
      rx_bytes: 0,
      tx_bytes: 0,
      rx_bps: 0,
      tx_bps: 0,
      process_count: 0,
      last_ts_ms: now,
    };
    entry.rx_bytes += proc.rx_bytes;
    entry.tx_bytes += proc.tx_bytes;
    entry.rx_bps += proc.rx_bps;
    entry.tx_bps += proc.tx_bps;
    entry.process_count += 1;
    appMap.set(seed.name, entry);
  }
  const apps = [...appMap.values()].sort(
    (a, b) => b.rx_bps + b.tx_bps - (a.rx_bps + a.tx_bps) || a.name.localeCompare(b.name),
  );
  const selected = seeds.filter((seed) =>
    selection.pid !== undefined ? seed.pid === selection.pid : selection.name !== undefined && seed.name === selection.name,
  );
  const series: NetworkSeriesPoint[] = [];
  if (selected.length > 0) {
    for (let slot = 0; slot < slots; slot++) {
      let rxBps = 0;
      let txBps = 0;
      for (const seed of selected) {
        const rx = rateAt(seed, slot);
        rxBps += rx;
        txBps += txAt(rx);
      }
      series.push({
        ts_ms: from + slot * bucket,
        rx_bytes: bytesFor(rxBps),
        tx_bytes: bytesFor(txBps),
        rx_bps: rxBps,
        tx_bps: txBps,
      });
    }
  }
  return {
    minutes: clamped,
    from_ms: from,
    to_ms: now,
    bucket_ms: bucket,
    processes,
    apps,
    series,
  };
}

/// 进程级网络历史（SQLite 聚合）：`minutes` 为聚合窗口（1..=60），`pid` 或 `name` 选中后返回
/// 该进程 / 应用的降采样时间序列（pid 优先）。浏览器预览走确定性合成数据。
export async function networkProcessHistory(
  minutes: number,
  selection: { pid?: number; name?: string } = {},
): Promise<NetworkProcessHistory> {
  if (isMockMode) return mockNetworkHistory(minutes, selection);
  return invoke<NetworkProcessHistory>("network_process_history", {
    minutes,
    pid: selection.pid ?? null,
    name: selection.name ?? null,
  });
}
