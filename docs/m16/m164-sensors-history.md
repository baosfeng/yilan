# M16.4 · 温度 / 风扇历史曲线契约（S7）

> 来源：`docs/research/06-M16-监控深挖.md` §S7。分支 `m164/sensors-history`，基线 `main@455f451`。
> 范围：store v10→v11 逐路传感器历史、白名单选择与 10s 节流采样、`system_sensor_history` 查询、传感器页 sparkline + 24h 曲线、开关 `systemMonitor.sensorHistoryEnabled`。

## 1. Schema v10→v11（`crates/yilan-store/src/history.rs` + `lib.rs::migrate`）

新增表（表名 / 列名冻结）：

```sql
CREATE TABLE IF NOT EXISTS system_sensor_history (
  ts_ms INTEGER NOT NULL,
  key   TEXT NOT NULL,
  value REAL NOT NULL,
  PRIMARY KEY (ts_ms, key)
);
CREATE INDEX IF NOT EXISTS idx_system_sensor_history_key_ts
  ON system_sensor_history(key, ts_ms);
```

| 列 | 类型 / 单位 | 口径 |
|---|---|---|
| `ts_ms` | INTEGER，Unix 毫秒 | 采样拍时间（`snap.sampled_at_ms`）；同一拍多序列共用 |
| `key` | TEXT | 稳定序列键：温度 = `SensorReading.key`（如 `PMU tdie0`，同名去重后缀沿用 SensorsScreen）；风扇 = `fan.<index>.rpm` |
| `value` | REAL | 温度 °C / 风扇 RPM；只写本轮真实读到的有限值，缺失不写行（不写 0） |

- 主键 `(ts_ms, key)`：同拍同键重复写用 `INSERT OR REPLACE` 覆盖；`(key, ts_ms)` 索引服务按 key 的窗口查询。
- 保留 24h：每次 `sensor_history_insert` 同一事务内 `DELETE FROM system_sensor_history WHERE ts_ms < ts_ms - 86400000`；恰在边界（= 24h 前）保留。常量 `SENSOR_HISTORY_RETENTION_MS = 24 * 3600 * 1000`（`yilan-core::sensor_history`）。
- 迁移：`LATEST_SCHEMA_VERSION = 11`；`history::migrate_v11(conn)` 执行 `CREATE TABLE IF NOT EXISTS` + `CREATE INDEX IF NOT EXISTS`，可重复执行；`migrate` 在 `version < 11` 时调用并钉 `user_version = 11`。旧库升级只加新表，`system_metric_samples` 旧行与旧列不变；二次迁移 schema 指纹不变。
- 读 API：`Store::sensor_history_insert(ts_ms, &[SensorHistoryReading])`、`Store::sensor_history_query(range, now_ms, &targets)`、`Store::sensor_history_count()`（测试 / 诊断）。

## 2. 白名单与节流（`crates/yilan-core/src/sensor_history.rs`，纯逻辑）

| 序列 | 上限 | 选择规则 | `key` | `label` | `kind` |
|---|---|---|---|---|---|
| CPU 温度 | 2 | `kind=temperature && category=cpu`，按 `(name, key)` 升序，同名只取第一路 | `SensorReading.key` | `CPU · <name>` | `temperature` |
| GPU 温度 | 1 | 同上，`category=gpu` | `SensorReading.key` | `GPU · <name>` | `temperature` |
| SSD 温度 | 1 | 同上，`category=storage` | `SensorReading.key` | `SSD · <name>` | `temperature` |
| 风扇 RPM | 4 | `snapshot.fans` 按 `index` 升序前 4 个 | `fan.<index>.rpm` | `风扇 <index+1>` | `rpm` |

- 总上限 `SENSOR_HISTORY_MAX_SERIES = 8`（2+1+1+4）；机器缺失的类别不占位（GPU 无温度就没有 GPU 序列）。
- 纯函数 `sensor_history_targets(&SensorSnapshot) -> Vec<SensorHistorySeries>`：返回上述白名单（`points` 为空）；不要求当前有值（值缺失的传感器仍占位，UI 显示「—」）。
- 纯函数 `sensor_history_readings(&SensorSnapshot) -> Vec<SensorHistoryReading>`：按白名单取值，`sensor.value == None` / `rpm == None` / 非有限值 → 跳过该序列（不写 0）；`Some(0)` / `Some(0.0)` 是真实读数，照写。枚举失败（`snapshot.sensors` 为空 / `snap.sensors == None`）→ 空结果。
- 纯逻辑 `SensorHistoryGate { due(now_ms), mark(now_ms) }`：首拍 due；距上次成功写入 ≥ 10_000ms（`SENSOR_HISTORY_INTERVAL_MS`）才再次 due；时钟回拨按 0 差处理（不 due）。
- 采样接入：`apps/yilan-desktop/src/state.rs` 采样线程在指标历史写入之后执行：`current.system_monitor.sensor_history_enabled && gate.due(snap.sampled_at_ms)` → `snap.sensors` 存在 → `sensor_history_readings` 非空 → `store.sensor_history_insert(ts, &readings)`；成功才 `gate.mark(ts)`；失败只打一次日志（下次成功复位），不阻塞面板 / 菜单栏；关闭开关不发任何传感器历史写入。

## 3. 查询 API `system_sensor_history(range)`

- Tauri 命令签名：`system_sensor_history(range: String) -> SensorHistory`；`range` ∈ `1h | 6h | 24h`（严格小写）；未知值 / `7d` 按 `24h` 降级（与 `system_history` 未知 range 风格一致）。
- 返回体（字段冻结，serde snake_case）：

```json
{
  "range": "24h", "from_ms": 0, "to_ms": 0, "bucket_ms": 300000,
  "series": [
    { "key": "PMU tdie0", "label": "CPU · PMU tdie0", "kind": "temperature",
      "sensor_key": "PMU tdie0", "fan_index": null,
      "points": [{ "ts_ms": 0, "value": 48.2 }] },
    { "key": "fan.0.rpm", "label": "风扇 1", "kind": "rpm",
      "sensor_key": null, "fan_index": 0,
      "points": [] }
  ]
}
```

- `series` 的顺序 = 当前白名单顺序（CPU→GPU→SSD→风扇），只含当前白名单里的 key（旧 / 非白名单 key 留在库里直到 24h 清理，不返回）；每条序列都有 `points`（可空数组）。
- 降采样：与 `system_history` 同公式 `bucket_ts = from_ms + MIN((ts_ms - from_ms) / bucket_ms, slots - 1) * bucket_ms`，窗口 `[now - span, now]` 闭区间，`GROUP BY key, bucket_ts`，`AVG(value)`；桶宽 1h→15s / 6h→90s / 24h→300s，每序列最多 240 / 240 / 288 点（≤300）。
- 降级：store 不可用 / 查询出错 → 仍返回当前白名单序列元数据，`points: []`，查询失败打一行日志；不 panic、不返回假数据。当前传感器快照不可用（`sensor_cache` 为空）→ `series: []`（SensorsScreen 本来也显示探针不可用）。

## 4. 设置键 `systemMonitor.sensorHistoryEnabled`

| 项 | 值 |
|---|---|
| 键 | `systemMonitor.sensorHistoryEnabled` |
| 类型 / 默认 | Bool / `true` |
| 登记 | `keys/table.rs` 第 81 行分组；`keys/rows.rs` 第 81 行「传感器历史（M16.4）」；`KEYS` 173→174、`CONTRACT_ROWS` 80→81 |
| 模型 | `SystemMonitorSettings.sensor_history_enabled: bool`（serde camelCase）默认 `true`；`Normalize` 不变 |
| UI | `settings/defaults.ts`、`types.ts`、`catalog.ts`（系统 → 传感器历史）与设置页系统段开关 |

- 语义：仅控制 10s 传感器历史采样；关闭后不再写新行，已有 24h 数据仍可查询，重新开启后立即在下一个采样拍尝试采样。

## 5. UI（沿用现有设计语言）

- `ui/src/lib/system/api.ts`：`SensorHistoryKind / SensorHistoryPoint / SensorHistorySeries / SensorHistory` 类型、`SENSOR_HISTORY_RANGES = ['1h','6h','24h']`、`systemSensorHistory(range)`；mock 模式返回确定性合成数据（对应 `ui/src/lib/mock.ts` 的 CPU×2 / SSD×1 / 风扇×2 与当前值）。
- `ui/src/lib/system/history.ts`：`historyValue / latestValue / historySegments` 泛型化到 `{ ts_ms: number }` 点与任意 `string` key（沿用 NULL 断线与顶部 `top` 参数语义）。
- `ui/src/lib/system/HistoryCurve.svelte`：新增 `mode?: 'metrics' | 'sensors'`（默认 metrics）、`unit` 增 `celsius`（`formatTemp`）；sensor 模式按 `SENSOR_HISTORY_RANGES` 拉 `systemSensorHistory`，把 per-series points 合并为按 ts 的宽行，沿用同一套绘制 / 纵轴 / 时间轴 / TOP=14 顶部标签避让；无数据 / 失败沿用「暂无历史采样 — / 历史读取失败 —」。
- `ui/src/lib/system/SensorsScreen.svelte`：新增「重点传感器历史」卡：每路白名单一行（label、当前值、sparkline），当前值优先取 live `snap.sensors`（按 `sensor_key`）/ `snap.fans`（按 `fan_index`），缺失显示「—」；无 live 值但历史有值时用最近历史值；下方按 `kind` 分「温度曲线」（unit=celsius）与「风扇曲线」（unit=rpm）两张 `HistoryCurve`（`mode="sensors"`）。传感器探针不可用 / 无数据 →「暂无历史采样 —」；查询失败 →「历史读取失败 —」。

## 6. 测试

- core：`sensor_history` 白名单选择（类别 / 上限 / 同名去重 / 缺失类别 / 风扇排序）、读数跳过 None / 保留 0、`SensorHistoryGate` 10s 节流、范围桶宽与 24h 常量。
- store：v10→v11 幂等迁移（新表 + 索引 + 旧行不变）；插入 / 重开持久化 / 24h 边界裁剪；按序列降采样 AVG、未知 key 不返回、目标顺序、0 值保留、每序列 ≤300 点。
- desktop：`system_info::sensor_history_report` 用内存库 + 合成快照验证白名单映射 / 查询结果；store 缺失降级（保留元数据、空 points）、快照缺失返回空 series。
- UI：`history.test.ts` 保持旧 NULL 语义断言；新增 sensor 历史 mock / 合并纯逻辑测试（如抽取纯函数）。

## 7. 实现落点（file:line）

| 层 | 文件 | 落点 |
|---|---|---|
| core | `crates/yilan-core/src/sensor_history.rs` | `:14` 常量（10s / 24h / 上限 8）；`:27` 单位；`:50` 序列模型；`:67` `SensorHistory`；`:85` 范围与桶宽；`:142` 白名单选择；`:191` 读数（跳过 None）；`:221` `SensorHistoryGate`；`:241` 起 5 个单测 |
| core | `crates/yilan-core/src/lib.rs` | `:13` 注册 `sensor_history` 模块；`:30` 起 re-export |
| core | `crates/yilan-core/src/settings2/services.rs` | `:267` `sensor_history_enabled`，`:277` 默认 true，`:491` 默认值断言 |
| core | `crates/yilan-core/src/settings2/keys/table.rs` / `rows.rs` / `tests.rs` | `table.rs:286` 新键；`rows.rs:395` 第 81 行；`tests.rs:20/98` 174 键 / 81 行 |
| metrics | `crates/yilan-metrics/src/system.rs` | `:301` `SENSOR_HISTORY_TARGETS` 打印（dump 测试） `SENSOR_HISTORY_TARGETS/READINGS` 真机取证 |
| store | `crates/yilan-store/src/history.rs` | `:86` V11 DDL；`:98` `migrate_v11`；`:205` `sensor_history_insert`；`:232` `sensor_history_count`；`:241` `sensor_history_query`；`:592` / `:647` 单测 |
| store | `crates/yilan-store/src/lib.rs` | `:30` `LATEST_SCHEMA_VERSION = 11`；`:1228` `version < 11` 迁移调用；`:2658` v10→v11 幂等单测 |
| desktop | `apps/yilan-desktop/src/system_info.rs` | `:64` `sensor_history_report`（纯逻辑）；`:94` `system_sensor_history` 命令；`:409` / `:441` 单测 |
| desktop | `apps/yilan-desktop/src/lib.rs` / `state.rs` | `lib.rs:152` 命令注册；`state.rs:69` 闸门；`state.rs:115-140` 10s 节流采样与写入 |
| UI | `ui/src/lib/system/api.ts` | `:225` 起范围 / 类型 / mock / `systemSensorHistory`（`:304`） |
| UI | `ui/src/lib/system/history.ts` | `:57` `sensorHistoryRows`（per-series → 按 ts 宽行）；泛型 `historyValue/latestValue/historySegments` |
| UI | `ui/src/lib/system/HistoryCurve.svelte` | `:27` `mode`；`:32` `celsius`；`:61` sensor 加载；`:95` 温度格式化；TOP=14 未改 |
| UI | `ui/src/lib/system/SensorsScreen.svelte` | `:27` 起历史拉取（effect）；`:60` 起当前值 / sparkline；`:132` 「重点传感器历史」卡；`:170` 温度曲线；`:173` 风扇曲线 |
| UI | `ui/src/lib/mock.ts` | `:74` `mockSensorHistoryAnchors`（与 mock 实时快照同源） |
| UI | `ui/src/lib/settings/{defaults,types,catalog}.ts` / `pages/SystemPage.svelte` | `defaults.ts:177`、`types.ts:262`、`catalog.ts:136`、`SystemPage.svelte:78-88` 开关；`search.test.ts` 88→89 条 + 锚点断言 |
| 文档 | `docs/m16/m164-sensors-history.md` | 本文件（契约先行，先落盘再实现） |

## 8. 验收命令与真实输出（本 worktree，2026-12-18）

> 构建环境：`node_modules` 以软链复用主仓 `ui/node_modules`（`pnpm --config.verify-deps-before-run=false`）。
> Rust 门禁最终在隔离 `CARGO_TARGET_DIR=/tmp/m164-sensors-target` 下从本 worktree 源码重建 workspace crate 后运行（见 §9 环境说明）。

| 命令 | 结果 |
|---|---|
| `cargo fmt --all -- --check` | exit 0 |
| `cargo ck`（workspace --all-targets） | exit 0 |
| `cargo lint`（clippy workspace --all-targets -D warnings） | exit 0 |
| `cargo test -p yilan-core --lib sensor_history::tests` | exit 0；5 passed, 0 failed |
| `cargo test -p yilan-core --lib settings2::keys::tests` | exit 0；20 passed, 0 failed（174 键 / 81 行） |
| `cargo test -p yilan-core --lib settings2::services::tests` | exit 0；11 passed, 0 failed |
| `cargo test -p yilan-store --lib history::tests` | exit 0；8 passed, 0 failed |
| `cargo test -p yilan-store --lib v10_upgrades_to_v11` | exit 0；1 passed |
| `cargo test -p yilan-store --lib v9_upgrades_to_v10` | exit 0；1 passed（升到 v11 后仍幂等） |
| `cargo test -p yilan-desktop --lib system_info::tests` | exit 0；4 passed, 0 failed |
| `YILAN_DUMP_SENSORS=1 cargo test -p yilan-metrics dump_acceptance_readings -- --nocapture` | exit 0；1 passed（真机白名单 / 读数见下） |
| `cd ui && pnpm --config.verify-deps-before-run=false check` | 0 errors, 0 warnings, exit 0 |
| `cd ui && pnpm --config.verify-deps-before-run=false test` | exit 0；126 tests, 126 pass, 0 fail |
| `cd ui && pnpm --config.verify-deps-before-run=false build` | exit 0（vite build） |

### 8.1 真机传感器读数（`YILAN_DUMP_SENSORS=1`，本机 macOS）

- 探针一次读到 159 路（IOHID 同名重复枚举：cpu 56 / battery 6 / storage 1 / other 96 含电源轨；无 gpu 类温度）。
- 白名单纯函数实际选出 5 路（`SENSOR_HISTORY_TARGETS`）：`PMU TP0s`（CPU）、`PMU TP1g`（CPU）、`NAND CH0 temp`（SSD）、`fan.0.rpm`、`fan.1.rpm`。
- 隔离 target 最终一次读数（`SENSOR_HISTORY_READINGS`）：`PMU TP0s` = 50.0056 °C、`PMU TP1g` = 51.2488 °C、`NAND CH0 temp` = 32.0 °C、`fan.0.rpm` = 2307、`fan.1.rpm` = 2515。
- 同日同一探针的前两轮读数：`PMU TP0s` 53.91/47.52、`PMU TP1g` 55.24/48.58、`NAND CH0 temp` 31.0/33.0；风扇 F0Ac/F1Ac 一轮读到 3879/4120，另一轮读到 0 RPM（Some(0)）。`Some(0)` 是真实读数照写；只有 `None`（读不到）才跳过——本机多轮读数说明温度 / 风扇转速会随负载真实变化。
- 本机没有 GPU 温度传感器：GPU 序列不占位（不伪造）；GPU 分支由 core / store / desktop 合成快照单测覆盖。
- 未与 ioreg/Stats 逐值对照：这些 IOHID 温度没有对应的 `ioreg` 公开键；取证方式是同一探针 dump 的原始值（与 SensorsScreen 显示同源）。

### 8.2 Mock UI 真实渲染验收（Vite dev + agent-browser，仅纯浏览器 mock，未改用户桌面）

- 启动：`cd ui && pnpm --config.verify-deps-before-run=false dev --port 5391 --strictPort`；打开 `http://127.0.0.1:5391/?tab=system&detail=sensors`（mock 模式），viewport 1200×920。
- 读回 DOM：`.hrow` = 5 行（CPU · PMU TP0s / CPU · PMU tdie0 / SSD · NAND CH0 temp / 风扇 1 / 风扇 2）；`.legend` 两组；`svg.chart` = 2；`svg.spark path` = 5；无浏览器 console error。
- 当前值行：55/55/42 °C、2334/2506 RPM；曲线末点/图例：54/54/42 °C、2334/2506 RPM（mock 每 1s 实时值推进 1°C 导致 1°C 差，属实时 tick 与历史末点的正常差异；初载时由 `mockSensorHistoryAnchors` 对齐）。
- 点击温度历史 `1h`：aria-pressed 变为 `[["1h"],["24h"]]`（温度图切 1h、风扇图仍 24h），确认 sensor 模式范围切换走 `systemSensorHistory`。
- 设置窗口 `?window=settings&tab=system`：`body.innerText` 含「传感器历史」开关与文案；`hasHistory=true`，7 个 switch；截图见下。
- 截图（仓库外，`look-evidence` 已忽略）：`/Users/bsfeng/IdeaProjects/look-evidence/m164-sensors-history/sensors-mock-1200.png`、`sensors-mock-1h.png`、`settings-system.png`。
- 已关闭浏览器会话与 Vite dev server，无残留。

## 9. 未验证项 / 未做项 / 并行冲突提示

### 未验证

- 未启动真实 Tauri GUI（只跑 Vite mock 渲染 + Rust 单测）：`system_sensor_history` 的真实 Tauri State 装配、采样线程 10s 墙钟、SensorsScreen 在真实 webview 里的点击未走真机；`sensor_history_report`、`SensorHistoryGate`、store 查询由单测覆盖。
- 未做真实 24h 持续采样后重启查看曲线：由 store 持久化 / 迁移 / 24h 裁剪 / 查询单测与 `state.rs` 写入接线覆盖；未等待 24h。
- 未在 Windows / Linux 真机跑：平台层未改，非 macOS 快照为空 → 不写行（无数据）；只有 macOS 实测。
- 未与 ioreg / Stats 逐值对照（见 §8.1）。

### 未做

- 传感器历史 CSV / JSON 导出：未加；旧 `system_history` CSV 列与 `--cli metrics` 完全未动（保持兼容）。
- 7d 范围：传感器历史固定保留 24h，只提供 1h / 6h / 24h。
- 每路传感器单独一张 HistoryCurve 卡：实现为「每路一行当前值 + sparkline」+ 按单位分组的 2 张 `HistoryCurve`（温度 / 风扇，多序列同一张图，每路一条线）——白名单最多 8 路，逐路 8 张图信息密度反而低；当前 UI 中每路均有当前值、sparkline 与 24h 曲线线。
- 关闭开关后的清理：关闭只停止采样 / 写入；已有行保留到下次开启并写入时按 24h 裁剪（查询窗口固定 24h 不会返回旧行）。
- GPU 温度真实序列：本机无该传感器，未真机验证；合成快照单测覆盖选择 / 写入 / 查询。

### 环境说明（重要）

- 本 worktree 无独立 target；最初误用 `CARGO_TARGET_DIR=主仓/target`，与并行 worktree 的 `yilan-core` 等 workspace crate 产物混用，中途出现「cannot find sensor_history / commit_plan 参数不匹配」等假失败；最终复制主仓 target 到 `/tmp/m164-sensors-target`，`cargo clean -p` 全部 workspace crate 后从本 worktree 源码重建，§8 的 Rust 结果均来自该隔离 target。
- `ui/node_modules` 是指向主仓依赖的软链（未改主仓文件）；pnpm 命令带 `--config.verify-deps-before-run=false` 避免依赖校验触发重装；Vite dev 预览已停。
- 未改 main / docs/28 / docs/29 / README / docs/03 / docs/20；未安装 /Applications；未跑 package.sh；未跑全量 cargo test。

### 并行任务可能冲突的共享文件

- Rust 设置键：`crates/yilan-core/src/settings2/keys/{table,rows,tests}.rs`、`crates/yilan-core/src/settings2/services.rs`（KEYS 174 / CONTRACT_ROWS 81 的计数最终由 lead 合并重排）。
- store：`crates/yilan-store/src/lib.rs`（LATEST_SCHEMA_VERSION=11、migrate 阶梯、迁移测试）、`crates/yilan-store/src/history.rs`（v11 表 + 查询，同文件被其他历史类任务改动时需手工合并）。
- desktop：`apps/yilan-desktop/src/lib.rs`（invoke_handler）、`state.rs`（采样循环）、`system_info.rs`、`crates/yilan-metrics/src/system.rs`（dump 测试追加）。
- UI：`ui/src/lib/system/api.ts`、`history.ts`、`HistoryCurve.svelte`、`SensorsScreen.svelte`、`ui/src/lib/mock.ts`、`ui/src/lib/settings/{defaults,types,catalog}.ts`、`pages/SystemPage.svelte`、`search.test.ts`。
