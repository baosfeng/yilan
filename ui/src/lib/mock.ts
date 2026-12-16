import type { MetricsSnapshot, PressureLevel, ProcessLoad } from "./types";

/// 只在 Vite dev 且不在 Tauri 宿主里启用，生产包与真实后端都不会走到这里。
export const isMockMode: boolean =
  import.meta.env.DEV &&
  typeof window !== "undefined" &&
  !(window as unknown as { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__;

const PROCESS_NAMES = [
  "Google Chrome",
  "Visual Studio Code",
  "node",
  "Safari",
  "Docker Desktop",
  "Spotify",
  "Figma",
  "Terminal",
  "Dropbox",
  "com.apple.WebKit.Networking",
  "Arc",
  "Notion",
];

interface MockProcess {
  pid: number;
  name: string;
  /// 占今日总量的相对份额，进程日流量由此推导，保证与今日累计自洽。
  weight: number;
  /// 0..=1，压力页 CPU 榜
  cpu: number;
  /// 字节，压力页内存榜
  mem: number;
}

const processes: MockProcess[] = PROCESS_NAMES.map((name, i) => ({
  pid: 4200 + i * 137,
  name,
  weight: 0.4 + Math.random() * 2.6,
  cpu: 0.01 + Math.random() * 0.28,
  mem: 1.6e8 + Math.random() * 3.4e9,
}));

const CORES = 10;
let todayRx = 3.2e9;
let todayTx = 4.6e8;
let tick = 0;

function wave(period: number, phase: number): number {
  return 0.5 + 0.5 * Math.sin(tick / period + phase);
}

/// 进程榜：模拟后端按各自指标排序后取前 10。
function topBy(metric: "cpu" | "mem"): ProcessLoad[] {
  if (tick < 5) return [];
  return [...processes]
    .sort((a, b) => b[metric] - a[metric])
    .slice(0, 10)
    .map((p) => ({ pid: p.pid, name: p.name, cpu: p.cpu, mem: Math.round(p.mem) }));
}

function nextSnapshot(): MetricsSnapshot {
  tick += 1;
  const rx = 1.2e6 + wave(4, 0) * 9.5e6 + Math.random() * 4e5;
  const tx = 2.4e5 + wave(5, 1.7) * 2.2e6 + Math.random() * 1.2e5;
  todayRx += rx;
  todayTx += tx;

  for (const p of processes) {
    p.weight = Math.min(4, Math.max(0.15, p.weight * (0.92 + Math.random() * 0.16)));
    p.cpu = Math.min(0.92, Math.max(0.002, p.cpu * (0.86 + Math.random() * 0.3)));
    p.mem = Math.min(9e9, Math.max(6e7, p.mem * (0.94 + Math.random() * 0.12)));
  }
  const totalWeight = processes.reduce((sum, p) => sum + p.weight, 0);
  /// 前几秒模拟「采集未就绪」，用于验证进程 Top 空态文案。
  const top_processes = tick < 5 ? [] : [...processes]
    .sort((a, b) => b.weight - a.weight)
    .slice(0, 10)
    .map((p) => ({
      pid: p.pid,
      name: p.name,
      rx: Math.round((todayRx * p.weight) / totalWeight),
      tx: Math.round((todayTx * p.weight) / totalWeight),
    }));

  const pressure: PressureLevel = tick % 40 < 34 ? "normal" : "warning";
  /// 四段之和即「已用内存」，三者互相自洽（与契约 host_statistics64 口径一致）。
  const appMem = 6.4e9 + wave(6, 0.4) * 1.1e9;
  const wiredMem = 2.7e9;
  const compressedMem = 0.9e9 + wave(11, 1.4) * 2e8;
  const cachedMem = 2.2e9;
  const memUsed = appMem + wiredMem + compressedMem + cachedMem;

  return {
    cpu: 0.16 + wave(6, 0.4) * 0.22 + Math.random() * 0.05,
    cpu_per_core: Array.from({ length: CORES }, (_, i) => 0.08 + wave(5, i) * 0.5),
    mem_used: memUsed,
    mem_total: 16e9,
    process_count: 486,
    sampled_at_ms: Date.now(),
    network: {
      rx_rate: rx,
      tx_rate: tx,
      today_rx: Math.round(todayRx),
      today_tx: Math.round(todayTx),
      top_processes,
      wifi: {
        /// 模拟 macOS 27 无位置权限时的真实返回，验证「已连接」兜底。
        ssid: "<redacted>",
        rssi: -54 + Math.round(Math.random() * 6) - 3,
        channel: 149,
        tx_rate_mbps: 866.7,
      },
    },
    gpu: {
      usage: 0.08 + wave(9, 0.9) * 0.42 + Math.random() * 0.04,
      mem_used: 2.2e9 + wave(9, 0.9) * 2.6e9,
      mem_total: 16e9,
    },
    disk: {
      read_bps: 3.2e6 + wave(7, 0.3) * 1.8e7 + Math.random() * 1e6,
      write_bps: 1.1e6 + wave(6, 2.1) * 6.2e6 + Math.random() * 4e5,
      iops: 120 + wave(7, 0.3) * 340 + Math.random() * 40,
      used: 402e9,
      total: 1e12,
    },
    thermal: {
      cpu_temp_c: 44 + wave(8, 0.5) * 12,
      gpu_power_w: 1.2 + wave(9, 0.9) * 2.4,
    },
    battery: { percent: 86, charging: false, on_ac: true },
    battery_health: {
      design_capacity_mah: 6075,
      max_capacity_mah: 5640,
      cycle_count: 89,
      health_percent: 92.8,
      voltage_mv: 12716,
      amperage_ma: -812,
      power_w: -10.3,
      time_remaining_min: 312,
    },
    sensors: {
      sampled_at_ms: Date.now(),
      sensors: [
        { key: "PMU tdie0", name: "PMU tdie0", category: "cpu", kind: "temperature", value: 49.4 + wave(8, 0.5) * 6 },
        { key: "PMU tdie1", name: "PMU tdie1", category: "cpu", kind: "temperature", value: 50.2 + wave(8, 0.7) * 6 },
        { key: "PMU tdie2", name: "PMU tdie2", category: "cpu", kind: "temperature", value: 48.8 + wave(8, 0.9) * 5 },
        { key: "PMU TP0s", name: "PMU TP0s", category: "cpu", kind: "temperature", value: 50.1 + wave(7, 0.3) * 5 },
        { key: "gas gauge battery", name: "gas gauge battery", category: "battery", kind: "temperature", value: 30.4 },
        { key: "NAND CH0 temp", name: "NAND CH0 temp", category: "storage", kind: "temperature", value: 42.1 },
        { key: "PMU vbuck7", name: "PMU vbuck7", category: "other", kind: "voltage", value: 16.21 },
        { key: "PMU vldo4", name: "PMU vldo4", category: "other", kind: "voltage", value: 3.3 },
        { key: "PMU ibuck8", name: "PMU ibuck8", category: "other", kind: "current", value: null },
      ],
      fans: [
        { index: 0, rpm: 2334, min_rpm: 1200, max_rpm: 5779 },
        { index: 1, rpm: 2506, min_rpm: 1200, max_rpm: 6241 },
      ],
    },
    volumes: [
      { name: "Macintosh HD", mount_point: "/", fs_type: "apfs", used: 13756903424, total: 994662584320 },
      { name: "Macintosh HD - Data", mount_point: "/System/Volumes/Data", fs_type: "apfs", used: 508037591040, total: 994662584320 },
    ],
    memory: {
      wired: wiredMem,
      compressed: compressedMem,
      app: appMem,
      cached: cachedMem,
      pressure,
    },
    load: {
      one: 1.1 + wave(6, 0.4) * 2.2,
      five: 1.4 + wave(9, 0.2) * 1.1,
      fifteen: 1.2 + wave(13, 0.6) * 0.9,
    },
    top_cpu: topBy("cpu"),
    top_mem: topBy("mem"),
  };
}

export function startMockMetrics(onTick: (snap: MetricsSnapshot) => void): () => void {
  onTick(nextSnapshot());
  const timer = setInterval(() => onTick(nextSnapshot()), 1000);
  return () => clearInterval(timer);
}
