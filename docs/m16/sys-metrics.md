# M16.1 · 系统监控真值（swap / 压力）与历史导出契约

> 来源：`docs/research/06-M16-监控深挖.md` §S5 / §S13。分支 `m16/sys-metrics`，基线 `e609507`。
> 本次只做：内存真值字段 + `--cli metrics` 导出 + UI 显示；不改 store schema，不加设置键。

## 1 内存真值（S5）

### 1.1 `MemoryBreakdown`（`crates/yilan-core/src/system.rs`，字段冻结）

| 新字段 | 类型 | 缺省 | 口径 |
|---|---|---|---|
| `swap_used_bytes` | `Option<u64>` | `None` | `vm.swapusage` 的 `xsu_used`（字节） |
| `swap_total_bytes` | `Option<u64>` | `None` | `vm.swapusage` 的 `xsu_total`（字节） |
| `pressure_percent` | `Option<f32>` | `None` | `0..=100`，Activity Monitor 同源，见 1.3 |

- 三个字段均加 `#[serde(default)]`：旧 JSON / 旧快照缺字段反序列化为 `None`，不报错；序列化缺值写 `null`（与既有 Option 字段一致）。
- `swap_used_bytes` / `swap_total_bytes` 成对出现：读不到 → 两个都是 `None`；`total == 0`（未启用 swap）→ 也按 `None` 处理（无交换空间，UI 显示「—」，不伪造 0/0）。
- `used > total` 时按 `total` 夹紧（防御异常读数）；`used <= total` 原样返回，字节不做单位换算。
- `MemoryBreakdown` 去掉 `Eq` 派生（含 `f32`，保留 `PartialEq`）。

### 1.2 swap 读取（`crates/yilan-platform/src/memory.rs`）

- macOS：`sysctlbyname("vm.swapusage", &mut libc::xsw_usage, &mut size, null, 0)`，取 `xsu_total` / `xsu_used` 字节；不 spawn `sysctl` 子进程、不解析文本。
- 非 macOS 或 syscall 失败：`memory::swap_usage() -> Option<SwapUsage>` 返回 `None`。
- 纯逻辑下沉 `yilan-core`：`swap_usage(total_bytes, used_bytes) -> Option<SwapUsage>` 负责 1.1 的零值/夹紧规则，有单测。
- `yilan-metrics::SystemSampler::sample_memory` 把平台读数填进 `MemoryBreakdown`；四段仍走 `MemoryPages::to_breakdown`。

### 1.3 压力百分比口径（已取证，采纳）

- 来源：`kern.memorystatus_level`（int32，0..=100；本机实测 `62`）。公式 `pressure_percent = 100 - level`。
- 竞品同源证据：Stats `Modules/RAM/readers.swift` 读 `kern.memorystatus_level`，`(0...100).contains(memoryLevel)` 时 `pressurePercentage = 100 - memoryLevel`；macmon `sources.rs` 的 `memory_pressure_percent(raw) = 100u8.checked_sub(raw)`，注释说明 Activity Monitor 读同一 level 并显示 100 减它。两处与 Apple 未公开文档一致，标「与 Activity Monitor 同源」。
- 纯函数（`yilan-core`）：`pressure_percent_from_level(raw: i32) -> Option<f32>`：`(0..=100).contains(&raw)` → `Some((100 - raw) as f32)`，否则 `None`（越界/负值不夹紧、不伪造）。
- 平台：`memory::pressure_percent()` 读 `kern.memorystatus_level`；取不到返回 `None`。
- 现有 `pressure: PressureLevel` 档位字段及其 `pressure_from_level` 语义不变；`pressure_percent` 只是可选的百分比补充。
- 本机同批实测（2026-12-18，动态值）：`sysctl kern.memorystatus_level` 读到 62 / 56 / 53；`memory_pressure -Q` 的 `System-wide memory free percentage` 读到 62% / 56%；对应 `pressure_percent` 38 / 44 / 47（= 100 - level）。
- 本机 swap 实测（同一时点）：`sysctl vm.swapusage` = `total = 2048.00M  used = 1532.75M  free = 515.25M  (encrypted)`；ctypes 读 `xsw_usage` = total 2147483648、used 1607204864 字节（= 2048.00 / 1532.75 MiB，逐位一致）。
- 平台层真机冒烟：`cargo test -p yilan-platform --lib memory::tests::reads_live_swap -- --nocapture` 打印 `live swap: total_bytes=2147483648 used_bytes=1607204864`、`live pressure_percent: 47`。

## 2 历史导出 CLI（S13）

### 2.1 命令

```
yilan-desktop --cli metrics [--range <1h|6h|24h|7d>] [--json|--csv]
```

- `COMMANDS` 增 `metrics`（6 个）；帮助 `USAGE` 同步。
- `--range` 缺省 `24h`（与 `system_history` 未识别 range 时的默认一致）；支持 `1h / 6h / 24h / 7d`，严格小写全等。
- 输出格式缺省 JSON；`--json` / `--csv` 同时出现时后者生效（沿用既有 flag 解析）。
- 非法 range（如 `2h`、`24H`、空串）、`--range` 缺值、未知 flag、多余位置参数 → `CliError`，stderr 打印错误 + `USAGE`，退出码 **2**（与现有用法错误一致）。

### 2.2 数据来源与行为

- 复用 `Store::history_query(HistoryRange, now_ms)` 与 `HistoryRange`；不新增 SQL、不改 `system_metric_samples`（仍为 v7 列）、不改 store schema。
- DB 路径 `<config_dir>/yilan/<CLIPBOARD_DB>`；文件不存在 → 不创建库，直接返回空 points（JSON `points: []` / CSV 仅表头），退出码 0。
- 文件存在但打开/查询失败 → stderr 打一行 `yilan: 系统历史查询失败（返回空曲线）：<err>`，返回空 points，退出码 0（与 `system_history` 降级语义一致）。
- 无行 / 窗口内无采样 → 空 points / 仅 CSV 表头，退出码 0。

### 2.3 JSON 输出

`serde_json::to_string_pretty(MetricHistory)`，字段与 `system_history` 完全一致：

```json
{ "range": "24h", "from_ms": 0, "to_ms": 0, "bucket_ms": 300000,
  "points": [{ "ts_ms": 0, "cpu": 0.1, "mem_ratio": 0.5, "mem_used": 0, "mem_total": 0,
    "rx_bps": null, "tx_bps": null, "disk_read_bps": null, "disk_write_bps": null, "samples": 1 }] }
```

### 2.4 CSV 输出

- 表头（字段顺序冻结，新增列只能追加末尾）：
  `ts_ms,cpu,mem_ratio,mem_used,mem_total,rx_bps,tx_bps,disk_read_bps,disk_write_bps,samples`
- 每点一行；`Option<f64>` 为 `None` 时该格留空（不填 0）；`cpu/mem_ratio` 与速率用 Rust `{}` 默认十进制输出（不丢精度），`ts_ms`/`mem_*`/`samples` 为整数。
- 行间 `\n`；`metrics_csv` 返回不带尾换行，`execute` 的 `println!` 补一个，stdout 末尾只有一个换行；空数据只有表头一行；本表无字符串列。
- `wc -l` = points + 1（0 点 = 1 行表头）。

## 3 UI

- `ui/src/lib/types.ts`：`MemoryBreakdown` 加 `swap_used_bytes?: number | null`、`swap_total_bytes?: number | null`、`pressure_percent?: number | null`（可选以兼容旧后端 payload）。
- `MemoryDetail.svelte`：新增「交换空间与压力」卡：交换空间显示 `已用 / 总量`（`formatBytesShort`），任何一侧缺失 → 「—」；压力有 `pressure_percent` 时显示 `NN%` + 档位徽章，没有 percent 时仍显示档位徽章（保持原行为），档位缺失「—」。
- `SystemOverview.svelte`：内存卡徽章在 percent 可用时追加 `NN%`；卡片底部加 `交换 已用 / 总量` 一行，缺值「—」。纯展示不加测试。

## 4 测试与验收

- 单测：`pressure_percent_from_level`（0/62/100/负值/越界）、`swap_usage`（正常、total=0→None、used>total 夹紧）；`MemoryBreakdown` serde 缺字段→None、带值往返。
- CLI 单测：解析 `metrics --range 6h --csv`、默认 range=24h、非法 range/缺值/未知 flag → exit 2；`metrics_report` 从临时库出 JSON/CSV 形状、空库/无库表头与空 points。
- 真机取证：`sysctl vm.swapusage` / `kern.memorystatus_level` / `memory_pressure -Q` 对照（写入本文件与回报）。
- 门禁：`cargo fmt --all -- --check`、`cargo test --workspace --lib`、`cargo clippy -p yilan-core -p yilan-platform -p yilan-metrics -p yilan-desktop --all-targets -- -D warnings`、`cargo check --workspace --all-targets`；前端直接跑 `ui/node_modules/.bin/svelte-check --tsconfig ./tsconfig.json`（`pnpm --dir ui check` 会触发 `pnpm install`，本 worktree 用软链依赖，不跑）。
- 未验证 / 不包含：store schema 新列（S14 留给后续）、UI「导出」按钮与 `system_history_export` 命令、`historyRetentionDays` 设置键、24h 新序列曲线；Windows/Linux 的 swap 恒为 `None` 未在真机跑；UI 未启动真机 GUI 截图（仅 svelte-check 通过）。

## 5 验证记录（2026-12-18，本 worktree）

- `cargo fmt --all -- --check` exit 0；`cargo check --workspace --all-targets` exit 0。
- `cargo clippy -p yilan-core -p yilan-platform -p yilan-metrics -p yilan-desktop --all-targets -- -D warnings` exit 0。
- `cargo test --workspace --lib` exit 0：101 / 649 / 132(2 ignored) / 13 / 97(1 ignored) / 61 / 18 passed, 0 failed（core/metrics/platform/desktop 等全绿）。
- `cargo test -p yilan-desktop --lib cli::tests::` exit 0：18 passed，含 `metrics_range_and_format_flags_parse_with_day_default`、`metrics_report_exports_history_json_and_csv_shapes`、`metrics_report_empty_and_missing_db_yield_empty_points`。
- `ui/node_modules/.bin/svelte-check --tsconfig ./tsconfig.json`：`found 0 errors and 0 warnings`，exit 0。
- 隔离 HOME `/tmp/m16-sys-home2` 造 2 行历史（sqlite3 写 v7 表）跑最终二进制：`--cli metrics --range 1h --csv` exit 0，stdout 3 行（`wc -l`=3 = points 2 + 1），`None` 的 tx_bps 留空；`--json` exit 0，points 2，key 为 ts_ms/cpu/mem_ratio/mem_used/mem_total/rx_bps/tx_bps/disk_read_bps/disk_write_bps/samples。
- 隔离 HOME `/tmp/m16-sys-home3` 空库：`--range 7d --csv` exit 0、`wc -l`=1（仅表头）；`--range 1h --json` exit 0、`points: []`。`--range 2h` / `--range` 缺值 / `--xml` 均 exit 2 且 stderr 带 USAGE；未创建 config dir。
- 重复 `--range`：后者生效（`24h --range 6h` → `range: 6h`）。
