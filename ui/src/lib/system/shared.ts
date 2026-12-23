import type {
  FanReading,
  MemoryBreakdown,
  PressureLevel,
  ProcessLoad,
  ProcessTreeNode,
  SensorCategory,
  SensorKind,
  SensorReading,
  SmartStatus,
  WifiLink,
} from "../types";
import { procMatches } from "./processMeta.ts";

/// 系统页的二级详情页（M21 增加 process-tree / history-export / process-detail）。
export type SubView =
  | "cpu"
  | "gpu"
  | "memory"
  | "disk"
  | "pressure"
  | "sensors"
  | "process-tree"
  | "history-export"
  | "process-detail";

export const SUB_VIEWS: readonly SubView[] = [
  "cpu",
  "gpu",
  "memory",
  "disk",
  "pressure",
  "sensors",
  "process-tree",
  "history-export",
  "process-detail",
];

/// 路由 detail → 系统二级页；未知 detail 一律回总览（不渲染半空白）。
export function isSubView(value: string | null | undefined): value is SubView {
  return typeof value === "string" && (SUB_VIEWS as readonly string[]).includes(value);
}

/// 历史点上限：48 点 ≈ 48s，与网络页 sparkline 同口径。
const HISTORY_LIMIT = 48;

export function pushHistory(values: number[], value: number): number[] {
  const next = [...values, value];
  return next.length > HISTORY_LIMIT ? next.slice(-HISTORY_LIMIT) : next;
}

export function clamp01(value: number): number {
  if (!Number.isFinite(value)) return 0;
  return Math.min(1, Math.max(0, value));
}

/// 内存四段的固定展示顺序与配色（与 macOS 活动监视器口径一致）。
export interface MemorySegment {
  key: string;
  label: string;
  color: string;
  bytes: number;
  share: number;
}

/// 四段总量为 0 或整块缺失时返回 null，由 UI 显示「—」，不塞假 0。
/// 传 scaleTo（物理内存）时按物理内存归一化：条上未占满的部分就是可用内存，
/// 各段 share 也是相对物理内存，与首屏内存占比同口径。
export function memorySegments(
  memory: MemoryBreakdown | null | undefined,
  scaleTo?: number | null,
): MemorySegment[] | null {
  if (!memory) return null;
  const breakdown = memory.app + memory.wired + memory.compressed + memory.cached;
  if (breakdown <= 0) return null;
  const total = scaleTo && scaleTo > breakdown ? scaleTo : breakdown;
  const items = [
    { key: "app", label: "应用", color: "var(--success-fill)", bytes: memory.app },
    { key: "wired", label: "联动", color: "var(--accent)", bytes: memory.wired },
    { key: "compressed", label: "压缩", color: "var(--warning-fill)", bytes: memory.compressed },
    { key: "cached", label: "缓存", color: "var(--teal-fill)", bytes: memory.cached },
  ];
  return items.map((item) => ({ ...item, share: item.bytes / total }));
}

export interface PressureBadge {
  text: string;
  tone: "green" | "amber" | "red" | "neutral";
}

/// 压力等级缺省一律「—」，不按 normal 兜底（未采集 ≠ 正常）。
export function pressureBadge(level: PressureLevel | null | undefined): PressureBadge {
  switch (level) {
    case "normal":
      return { text: "正常", tone: "green" };
    case "warning":
      return { text: "偏高", tone: "amber" };
    case "critical":
      return { text: "紧张", tone: "red" };
    default:
      return { text: "—", tone: "neutral" };
  }
}

export type RankMetric = "cpu" | "mem";

/// 进程榜：按所选指标降序取前 limit，后端未排序也能正确展示。
export function rankProcesses(
  list: ProcessLoad[] | null | undefined,
  metric: RankMetric,
  limit = 10,
): ProcessLoad[] {
  if (!list || list.length === 0) return [];
  return [...list]
    .filter((item) => {
      const value = item[metric];
      return typeof value === "number" && Number.isFinite(value) && value > 0;
    })
    .sort((a, b) => (b[metric] ?? 0) - (a[metric] ?? 0))
    .slice(0, limit);
}

/// macOS 27 无位置权限时系统返回字面量 <redacted>，属真实值；对用户统一显示「已连接」。
const REDACTED_SSID = "<redacted>";

export function displaySsid(link: WifiLink | null | undefined): string {
  if (!link) return "—";
  const name = link.ssid.trim();
  return name === "" || name === REDACTED_SSID ? "已连接" : name;
}

/// 状态带 Wi-Fi 文案：名称 + RSSI；无链路时「—」。
export function wifiLabel(link: WifiLink | null | undefined): string {
  if (!link) return "—";
  return `${displaySsid(link)} ${link.rssi} dBm`;
}
/* ---- M13.6 传感器 ---- */

/// 单位由 kind 唯一决定（与 Rust 侧 SensorKind::unit 同口径）。
export const SENSOR_UNIT: Record<SensorKind, string> = {
  temperature: "°C",
  voltage: "V",
  current: "A",
  power: "W",
};

export const SENSOR_CATEGORY_LABEL: Record<SensorCategory, string> = {
  cpu: "CPU",
  gpu: "GPU",
  battery: "电池",
  storage: "SSD",
  other: "主板 / 电源轨",
};

/// 读数文案：温度取整、其余两位小数；没有值一律「—」。
export function sensorValueText(sensor: SensorReading): string {
  if (sensor.value === null || sensor.value === undefined) return "—";
  if (sensor.kind === "temperature") return `${Math.round(sensor.value)}${SENSOR_UNIT[sensor.kind]}`;
  return `${sensor.value.toFixed(2)}${SENSOR_UNIT[sensor.kind]}`;
}

export interface SensorGroupView {
  category: SensorCategory;
  label: string;
  sensors: SensorReading[];
  /// 有读数的路数（其余是「—」）
  available: number;
}

/// 按分类分组（顺序固定），组内按名称；不丢任何一路，没读数的也列出来。
export function groupSensors(list: SensorReading[] | null | undefined): SensorGroupView[] {
  const order: SensorCategory[] = ["cpu", "gpu", "battery", "storage", "other"];
  const groups = new Map<SensorCategory, SensorReading[]>();
  for (const sensor of list ?? []) {
    const bucket = groups.get(sensor.category) ?? [];
    bucket.push(sensor);
    groups.set(sensor.category, bucket);
  }
  return order
    .filter((category) => (groups.get(category)?.length ?? 0) > 0)
    .map((category) => {
      const sensors = [...(groups.get(category) ?? [])].sort((a, b) =>
        a.name.localeCompare(b.name, "zh-CN"),
      );
      const available = sensors.filter((sensor) => sensor.value !== null && sensor.value !== undefined).length;
      return { category, label: SENSOR_CATEGORY_LABEL[category], sensors, available };
    });
}

/// 风扇文案：无风扇 / 平台不暴露 / 有转速三种。
export function fanSummary(fans: FanReading[] | null | undefined): string {
  if (!fans || fans.length === 0) return "—";
  const running = fans.filter((fan) => fan.rpm !== null && fan.rpm !== undefined);
  if (running.length === 0) return "—";
  return running.map((fan) => `${Math.round(fan.rpm ?? 0)} RPM`).join(" · ");
}

/* ---- M13.6 电池 / 磁盘 ---- */

/// 健康度：一位小数 + %；缺值「—」。
export function formatHealth(percent: number | null | undefined): string {
  if (percent === null || percent === undefined) return "—";
  return `${percent.toFixed(1)}%`;
}

export function smartLabel(status: SmartStatus | null | undefined): {
  text: string;
  tone: "green" | "amber" | "red" | "neutral";
} {
  switch (status) {
    case "verified":
      return { text: "Verified", tone: "green" };
    case "failing":
      return { text: "Failing", tone: "red" };
    case "unsupported":
      return { text: "不支持", tone: "neutral" };
    default:
      return { text: "—", tone: "neutral" };
  }
}

/// 进程启动时刻：当年只显示月-日 时:分。
export function formatStartTime(ms: number | null | undefined): string {
  if (!ms || ms <= 0) return "—";
  const date = new Date(ms);
  const pad = (value: number) => String(value).padStart(2, "0");
  const stamp = `${pad(date.getMonth() + 1)}-${pad(date.getDate())} ${pad(date.getHours())}:${pad(date.getMinutes())}`;
  return date.getFullYear() === new Date().getFullYear() ? stamp : `${date.getFullYear()}-${stamp}`;
}

/* ---- M13.7 进程树 ---- */

export interface FlatTreeNode {
  node: ProcessTreeNode;
  depth: number;
  hasChildren: boolean;
}

/// 树 → 可见平表：只展开 `expanded` 里的 pid；搜索时整棵保留命中的分支。
export function flattenTree(
  nodes: ProcessTreeNode[],
  expanded: Set<number>,
  query = "",
): FlatTreeNode[] {
  const out: FlatTreeNode[] = [];
  const keyword = query.trim().toLowerCase();

  function keep(node: ProcessTreeNode): boolean {
    if (!keyword) return true;
    // 中文名 / 英文名 / 别名 / PID 命中（CONTRACT §2）；父节点命中则整支保留。
    if (procMatches(node.name, node.pid, keyword)) return true;
    return node.children.some(keep);
  }

  function walk(list: ProcessTreeNode[], depth: number) {
    for (const node of list) {
      if (!keep(node)) continue;
      const hasChildren = node.children.length > 0;
      out.push({ node, depth, hasChildren });
      // 搜索时自动展开命中分支；否则按用户展开状态
      if (hasChildren && (keyword ? true : expanded.has(node.pid))) {
        walk(node.children, depth + 1);
      }
    }
  }

  walk(nodes, 0);
  return out;
}
