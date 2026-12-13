/// 与 crates/yilan-core 的 MetricsSnapshot 一一对应（serde 默认字段名）。
export interface MetricsSnapshot {
  cpu: number;
  cpu_per_core: number[];
  mem_used: number;
  mem_total: number;
  process_count: number;
  sampled_at_ms: number;
  /// M1：Rust 侧尚未接入时为 null/undefined，页面按「无数据」渲染。
  network?: NetworkSnapshot | null;
  /// M2：字段见 docs/06-M2契约.md，Rust 侧并行落地；未接入时按「—」渲染。
  gpu?: GpuStats | null;
  disk?: DiskStats | null;
  thermal?: ThermalStats | null;
  battery?: BatteryStats | null;
  memory?: MemoryBreakdown | null;
  load?: LoadAverage | null;
  /// 契约未冻结的补充字段：压力页进程榜。cpu 为 0..1 比值，mem 为字节。
  top_cpu?: ProcessLoad[] | null;
  top_mem?: ProcessLoad[] | null;
}

export interface GpuStats {
  /// 0..=1
  usage: number;
  mem_used: number | null;
  mem_total: number | null;
}

export interface DiskStats {
  /// 字节/秒
  read_bps: number;
  write_bps: number;
  iops: number | null;
  /// 字节
  used: number;
  total: number;
}

export interface ThermalStats {
  cpu_temp_c: number | null;
  gpu_power_w: number | null;
}

export interface BatteryStats {
  percent: number;
  charging: boolean;
  on_ac: boolean;
}

export type PressureLevel = "normal" | "warning" | "critical";

export interface MemoryBreakdown {
  /// 四段均为字节，口径见 docs/06-M2契约.md 第二节。
  wired: number;
  compressed: number;
  app: number;
  cached: number;
  pressure: PressureLevel;
}

export interface LoadAverage {
  one: number;
  five: number;
  fifteen: number;
}

export interface ProcessLoad {
  pid: number;
  name: string;
  /// 0..=1
  cpu?: number | null;
  /// 字节
  mem?: number | null;
}

export interface NetworkSnapshot {
  /// 字节/秒
  rx_rate: number;
  tx_rate: number;
  /// 当日累计字节
  today_rx: number;
  today_tx: number;
  top_processes: ProcessTraffic[];
  wifi: WifiLink | null;
}

export interface ProcessTraffic {
  pid: number;
  name: string;
  rx: number;
  tx: number;
}

export interface WifiLink {
  ssid: string;
  rssi: number;
  channel: number;
  tx_rate_mbps: number;
}
