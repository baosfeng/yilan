# M16.3 · 历史序列扩容 + 导出 / 保留期契约

> 来源：`docs/research/06-M16-监控深挖.md` §S14 / §S13 剩余部分。分支 `m16/sys-history`，基线 `c1753cd`。
> 本次范围：store v9→v10 历史列扩容、读取 / UI 曲线、`system_history_export`、`systemMonitor.historyRetentionDays`。

## 1. Schema v9→v10（`crates/yilan-store/src/history.rs` + `lib.rs::migrate`）

`system_metric_samples` 追加全部可空列（旧行保持 NULL，曲线断线），不改旧列、不改主键：

| 列名 | 类型 / 单位 | 来源 snapshot | 缺失（NULL）口径 |
|---|---|---|---|
| `swap_used` | INTEGER，字节 | `memory.swap_used_bytes` | 读不到 / 无 swap |
| `swap_total` | INTEGER，字节 | `memory.swap_total_bytes` | 读不到 / 无 swap |
| `pressure_pct` | REAL，0..=100 | `memory.pressure_percent` | 读不到 |
| `gpu_usage` | REAL，0..=1 | `gpu.usage` | `gpu=None` 或非有限 |
| `gpu_power_w` | REAL，瓦 | `thermal.gpu_power_w` | `thermal=None` / 缺字段 / 非有限 |
| `battery_percent` | REAL，0..=100 | `battery.percent` | 无电池 (`battery=None`) |
| `fan_rpm_avg` | REAL，RPM | `sensors.fans` 中 `rpm=Some` 的算术平均 | `sensors=None` 或无任何 rpm |
| `mem_compressed` | INTEGER，字节 | `memory.compressed` | 四段探测失败回退到 sysinfo 近似（wired/compressed/cached 全 0）时；真实读数的 0 是合法值 |

- **不加** `gpu_freq_mhz`：`GpuStats` 没有频率字段（现状不可取），不伪造；逐路温度曲线属于 S7，不在本次。
- 迁移：`LATEST_SCHEMA_VERSION = 10`；`history::migrate_v10` 逐列 `has_column` 检查后 `ALTER TABLE ... ADD COLUMN`，可重复执行；`migrate` 在 `version < 10` 时执行并钉 `user_version=10`。
- 旧库（v7/v8/v9）升级后旧行新列全部 NULL，旧列数据不变；二次迁移 schema 指纹不变。

## 2. 模型（`crates/yilan-core/src/metrics.rs`，字段冻结）

`MetricHistorySample` 追加（全部 `Option` + `#[serde(default)]`）：
`swap_used: Option<u64>`、`swap_total: Option<u64>`、`pressure_pct: Option<f64>`、`gpu_usage: Option<f64>`、
`gpu_power_w: Option<f64>`、`battery_percent: Option<f64>`、`fan_rpm_avg: Option<f64>`、`mem_compressed: Option<u64>`。

- `from_snapshot` 按上表填充；`f32→f64` 后非有限值一律置 `None`；`fan_rpm_avg` 由纯函数 `fan_rpm_average(&SensorSnapshot) -> Option<f64>` 计算（无风扇 / 全部 rpm=None → None，不写 0）；`mem_compressed` 由 `memory_breakdown_available(&MemoryBreakdown)`（wired/compressed/cached 任一 >0）判定四段是否真实，回退近似时 NULL。
- `MetricHistoryPoint` 追加同名字段（`swap_used/swap_total/mem_compressed` 为 `Option<f64>`，分桶 AVG 结果；其余为 `Option<f64>`），全部 `#[serde(default)]`。
- `history_query`：`AVG(列)` 对 NULL 不计；整桶该列全 NULL → `None`（不填 0）。`samples` 保持现有语义 = `COUNT(*)` 桶内原始行数（不按新列非空计数）。
- 分桶 / 窗口 / 保留边界规则不变（1h 15s、6h 90s、24h 5min、7d 1h，每序列 ≤300 点）。

## 3. CLI / 导出格式（与 CLI 共用生成函数）

- 纯函数下沉 `yilan-core::metrics`：`METRICS_CSV_HEADER`、`metrics_csv(&MetricHistory) -> String`；`apps/yilan-desktop/src/cli/metrics.rs` 继续 `pub use` 同名符号，CLI 与 UI 导出同源。
- CSV 表头 = 旧表头末尾追加新列（`samples` 后）：
  `ts_ms,cpu,mem_ratio,mem_used,mem_total,rx_bps,tx_bps,disk_read_bps,disk_write_bps,samples,swap_used,swap_total,pressure_pct,gpu_usage,gpu_power_w,battery_percent,fan_rpm_avg,mem_compressed`
- JSON 为 `MetricHistory` 完整序列化（`points` 新字段出现，缺值为 `null`）；默认 `--json` 不变。CSV `None` 留空。

## 4. `system_history_export(range, format, dir)`（`apps/yilan-desktop/src/system_info.rs`）

- 入参：`range` ∈ `1h|6h|24h|7d`（严格小写）；`format` ∈ `csv|json`（严格小写）；`dir` 为用户通过 `settings_pick_directory` 选择的目录。
- 成功返回写入文件的绝对路径字符串；**失败返回中文错误字符串且不留下半成品文件**：`range` 非法、`format` 非法、`dir` 空 / 不存在 / 不是目录、store 不可用、查询失败、写盘失败。
- 查询复用 `Store::history_query(range, now_ms)`；失败不降级为成功（显式导出 fail-closed）。
- 文件名：`yilan-system-history-<range>-<unix_secs>.<csv|json>`；已存在则追加 `-2`、`-3`… 不覆盖。
- 文件内容与 CLI stdout 逐字节一致（含末尾 `\n`）：CSV = `metrics_csv + "\n"`（`wc -l` = points + 1），JSON = `to_string_pretty + "\n"`；空数据合法（CSV 仅表头行 / JSON `points: []`）；无网络请求。
- 纯逻辑（文件名、内容渲染、目录写入）在 `system_info.rs` 可单测辅助函数；命令层只做参数读取 + store 调用。

## 5. 保留期设置 `systemMonitor.historyRetentionDays`

- 键：`Int`，默认 7，表范围 7–30，`Unit::None`；`keys/table.rs` 登记，`keys/rows.rs` 新增第 80 行「历史保留期（M16.3）」。KEYS 172→173、CONTRACT_ROWS 79→80，计数测试同步。
- `SystemMonitorSettings.history_retention_days: i64`（serde camelCase `historyRetentionDays`），`Normalize` 时 clamp 到 7..=30；旧 JSON 缺字段取 7。
- UI `defaults.ts` / `types.ts` 同步；设置页系统段加下拉 7/14/30 天（只发三档，读时仍按范围 clamp）。
- 消费：采样线程每拍读 `current.system_monitor.history_retention_days`，用 `history_retention_ms(days)` 调用 `Store::history_insert_with_retention(&sample, days)`；`history_retention_ms` 对天数 clamp 7..=30。
- `Store::history_insert(&sample)` 保留 = 默认 7 天（现有调用 / 测试不变）；裁剪规则 `DELETE WHERE ts_ms < sample.ts_ms - retention_ms`（恰在边界保留）。
- 查询范围不变（最大 7d）；保留期 >7 天时 7 天外旧行继续留存但不被现有 range 返回；保留期最小 7 天，现有查询窗口不会被提前裁掉。

## 6. 读取 / UI

- `system_history` 返回体新增字段（见 §2），命令签名不变。
- `ui/src/lib/system/api.ts`：`MetricHistoryPoint` 与新键补齐；`HistoryMetricKey` 增 `swap_used/swap_total/pressure_pct/gpu_usage/gpu_power_w/battery_percent/fan_rpm_avg/mem_compressed`；`mockHistory` 填确定性新值。
- `HistoryCurve.svelte`：`unit` 扩为 `percent`（0..=1 → `NN%`）/`percent100`（0..=100 → `NN%`）/`rate`/`bytes`/`watts`/`rpm`；非 `percent` 时 `yMax` 取各序列最大值（≤0 时 1），纵轴与图例用各自格式化器；NULL 处断线，整段无值显示「暂无历史采样 —」。
- `MemoryDetail.svelte`：原「内存历史」加导出；新增「内存压力历史」（`pressure_pct`，`percent100`）与「交换空间历史」（`swap_used` + `swap_total`，`bytes`）24h 曲线，范围可切。
- `SystemOverview.svelte`：有电池时加「电池历史」（`battery_percent`，`percent100`）曲线；页头加导出控件（默认 24h，可选范围）。
- 新增 `HistoryExport.svelte`：范围选择（可锁）、`导出 CSV` / `导出 JSON` 按钮 → `pickDirectory()` → `systemHistoryExport(range, format, dir)`；用户取消不报错；成功显示写入路径，失败显示中文错误；`exporting` 期间按钮禁用。
- 纯展示 / 样式不写单测；`history.test.ts` 已有 NULL 断线语义保持。

## 7. 验收记录（本 worktree，2026-12-18）

- 契约先行：本文件先落盘，再动代码。
- `cargo fmt --all -- --check` exit 0；`cargo ck` exit 0；`cargo lint` exit 0。
- `cargo test -p yilan-store` exit 0：69 passed, 0 failed（含 v9→v10 幂等迁移 / 新序列 NULL AVG / 保留期 clamp 用例）。
- `cargo test -p yilan-core metrics` exit 0：6 passed（新字段提取、fan 平均、serde 旧 JSON 兼容、保留期 clamp）；`cargo test -p yilan-core` exit 0：677 passed（含 keys 173 / rows 80 / 默认值一致）。
- `cargo test -p yilan-desktop` exit 0：142 passed, 2 ignored（含导出 CSV/JSON 形状、唯一文件名、目录错误用例；CLI CSV 18 列）。
- `cd ui && pnpm --config.verify-deps-before-run=false check`：0 errors, 0 warnings, exit 0；`test`：120 passed, 0 failed, exit 0；`build`：exit 0。
- 依赖：worktree 的 `node_modules` 指向主仓依赖目录，主仓 `ui/node_modules` 顶层链接损坏后用主仓 `.pnpm` 内实际包在 worktree 内重建（未改主仓文件）。

## 8. 未做 / 未验证

- `gpu_freq_mhz` 与逐路温度 / 风扇单路历史未加（snapshot 现状不可取 / 属 S7）。
- 7d 以上的范围选择器（14d/28d）不在本次：保留期支持 14/30 天，但查询 range 仍 1h/6h/24h/7d。
- 未启动真实 GUI 做导出按钮点击 / 截图验收（仅 svelte-check / test / build 与 Rust 单测）；导出文件写入与目录错误路径由单测覆盖，Tauri 命令本身的 State 装配未走真机点击。
- 未在 Windows/Linux 真机验证（新列全部来自既有跨平台 snapshot 字段；平台缺失值为 None）。
- 未跑真机 24h 历史重启后查看新序列（依赖 store 查询 / 迁移单测与既有持久化路径）。
