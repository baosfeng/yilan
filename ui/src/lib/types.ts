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
