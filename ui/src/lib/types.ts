/// 与 crates/yilan-core 的 MetricsSnapshot 一一对应（serde 默认字段名）。
export interface MetricsSnapshot {
  cpu: number;
  cpu_per_core: number[];
  mem_used: number;
  mem_total: number;
  process_count: number;
  sampled_at_ms: number;
}
