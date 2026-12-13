import type { MemoryBreakdown, PressureLevel, ProcessLoad, WifiLink } from "../types";

/// 系统页的五个二级详情页。
export type SubView = "cpu" | "gpu" | "memory" | "disk" | "pressure";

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
    { key: "app", label: "应用", color: "var(--green)", bytes: memory.app },
    { key: "wired", label: "联动", color: "var(--blue)", bytes: memory.wired },
    { key: "compressed", label: "压缩", color: "var(--amber)", bytes: memory.compressed },
    { key: "cached", label: "缓存", color: "var(--cyan)", bytes: memory.cached },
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
