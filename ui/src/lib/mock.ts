import type { MetricsSnapshot, PressureLevel, ProcessLoad } from "./types";
import { combinePlan, transformPlan, type CombineLayout } from "./snip/outputTools";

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

/// mock 内存四段（与历史种子共用）：mockHistory 的最后一点直接取这里，图例与实时卡同口径。
export function mockMemoryParts() {
  /// 四段之和即「已用内存」，四者互相自洽（与契约 host_statistics64 口径一致）。
  /// 周期放慢到百 tick 级：历史末点取加载时的同一口径，慢变才不会在加载后立刻与图例分叉。
  const appMem = 6.4e9 + wave(600, 0.4) * 1.1e9;
  const wiredMem = 2.7e9;
  const compressedMem = 0.9e9 + wave(1100, 1.4) * 2e8;
  const cachedMem = 2.2e9;
  return { appMem, wiredMem, compressedMem, cachedMem, memUsed: appMem + wiredMem + compressedMem + cachedMem, memTotal: 16e9 };
}

/// M16.4 传感器历史白名单对应的 mock 当前值（与 nextSnapshot 的公式同源）；
/// `mockSensorHistory` 的末点对齐它，保证图例行与历史图例同口径。
export function mockSensorHistoryAnchors(): Record<string, number> {
  return {
    "PMU TP0s": 50.1 + wave(7, 0.3) * 5,
    "PMU tdie0": 49.4 + wave(8, 0.5) * 6,
    "NAND CH0 temp": 42.1,
    "fan.0.rpm": 2334,
    "fan.1.rpm": 2506,
  };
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
  const { appMem, wiredMem, compressedMem, cachedMem, memUsed, memTotal } = mockMemoryParts();

  return {
    cpu: 0.16 + wave(6, 0.4) * 0.22 + Math.random() * 0.05,
    cpu_per_core: Array.from({ length: CORES }, (_, i) => 0.08 + wave(5, i) * 0.5),
    mem_used: memUsed,
    mem_total: memTotal,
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
      freq_mhz: Math.round(486 + wave(9, 0.9) * 420),
      temp_c: 52 + wave(8, 0.5) * 10,
    },
    disk: {
      read_bps: 3.2e6 + wave(7, 0.3) * 1.8e7 + Math.random() * 1e6,
      write_bps: 1.1e6 + wave(6, 2.1) * 6.2e6 + Math.random() * 4e5,
      iops: 120 + wave(7, 0.3) * 340 + Math.random() * 40,
      used: 402e9,
      total: 1e12,
      busy_percent: 18 + wave(7, 0.3) * 22,
    },
    thermal: {
      cpu_temp_c: 44 + wave(8, 0.5) * 12,
      gpu_power_w: 1.2 + wave(9, 0.9) * 2.4,
    },
    battery: { percent: 86, charging: false, on_ac: false, time_to_full_min: null, state: "discharging" },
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
      swap_used_bytes: 1_610_612_736,
      swap_total_bytes: 4_294_967_296,
      pressure_percent: 34,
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

// ---- M11.5 / M14.3 截图历史与贴图 mock（仅纯浏览器预览；不含真实屏幕数据） ----

export type MockHistoryEntry = {
  id: string;
  createdAt: number;
  width: number;
  height: number;
  pixelWidth: number;
  pixelHeight: number;
  originalPath: string;
  outputPath: string;
  thumbnailPath: string;
  sidecarPath: string;
  selection: { x: number; y: number; w: number; h: number };
  crop: { x: number; y: number; w: number; h: number };
  scale: number;
  displayId: number;
  mode: string;
  format: string;
  preset: string;
  annotationCount: number;
  exists: boolean;
  originalExists: boolean;
  sidecarExists: boolean;
  thumb: string | null;
};

export type MockPin = {
  id: number;
  x: number;
  y: number;
  w: number;
  h: number;
  scale: number;
  alpha: number;
  group: string | null;
  clickThrough: boolean;
  rotated: number;
  hidden: boolean;
};

/// 合成缩略图（内联 SVG，不读磁盘、不含真实屏幕）。
function mockThumb(top: string, bottom: string, accent: string): string {
  const svg = [
    '<svg xmlns="http://www.w3.org/2000/svg" width="160" height="100" viewBox="0 0 160 100">',
    `<defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="${top}"/><stop offset="1" stop-color="${bottom}"/></linearGradient></defs>`,
    '<rect width="160" height="100" fill="url(#g)"/>',
    `<rect x="12" y="14" width="82" height="10" rx="3" fill="${accent}" opacity="0.85"/>`,
    '<rect x="12" y="32" width="118" height="6" rx="3" fill="#ffffff" opacity="0.55"/>',
    '<rect x="12" y="44" width="98" height="6" rx="3" fill="#ffffff" opacity="0.35"/>',
    '<rect x="12" y="62" width="44" height="22" rx="5" fill="#ffffff" opacity="0.22"/>',
    '</svg>',
  ].join("");
  return `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
}

const NOW = Date.now();
let mockSerial = 1;
let mockHistory: MockHistoryEntry[] = [
  { id: "mock-6", createdAt: NOW - 42_000, width: 640, height: 400, pixelWidth: 1280, pixelHeight: 800, originalPath: "originals/mock-6.png", outputPath: "/Users/mock/Pictures/NetworkMonitor Snips/Snipaste_2026-12-17_02-14-33.png", thumbnailPath: "thumbs/mock-6.png", sidecarPath: "annotations/mock-6.json", selection: { x: 120, y: 80, w: 640, h: 400 }, crop: { x: 120, y: 80, w: 640, h: 400 }, scale: 2, displayId: 1, mode: "region", format: "png", preset: "card", annotationCount: 3, exists: true, originalExists: true, sidecarExists: true, thumb: mockThumb("#1e3a8a", "#0ea5e9", "#fbbf24") },
  { id: "mock-5", createdAt: NOW - 7 * 60_000, width: 800, height: 480, pixelWidth: 1600, pixelHeight: 960, originalPath: "originals/mock-5.png", outputPath: "/Users/mock/Pictures/NetworkMonitor Snips/Snipaste_2026-12-17_02-08_12.png", thumbnailPath: "thumbs/mock-5.png", sidecarPath: "annotations/mock-5.json", selection: { x: 0, y: 0, w: 800, h: 480 }, crop: { x: 0, y: 0, w: 800, h: 480 }, scale: 2, displayId: 1, mode: "window", format: "png", preset: "none", annotationCount: 1, exists: true, originalExists: true, sidecarExists: true, thumb: mockThumb("#064e3b", "#10b981", "#f472b6") },
  { id: "mock-4", createdAt: NOW - 3 * 3600_000, width: 520, height: 300, pixelWidth: 1040, pixelHeight: 600, originalPath: "originals/mock-4.png", outputPath: "/Users/mock/Pictures/NetworkMonitor Snips/Snipaste_2026-12-16_23-14-02.png", thumbnailPath: "thumbs/mock-4.png", sidecarPath: "annotations/mock-4.json", selection: { x: 40, y: 60, w: 520, h: 300 }, crop: { x: 40, y: 60, w: 520, h: 300 }, scale: 2, displayId: 1, mode: "region", format: "png", preset: "shadow", annotationCount: 2, exists: true, originalExists: true, sidecarExists: true, thumb: mockThumb("#4c1d95", "#8b5cf6", "#34d399") },
  { id: "mock-3", createdAt: NOW - 26 * 3600_000, width: 390, height: 844, pixelWidth: 780, pixelHeight: 1688, originalPath: "originals/mock-3.png", outputPath: "/Users/mock/Pictures/NetworkMonitor Snips/Snipaste_2026-12-16_01-20-45.png", thumbnailPath: "thumbs/mock-3.png", sidecarPath: "annotations/mock-3.json", selection: { x: 500, y: 40, w: 390, h: 844 }, crop: { x: 500, y: 40, w: 390, h: 844 }, scale: 2, displayId: 1, mode: "scroll", format: "png", preset: "padding", annotationCount: 0, exists: true, originalExists: true, sidecarExists: true, thumb: mockThumb("#7c2d12", "#f59e0b", "#60a5fa") },
  { id: "mock-2", createdAt: NOW - 2 * 86400_000, width: 1024, height: 640, pixelWidth: 2048, pixelHeight: 1280, originalPath: "originals/mock-2.png", outputPath: "/Users/mock/Pictures/NetworkMonitor Snips/Snipaste_2026-12-15_18-02-11.png", thumbnailPath: "thumbs/mock-2.png", sidecarPath: "annotations/mock-2.json", selection: { x: 0, y: 0, w: 1024, h: 640 }, crop: { x: 0, y: 0, w: 1024, h: 640 }, scale: 2, displayId: 1, mode: "fullScreen", format: "png", preset: "rounded", annotationCount: 4, exists: true, originalExists: true, sidecarExists: true, thumb: mockThumb("#0f172a", "#334155", "#ef4444") },
  { id: "mock-1", createdAt: NOW - 5 * 86400_000, width: 300, height: 200, pixelWidth: 600, pixelHeight: 400, originalPath: "originals/mock-1.png", outputPath: "/tmp/已移走的旧截图.png", thumbnailPath: "thumbs/mock-1.png", sidecarPath: "annotations/mock-1.json", selection: { x: 10, y: 10, w: 300, h: 200 }, crop: { x: 10, y: 10, w: 300, h: 200 }, scale: 2, displayId: 1, mode: "region", format: "png", preset: "none", annotationCount: 0, exists: false, originalExists: true, sidecarExists: false, thumb: mockThumb("#374151", "#9ca3af", "#e5e7eb") },
];

let mockPinsState: MockPin[] = [
  { id: 1, x: 220, y: 180, w: 320, h: 200, scale: 2, alpha: 1, group: "参考图", clickThrough: false, rotated: 0, hidden: false },
  { id: 2, x: 640, y: 260, w: 240, h: 150, scale: 2, alpha: 0.85, group: null, clickThrough: true, rotated: 0, hidden: false },
  { id: 3, x: 980, y: 140, w: 180, h: 120, scale: 2, alpha: 1, group: null, clickThrough: false, rotated: 90, hidden: true },
];

function derivedEntry(id: string, thumb: string | null, w: number, h: number, mode: string): MockHistoryEntry {
  return {
    id,
    createdAt: Date.now(),
    width: w,
    height: h,
    pixelWidth: w,
    pixelHeight: h,
    originalPath: `originals/${id}.png`,
    outputPath: `/Users/mock/Pictures/NetworkMonitor Snips/Snipaste_${id}.png`,
    thumbnailPath: `thumbs/${id}.png`,
    sidecarPath: `annotations/${id}.json`,
    selection: { x: 0, y: 0, w, h },
    crop: { x: 0, y: 0, w, h },
    scale: 1,
    displayId: 1,
    mode,
    format: "png",
    preset: "none",
    annotationCount: 0,
    exists: true,
    originalExists: true,
    sidecarExists: true,
    thumb,
  };
}

export const mockSnip = {
  list() {
    const entries = mockHistory.map((entry) => ({ ...entry }));
    return { entries, total: entries.length, limit: 20, dir: "/mock/yilan/snips" };
  },
  remove(id: string): boolean {
    const before = mockHistory.length;
    mockHistory = mockHistory.filter((entry) => entry.id !== id);
    return mockHistory.length !== before;
  },
  removeAll(): boolean {
    const had = mockHistory.length > 0;
    mockHistory = [];
    return had;
  },
  copy(): boolean {
    return true;
  },
  reveal(id: string): boolean {
    return mockHistory.some((entry) => entry.id === id && entry.exists);
  },
  reopen(id: string) {
    const entry = mockHistory.find((item) => item.id === id);
    if (!entry) throw new Error("历史条目不存在");
    return { sessionId: `mock-history-${id}`, id, width: entry.width, height: entry.height, scale: entry.scale };
  },
  combine(ids: string[], layout: string, gap?: number | null, background?: string | null) {
    void background;
    if (ids.length < 2) throw new Error("至少选择两张截图进行合并");
    if (ids.length > 12) throw new Error("一次最多合并 12 张截图");
    if (new Set(ids).size !== ids.length) throw new Error("不能重复选择同一张截图");
    if (layout !== "vertical" && layout !== "horizontal" && layout !== "grid2") {
      throw new Error(`未知合并布局：${layout}`);
    }
    const sources = ids.map((id) => {
      const entry = mockHistory.find((item) => item.id === id);
      if (!entry) throw new Error(`历史条目不存在：${id}`);
      if (!entry.originalExists) throw new Error(`原图缺失，无法合并：${id}`);
      return entry;
    });
    const plan = combinePlan(
      sources.map((entry) => ({
        w: Math.max(1, Math.round(entry.width * entry.scale)),
        h: Math.max(1, Math.round(entry.height * entry.scale)),
      })),
      layout as CombineLayout,
      Math.min(200, Math.max(0, Math.round(gap ?? 16))),
    );
    if (!plan.ok) throw new Error(plan.error);
    const id = `mock-combine-${mockSerial++}`;
    const w = plan.value.width;
    const h = plan.value.height;
    const entry = derivedEntry(id, mockThumb("#1e293b", "#0ea5e9", "#fbbf24"), w, h, "combine");
    mockHistory = [entry, ...mockHistory];
    return { historyId: id, path: entry.outputPath, pixelW: w, pixelH: h, bytes: w * h, scale: 1, mode: "combine" };
  },
  transform(id: string, rotate?: number | null, scalePercent?: number | null) {
    const entry = mockHistory.find((item) => item.id === id);
    if (!entry) throw new Error(`历史条目不存在：${id}`);
    if (!entry.originalExists) throw new Error(`原图缺失，无法变换：${id}`);
    const deg = rotate ?? 0;
    const pct = scalePercent ?? 100;
    if (deg % 90 !== 0) throw new Error("旋转角度仅支持 90° 的整数倍");
    const normalized = ((deg % 360) + 360) % 360;
    if (normalized === 0 && pct === 100) throw new Error("未指定旋转或缩放");
    const plan = transformPlan(
      Math.max(1, Math.round(entry.width * entry.scale)),
      Math.max(1, Math.round(entry.height * entry.scale)),
      normalized,
      pct,
    );
    if (!plan.ok) throw new Error(plan.error);
    const nextId = `mock-transform-${mockSerial++}`;
    const w = plan.value.width;
    const h = plan.value.height;
    const next = derivedEntry(nextId, entry.thumb, w, h, "transform");
    mockHistory = [next, ...mockHistory];
    return { historyId: nextId, path: next.outputPath, pixelW: w, pixelH: h, bytes: w * h, scale: 1, mode: "transform" };
  },
  pins(): MockPin[] {
    return mockPinsState.map((pin) => ({ ...pin }));
  },
  pinAction(id: number, action: string): boolean {
    const pin = mockPinsState.find((item) => item.id === id);
    if (!pin) return false;
    if (action === "close" || action === "destroy") {
      mockPinsState = mockPinsState.filter((item) => item.id !== id);
      return true;
    }
    if (action === "focus" || action === "normal") {
      pin.hidden = false;
      return true;
    }
    if (action === "clickThrough") {
      pin.clickThrough = !pin.clickThrough;
      return true;
    }
    if (action === "hideAll") {
      mockPinsState.forEach((item) => (item.hidden = true));
      return true;
    }
    return true;
  },
  pinRestore(): boolean {
    mockPinsState.forEach((item) => (item.hidden = false));
    return true;
  },
};
