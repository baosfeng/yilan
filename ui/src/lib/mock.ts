import type { MetricsSnapshot } from "./types";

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
}

const processes: MockProcess[] = PROCESS_NAMES.map((name, i) => ({
  pid: 4200 + i * 137,
  name,
  weight: 0.4 + Math.random() * 2.6,
}));

const CORES = 10;
let todayRx = 3.2e9;
let todayTx = 4.6e8;
let tick = 0;

function wave(period: number, phase: number): number {
  return 0.5 + 0.5 * Math.sin(tick / period + phase);
}

function nextSnapshot(): MetricsSnapshot {
  tick += 1;
  const rx = 1.2e6 + wave(4, 0) * 9.5e6 + Math.random() * 4e5;
  const tx = 2.4e5 + wave(5, 1.7) * 2.2e6 + Math.random() * 1.2e5;
  todayRx += rx;
  todayTx += tx;

  for (const p of processes) {
    p.weight = Math.min(4, Math.max(0.15, p.weight * (0.92 + Math.random() * 0.16)));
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

  return {
    cpu: 0.16 + wave(6, 0.4) * 0.22 + Math.random() * 0.05,
    cpu_per_core: Array.from({ length: CORES }, (_, i) => 0.08 + wave(5, i) * 0.5),
    mem_used: 12.4e9 + Math.random() * 2e8,
    mem_total: 24e9,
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
  };
}

export function startMockMetrics(onTick: (snap: MetricsSnapshot) => void): () => void {
  onTick(nextSnapshot());
  const timer = setInterval(() => onTick(nextSnapshot()), 1000);
  return () => clearInterval(timer);
}
