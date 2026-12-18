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
  /// M13.6：电池健康（设计容量 / 循环 / 健康度 / 电压电流）；无电池为 null。
  battery_health?: BatteryHealth | null;
  /// M13.6：逐路传感器与风扇；探针不可用（私有 API 缺失）为 null。
  sensors?: SensorSnapshot | null;
  /// M13.6：分区级容量（每个用户可见卷一行）。
  volumes?: VolumeStats[] | null;
  /// 契约未冻结的补充字段：压力页进程榜。cpu 为 0..1 比值，mem 为字节。
  top_cpu?: ProcessLoad[] | null;
  top_mem?: ProcessLoad[] | null;
}

export interface GpuStats {
  /// 0..=1
  usage: number;
  mem_used: number | null;
  mem_total: number | null;
  /// M16.4：当前平均频率（MHz）；IOReport 不可得时 null / 缺省
  freq_mhz?: number | null;
  /// M16.4：GPU 温度（℃）；SMC 不可得时 null / 缺省
  temp_c?: number | null;
}

export interface DiskStats {
  /// 字节/秒
  read_bps: number;
  write_bps: number;
  iops: number | null;
  /// 字节
  used: number;
  total: number;
  /// M16.4：忙时百分比 0..=100；IOKit 计时不可得时 null / 缺省
  busy_percent?: number | null;
}

export interface ThermalStats {
  cpu_temp_c: number | null;
  gpu_power_w: number | null;
}

/// M16.4：充放电状态（后端归一化，旧 payload 缺省时前端按字段回退）。
export type BatteryState = "charging" | "discharging" | "full";

export interface BatteryStats {
  percent: number;
  charging: boolean;
  on_ac: boolean;
  /// 充电剩余时间（分钟）；仅充电时有效，不可得 / 不适用缺省或 null
  time_to_full_min?: number | null;
  /// 充放电状态；后端下发，旧 payload 可缺省
  state?: BatteryState;
}

export type PressureLevel = "normal" | "warning" | "critical";

export interface MemoryBreakdown {
  /// 四段均为字节，口径见 docs/06-M2契约.md 第二节。
  wired: number;
  compressed: number;
  app: number;
  cached: number;
  pressure: PressureLevel;
  /// vm.swapusage 的 used / total（字节）；旧 payload 或读不到时缺省 / null（显示「—」）
  swap_used_bytes?: number | null;
  swap_total_bytes?: number | null;
  /// 内存压力百分比 0..=100（Activity Monitor 同源：100 - kern.memorystatus_level）
  pressure_percent?: number | null;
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
/* ---- M13.6 传感器 / 风扇 / 电池健康 / 分区容量 ---- */

export type SensorKind = "temperature" | "voltage" | "current" | "power";

export type SensorCategory = "cpu" | "gpu" | "battery" | "storage" | "other";

export interface SensorReading {
  /// 唯一键：同名传感器加 #2、#3
  key: string;
  /// 平台原始名称（PMU tdie3 / gas gauge battery / NAND CH0 temp）
  name: string;
  category: SensorCategory;
  kind: SensorKind;
  /// 已校验读数；越界或未标定为 null（UI 显示「—」）
  value: number | null;
}

export interface FanReading {
  index: number;
  rpm: number | null;
  min_rpm: number | null;
  max_rpm: number | null;
}

export interface SensorSnapshot {
  sampled_at_ms: number;
  sensors: SensorReading[];
  fans: FanReading[];
}

export interface BatteryHealth {
  design_capacity_mah: number | null;
  max_capacity_mah: number | null;
  cycle_count: number | null;
  health_percent: number | null;
  voltage_mv: number | null;
  amperage_ma: number | null;
  power_w: number | null;
  time_remaining_min: number | null;
}

export interface VolumeStats {
  name: string;
  mount_point: string;
  fs_type: string;
  /// 字节
  used: number;
  /// 字节
  total: number;
}

export type SmartStatus = "verified" | "failing" | "unsupported" | "unknown";

export interface DiskSmart {
  status: SmartStatus;
  /// 被查询的整盘设备名（disk3）
  device: string;
}

/* ---- M13.7 进程树 / 单进程详情 ---- */

export interface ProcessTreeNode {
  pid: number;
  ppid: number;
  name: string;
  /// 0..=1
  cpu: number | null;
  /// 字节
  mem: number | null;
  /// M16.4：进程启动以来累计磁盘读字节；无权限 / 缺省为 null
  disk_read_bytes?: number | null;
  /// M16.4：进程启动以来累计磁盘写字节；无权限 / 缺省为 null
  disk_write_bytes?: number | null;
  /// M16.4：累计 GPU 执行时间（纳秒）；无 GPU 使用 / 缺省为 null
  gpu_time_ns?: number | null;
  /// M16.4：采样窗口内 GPU 时间占比 0..=1；无基线 / 缺省为 null
  gpu_ratio?: number | null;
  children: ProcessTreeNode[];
}

export interface ProcessDetail {
  pid: number;
  ppid: number;
  name: string;
  cpu: number | null;
  mem: number | null;
  threads: number | null;
  open_files: number | null;
  /// 启动时刻（Unix 毫秒）
  start_ms: number | null;
  exe: string | null;
  cmd: string | null;
  /// M16.4：累计磁盘读 / 写字节（proc_pid_rusage）；无权限 / 缺省为 null
  disk_read_bytes?: number | null;
  disk_write_bytes?: number | null;
  /// M16.4：累计 GPU 执行时间（纳秒）与 250ms 窗口 GPU 时间占比；缺省为 null
  gpu_time_ns?: number | null;
  gpu_ratio?: number | null;
}
