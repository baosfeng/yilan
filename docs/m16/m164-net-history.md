# M16.4 · 进程级网络历史深化契约

> 来源：`docs/research/06-M16-监控深挖.md` §S1 进程级网络深化。分支 `m16/net-history`，基线 `main@455f451`。
> 范围：进程级网络历史表（store v10→v11）、探针设置与历史写入、聚合 / 降采样查询、只读 CLI、NetworkPage 切换 / 搜索 / 详情。

## 1. 语义定稿

- **探针**：独立线程每拍调用 `nettop -P -x -n -L 1 -J bytes_in,bytes_out`（macOS），拿到的是 per-PID **累计**字节。
- **每拍增量**：仅对「上一帧与当前帧都出现的 pid」做差分：
  `rx_bytes = cur.rx.saturating_sub(prev.rx)`、`tx_bytes = cur.tx.saturating_sub(prev.tx)`（字节，整数）。
- **首拍**：没有上一帧，**不写历史**（Top10 也维持既有「首帧只做基线」行为）。
- **新 PID / 消失 PID**：上一帧没有该 pid → 本拍无基线、不写该 pid、不伪造累计值；本拍出现后下一拍开始参与差分。
- **零增量也写行**：上一帧与当前帧都在的 PID，即使本拍 rx=tx=0 也写一行 0（表示「这一拍没有流量」，不是缺失；用于保持 5s 序列连续）。
- **采样失败**：本拍不写历史、不更新 Top10；`previous` 保留上一次成功帧（与现有 Top10 行为一致），下次成功帧按上次成功帧差分。
- **时间戳**：`ts_ms` = 当前成功帧时刻（Unix 毫秒，实际时刻，不四舍五入到桶）；每 PID 每拍一行，主键 `(ts_ms, pid)`，同拍同 pid 用 `INSERT OR REPLACE` 覆盖不重复。
- **bundle**：nettop 无 bundle id，列保留并写 **NULL**（不伪造）。
- **保留期**：固定 1 小时（`3_600_000` ms）。每次写入批次后 `DELETE FROM network_history WHERE ts_ms < max(ts_ms) - 3_600_000`（恰在边界保留）；不在查询时删。
- **关闭开关**：`systemMonitor.processNet.enabled=false` → 探针线程在下一拍检查时不再起 `nettop` 子进程、清空实时 Top 缓存、重置基线（重新开启后首帧只做基线）、不写历史；历史库已有行不删除。
- **采样间隔**：`systemMonitor.processNet.intervalSecs`（默认 5，clamp 3..=60）。等待间隔按 250ms 切片检查设置，关闭或改间隔在切片内生效（在途 `nettop` 最多等待其 5s 超时）。

## 2. 契约表

### 2.1 Store schema v10 → v11（`crates/yilan-store/src/history.rs` + `lib.rs::migrate`）

`LATEST_SCHEMA_VERSION = 11`；`history::migrate_v11` 执行幂等 DDL（`IF NOT EXISTS`），旧表 / 旧行不动：

| 列 | 类型 | 可空 | 含义 |
|---|---|---|---|
| `ts_ms` | INTEGER | NOT NULL | 该拍成功帧时刻（Unix ms） |
| `pid` | INTEGER | NOT NULL | 进程 PID |
| `name` | TEXT | NOT NULL | nettop 输出的进程名（原样） |
| `bundle` | TEXT | NULL | 预留；当前恒 NULL |
| `rx_bytes` | INTEGER | NOT NULL | 本拍相对上一帧的下行增量（字节，>=0） |
| `tx_bytes` | INTEGER | NOT NULL | 本拍相对上一帧的上行增量（字节，>=0） |

- 主键：`PRIMARY KEY (ts_ms, pid)`。
- 索引：`idx_network_history_ts ON network_history(ts_ms)`、`idx_network_history_name_ts ON network_history(name, ts_ms)`。
- `Store` 新方法：`network_history_insert(&[NetworkHistorySample])`（INSERT OR REPLACE + 按批内最大 ts 清理过期）、`network_history_query(minutes, now_ms, pid, name) -> NetworkProcessHistory`、`network_history_count()`、`open_readonly(path)`（只读连接，不 migrate / 不写 PRAGMA / 不建文件）。

### 2.2 设置键（`crates/yilan-core/src/settings2/keys/{table.rs,rows.rs}` + `services.rs`）

| 设置键 | 类型 | 默认 | 范围 / 归一化 | 消费 |
|---|---|---|---|---|
| `systemMonitor.processNet.enabled` | Bool | `true` | — | 探针线程每拍读取；false 不起 nettop、不写历史 |
| `systemMonitor.processNet.intervalSecs` | Int | `5` | 3..=60，读时 clamp | 探针线程等待间隔（秒） |

- Core 模型：`SystemMonitorSettings.process_net: ProcessNetSettings { enabled: bool, interval_secs: i64 }`，serde camelCase `processNet`，`#[serde(default)]` 兼容旧 JSON；`Normalize` clamp interval。
- 契约行新增第 81 行「进程网络历史（M16.4）」；`KEYS` 173 → **175**，`CONTRACT_ROWS` 80 → **81**。
- UI：`defaults.ts` / `types.ts` / `catalog.ts` / `SystemPage.svelte` 同步；`settings/mock.ts` 走默认值合并。

### 2.3 Core 模型与纯逻辑（`crates/yilan-core/src/network_history.rs`）

| 类型 / 字段 | 类型 | 说明 |
|---|---|---|
| `ProcessByteDelta` | `{pid: u32, name: String, rx_bytes: u64, tx_bytes: u64}` | 单拍增量（per-PID，不合并、不截断） |
| `NetworkHistorySample` | `{ts_ms: u64, pid: u32, name: String, bundle: Option<String>, rx_bytes: u64, tx_bytes: u64}` | 表行 / 落库样本 |
| `NetworkProcessSummary` | `{pid, name, bundle: Option<String>, rx_bytes, tx_bytes, rx_bps: f64, tx_bps: f64, last_ts_ms: u64}` | 窗口内 per-PID 聚合 |
| `NetworkAppSummary` | `{name, rx_bytes, tx_bytes, rx_bps: f64, tx_bps: f64, process_count: u32, last_ts_ms: u64}` | 窗口内同名合并聚合 |
| `NetworkSeriesPoint` | `{ts_ms: u64, rx_bytes: u64, tx_bytes: u64, rx_bps: f64, tx_bps: f64}` | 选中进程 / 应用的降采样桶 |
| `NetworkProcessHistory` | `{minutes: u32, from_ms: u64, to_ms: u64, bucket_ms: u64, processes: Vec<...>, apps: Vec<...>, series: Vec<...>}` | 查询 / CLI JSON 返回体 |

纯函数：

- `process_byte_deltas(prev, now) -> Vec<ProcessByteDelta>`：遍历 `now`，仅在 `prev` 找到同 pid 时输出 `saturating_sub` 差分；没有基线的新 pid 跳过；零增量保留。
- `clamp_network_history_minutes(i64) -> u32`：1..=60；`clamp_process_net_interval_secs(i64) -> i64`：3..=60。
- `network_series_bucket_ms(minutes) -> u64`：`max(5_000, ceil(span_ms / 300))`；`span_ms = minutes * 60_000`。
  - 5 分钟 → 5s 桶（60 点）；60 分钟 → 12s 桶（≤300 点）。
- `aggregate_network_history(rows, minutes, now_ms, pid, name) -> NetworkProcessHistory`：
  - 窗口 `[now - minutes*60000, now]`（两端含）；分钟先 clamp 1..=60。
  - 桶对齐 `from_ms`：`idx = min((ts_ms - from_ms)/bucket_ms, slots-1)`，`ts_ms = from_ms + idx*bucket_ms`；只输出有行的桶，按 `ts_ms` 升序，点数 ≤300。
  - series 选择：`pid=Some` 优先按 pid；否则 `name=Some(非空)` 按同名跨 PID 合并；都无 → `series=[]`。
  - per-PID 聚合：窗口内 rx/tx 求和；`last_ts_ms` 取该 pid 最新行 ts；`name` 取该 pid 最新行的 name；当前速率 `rx_bps/tx_bps` = 该 pid **最新有数据桶**的增量 × 1000 / `bucket_ms`（桶宽平均速率，字节/秒）。
  - 按应用聚合：按 `name` 合并（与 Top10 同名合并口径一致），同一 name 的多个 PID 字节求和、`process_count` = 去重 pid 数；当前速率用该 name 最新有数据桶内所有 PID 增量之和 / `bucket_ms` × 1000。
  - 排序：当前总速率 `rx_bps+tx_bps` 降序 → 窗口总字节降序 → pid / name 升序。
  - 空 rows → 三个数组均为空，元数据字段仍返回。
- `NETWORK_CSV_HEADER = "scope,pid,name,bundle,rx_bytes,tx_bytes,rx_bps,tx_bps"`；
  `network_csv(&NetworkProcessHistory) -> String`：先 process 行（scope=process，带 pid）再 app 行（scope=app，pid 留空），bundle=None 留空；含逗号 / 引号 / 换行的字段按 CSV 双引号转义；返回不带尾换行（CLI `println!` 补一个）。空数据仅表头一行。

### 2.4 查询命令（`apps/yilan-desktop/src/system_info.rs`）

```
network_process_history(minutes: u32, pid: Option<u32>, name: Option<String>) -> NetworkProcessHistory
```

- `minutes` clamp 1..=60；窗口 / 聚合 / 降采样全部走 core 纯函数。
- store 不可用或查询失败 → stderr 一行，返回空结构（元数据用 clamp 后 minutes / 当前 now）；不 panic。
- `lib.rs` invoke_handler 注册；UI `system/api.ts` 同名封装，DEV mock 返回确定性合成历史（含同名多 PID）。

### 2.5 CLI（`apps/yilan-desktop/src/cli/{mod.rs,network.rs}`）

```
yilan-desktop --cli network [--minutes <1-60>] [--json|--csv]
```

- 白名单 `COMMANDS` 增 `network`（7 个）；`USAGE` 同步。
- `--minutes` 仅 network 可用，缺省 **60**；必须是 `1..=60` 的十进制整数；缺值 / 0 / >60 / 非数字 / 未知 flag / 多余位置参数 → `CliError`，stderr + USAGE，退出码 **2**。
- 只读：DB 路径 `<config_dir>/yilan/clipboard.db`；文件不存在 → 不创建、返回空 `processes/apps/series`（CSV 仅表头），退出码 0；存在但只读打开 / 查询失败（含旧库缺表）→ stderr 一行 + 空结果，退出码 0。**不跑 migrate、不建表、不改库**（`Store::open_readonly`）。
- 输出：JSON 默认 = `NetworkProcessHistory` pretty（CLI 不选进程，`series: []`）；CSV = `NETWORK_CSV_HEADER` + process 行 + app 行（表头 + 每行末尾 `\n`，空表仅表头一行）。`--json`/`--csv` 同时出现后者生效（沿用既有解析）。

### 2.6 UI 契约

- `ui/src/lib/network/ProcessNetCard.svelte`（替换 NetworkPage 的「进程 Top 10」卡片，保留原有顶部「按实时速率」Top10 形态）：
  - 标题「进程流量」；右上分段切换「按应用 / 按进程」+ 搜索框（按 name 或 pid 子串过滤，不区分大小写，先过滤再取 Top10）。
  - 行内容沿用既有 rank / 名称 / ↓rx ↑tx 视觉；点击行展开详情：标题（名称 / PID）、当前速率（rx_bps / tx_bps）、近 5 分钟总量、5 分钟 rx/tx 速率曲线（`NetworkRateCurve.svelte`，沿用 HistoryCurve 的网格 / 坐标轴 / 空态视觉）。
  - 数据：`networkProcessHistory(60)` 每 5s 刷新；详情 `networkProcessHistory(5, { pid } 或 { name })`。历史未就绪时，按应用回退到既有 `snap.network.top_processes`（Top10 实时速率，总量显示「—」）；按进程显示「暂无进程级历史 —」。
  - 历史读取失败 / 空表 / 单点不足：显示「—」或诚实空态，不补假 0；`processNet.enabled=false` 时卡片标注「采集已关闭」。
- `ui/src/lib/system/api.ts`：新增 Network* 类型、`networkProcessHistory(minutes, {pid?,name?})`、DEV mock（确定性合成历史，覆盖同名多 PID）。
- `ui/src/lib/settings/pages/SystemPage.svelte`：系统页「进程网络历史」卡片（开关 + 间隔分段 3/5/10/30/60 秒，旧非标准值也列出）；`catalog.ts` 新增两条可搜索锚点（进程网络历史 / 进程网络采样间隔）；`defaults.ts` / `types.ts` 同步。

## 3. 实现落点

- **Core 纯逻辑**（`crates/yilan-core/src/network_history.rs`，模块导出 `crates/yilan-core/src/lib.rs:10`）：
  - 常量 / clamp / 桶宽 `:13-54`；`ProcessByteDelta` / `NetworkHistorySample` / `NetworkProcessSummary` / `NetworkAppSummary` / `NetworkSeriesPoint` / `NetworkProcessHistory` `:57-123`；
  - `process_byte_deltas` `:129`；`aggregate_network_history` `:212`；`NETWORK_CSV_HEADER` `:322`；`network_csv` `:327`；
  - 单测 `:422-574`（5 条：差分、同名合并 / pid vs name、300 点降采样、clamp、CSV 转义）。
- **Settings 模型 / 键表**：
  - `crates/yilan-core/src/settings2/services.rs:249` `ProcessNetSettings`；`SystemMonitorSettings.process_net` `:293`；`Normalize` `:314`；clamp 单测 `:534`。
  - `crates/yilan-core/src/settings2/keys/table.rs:286-287` 两键；`keys/rows.rs:397-400` 第 81 行；`keys/tests.rs` 断言 `KEYS=175` / `CONTRACT_ROWS=81`。
  - UI：`ui/src/lib/settings/defaults.ts:177`、`types.ts:253-269`、`catalog.ts:136-137`、`pages/SystemPage.svelte:93-117`（卡片 / 开关 / 间隔分段）、`search.test.ts`（90 条 + 新锚点）。`settings/mock.ts` 经 `defaultSettings()` + `mergeInto` 自动带新键，无需单独改。
- **Store v11**（`crates/yilan-store/src/history.rs` + `lib.rs`）：
  - `V11` DDL `history.rs:85`；`migrate_v11` `:100`；`network_history_insert` `:204`；`network_history_count` `:235`；`network_history_query` `:241`；单测 `:579`。
  - `lib.rs:30` `LATEST_SCHEMA_VERSION = 11`；`:159` `open_readonly`；`:1239` `migrate_v11` 调用；测试 `:2669`（v10→v11 幂等）、`:2718`（只读不迁移 / 不创建）。`billing/tests.rs:50` 的 pin 同步到 11。
- **探针 / 历史写入**：
  - `crates/yilan-metrics/src/process.rs:27` `ProbeConfig`；`:47` `spawn_probe(slot, config, on_deltas)`（关闭不调 `sample()`、清缓存 / 重置基线；250ms 切片读设置）；`:73` `process_byte_deltas`；`:96` `probe_interval`；`:115` clamp 单测。
  - `apps/yilan-desktop/src/state.rs:45-90`：settings closure + `on_deltas` 写 `NetworkHistorySample` 到同一 clipboard store，失败只记一次日志。
- **查询命令**：`apps/yilan-desktop/src/system_info.rs:64` `network_process_history`；`apps/yilan-desktop/src/lib.rs:151` 注册进 `invoke_handler`。
- **CLI**：`apps/yilan-desktop/src/cli/network.rs:16/30`（空信封 / 只读查询）；`cli/mod.rs:32` USAGE、`:42` `Network`、`:167-176` `--minutes` 解析、`:226` 执行；`cli/tests.rs:539/583/619` 三条；`crates/yilan-platform/src/process_net.rs:144` ignored 真实 nettop 探针。
- **UI**：
  - `ui/src/lib/network/ProcessNetCard.svelte`（行派生 `:58`、详情摘要 `:116`、`open` `:136`、切换 / 搜索 / 详情模板）；`NetworkRateCurve.svelte`（5 分钟 rx/tx 速率曲线，沿用 HistoryCurve 网格 / 坐标轴 / 空态样式）；
  - `ui/src/lib/NetworkPage.svelte:116` 替换旧 Top10 卡片；`ui/src/App.svelte:254` 传入 `processNetEnabled`；
  - `ui/src/lib/system/api.ts:252-375`（Network* 类型、`networkProcessHistory`、`mockNetworkHistory` 含同名多 PID）。

## 4. 验收命令与真实输出

契约先行：先落盘本文件（含 §1–2 契约表），再写代码；以下均在本 worktree（分支 `m16/net-history`）执行，退出码来自 `echo exit=$?` 落盘日志，非管道尾。

### 4.1 Rust 门禁 / 定向测试

| 命令 | 真实结果 |
|---|---|
| `cargo fmt --all -- --check` | exit 0 |
| `cargo ck` | exit 0（日志 `/tmp/m164-net-ck2.log`） |
| `cargo lint` | exit 0 |
| `cargo test -p yilan-core network_history` | `5 passed; 0 failed`（689 filtered），exit 0 |
| `cargo test -p yilan-core settings2::` | `110 passed; 0 failed`（584 filtered），exit 0 |
| `cargo test -p yilan-store` | `72 passed; 0 failed`，exit 0（含 v10→v11 幂等 / 只读不改库 / 插入清理 / 聚合查询） |
| `cargo test -p yilan-platform --lib process_net::tests::` | `3 passed; 0 failed; 1 ignored`，exit 0 |
| `cargo test -p yilan-platform --lib process_net::tests::live_nettop_sample_parses -- --ignored --nocapture` | `1 passed; 0 failed`，exit 0；打印 `LIVE_NETTOP_ROWS=22`、`LIVE_NETTOP_NONZERO=13`（真实 `nettop` 本机可采样，只打印数量，不打印进程名 / 流量） |
| `cargo test -p yilan-metrics --lib process::tests::` | `1 passed; 0 failed`（13 filtered），exit 0 |
| `cargo test -p yilan-desktop --lib cli::tests::` | `22 passed; 0 failed`（133 filtered），exit 0（含新 3 条 network CLI 用例） |

### 4.2 UI 门禁

| 命令 | 真实结果 |
|---|---|
| `pnpm --dir ui check` | `found 0 errors and 0 warnings`，exit 0 |
| `pnpm --dir ui test` | `tests 125 / pass 125 / fail 0`，exit 0 |
| `pnpm --dir ui build` | `✓ built in 829ms`，exit 0 |

### 4.3 真实二进制 CLI（隔离 `HOME`，不触碰真实配置）

- 缺库：`HOME=/tmp/m164-net-home-empty target/debug/yilan-desktop --cli network --json` exit 0，输出 `minutes:60 / bucket_ms:12000 / processes:[] / apps:[] / series:[]`；`/tmp/m164-net-home-empty` 下未创建 `yilan` 配置目录（`find` 只有 home 目录本身）。
- 非法参数：`--minutes 0` exit 2，stderr 首行 `非法 minutes「0」（只接受 1–60 的整数）` + USAGE；`--minutes 61` / `--minutes abc` / `--minutes`（缺值）均 exit 2。
- 有数据只读库（sqlite3 造 v11 `network_history`，3 行：Electron pid10/11 + Safari pid20，窗口内）：`--cli network --minutes 1 --json` exit 0：processes 3 行（Safari 2000/200 B、Electron pid10 1000/100 B、Electron pid11 500/50 B），apps 2 行（Safari 2000/200 / process_count=1；Electron 1500/150 / process_count=2），`series: []`；`--csv` 输出 6 行（表头 + 3 process + 2 app），process 行在前、app 行在后，空 bundle 留空；`--json --csv` 同时出现时 CSV 生效。
- 只读证据：查询前后 `shasum -a 256 clipboard.db` 同为 `ca299ced956cdaf084308ac783f8c8c95bfbc513294927b36faf7309c6aa99c6`；`PRAGMA user_version=11`、`COUNT(*)=3` 未变。
- 已有空表库：`--cli network --csv` exit 0，stdout 仅表头 `scope,pid,name,bundle,rx_bytes,tx_bytes,rx_bps,tx_bps`；`--json` 为 `"processes": [] / "apps": [] / "series": []`。

### 4.4 UI mock 离屏冒烟（Vite dev + agent-browser / headless Chrome，780×1000）

- 页面 `/?tab=network`：进程流量卡显示 7 个应用（`Google Chrome Helper` 合并显示 1.32 M / 397 K），卡片含按应用 / 按进程切换与搜索框；截图 `../look-evidence/m16-net-history/m164-net-network.png`。
- 切「按进程」后同名多 PID 分开：`Google Chrome#4210`、`Google Chrome Helper#4211`、`... Helper#4212` 等 8 行；点 `Google Chrome Helper#4211` 行 → 详情显示 `PID 4211`、当前下行 / 上行、近 5 分钟 ↓ 155 M / ↑ 46.4 M、5 分钟双线曲线（可访问名「近 5 分钟进程速率」）；截图 `../look-evidence/m16-net-history/m164-net-detail.png`。
- 搜索过滤：输入 `node` → 只剩 `1 node#4400`；输入 `4212` → 只剩 `1 Google Chrome Helper#4212`。
- 设置 `/?window=settings&tab=system`：新增「进程网络历史」卡（开关开 + 30s/5s 等分段），截图 `../look-evidence/m16-net-history/m164-net-settings.png`。
- 说明：以上是 DEV mock 数据（非真实后端）；真实 Tauri webview 未起。

## 5. 未验证项

- **真实 Tauri webview / 真机 GUI**：新增进程流量卡、切换、搜索、详情曲线、设置页开关 / 间隔在真实 Tauri 应用内的点击与渲染未验（仅 svelte-check / test / build + DEV mock 离屏截图）。
- **真实采样线程端到端**：未让真实 GUI 运行 >10s 观察 nettop→Top10 / 网络历史落库→UI 刷新全链；未验真实 1h 跨重启历史保留（store 查询 / 清理 / 迁移单测已覆盖）。
- **关闭开关零子进程**：代码路径是 `config()` 每 250ms 检查、`enabled=false` 时不调用 `sample()`；未用 `pgrep/ps` 实测关闭后无 `nettop` 子进程，也未测在途 nettop 的退出时延（最多其 5s 超时）。
- **精度验收**：未独立对照「同一 5s 窗与 nettop Top 行误差 <5%」与真实 `nettop` 累计值逐项核对；只验证本机 nettop 可采样（22 行 / 13 非零行）及同一解析 / 差分函数。
- **UI 真实数据空态 / 失败态**：仅 mock 与单测覆盖空数组 / 错误降级，真实库为空、读取失败、`enabled=false` 文案未在真机看。
- **Windows / Linux**：per-process 网络仍为 None，未真机验证（空历史，不伪造）。
- **只读 CLI 在真实并发库（WAL 正在写）**下未测；单测 / 手工均是对已关闭的库只读查询。

## 6. 未做项

- 不取进程 bundle id（nettop 不提供）：`bundle` 恒 NULL。
- 不做按 PID 的长期历史（>1h）；不做自定义保留期；不做进程级磁盘 / GPU。
- 不做 UI 导出功能（CLI 已覆盖只读导出）。
- 未在 ProcessTree / ProcessDetail 里加网络字段（本次详情放在 NetworkPage 的行点击展开内）。
- 未给 CLI 增加 `--pid/--name` 选中进程输出 series（CLI 只输出聚合，`series: []`）。
- 不验证 Windows / Linux 的 per-process 网络（平台层仍返回 None，历史为空，不伪造）。
