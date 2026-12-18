# M16.4 · 电池剩余时间深化（S6）

> 分支 `m164/battery`（基线 `main@455f451`）· 调研依据：`docs/research/06-M16-监控深挖.md` §S6、`docs/29-M16.3竞品补齐验收.md`（电池历史已有）。
> write scope：`crates/yilan-core/src/system.rs`、`crates/yilan-core/src/system_sensors.rs`、`crates/yilan-core/src/lib.rs`、`crates/yilan-core/src/metrics.rs`（测试字面量）、`crates/yilan-core/src/system_alert/tests.rs`（测试字面量）、`crates/yilan-platform/src/battery.rs`、`ui/src/lib/types.ts`、`ui/src/lib/mock.ts`、`ui/src/lib/system/{SystemOverview.svelte,shared.ts,battery.ts,battery.test.ts}`、`docs/m16/m164-battery.md`。
> 未改设置键、未改 store schema、未改 `crates/yilan-metrics/src/system.rs`（同一采样器按 5s 节拍读 `battery::read()` / `read_health()`，新字段自动带出）。

## 1. 语义定稿

- **数据源**：`BatteryStats` 仍来自 macOS `IOPowerSources`（`IOPSCopyPowerSourcesInfo`，仅 `Type == InternalBattery`，没有内置电池整块 `None`）；`BatteryHealth` 仍来自 `AppleSmartBattery`（没有该注册表项整块 `None`）。两者各自独立，互不伪造。
- **充电剩余时间**：读 IOPS 字典 `Time to Full Charge`（`kIOPSTimeToFullChargeKey`，单位分钟）。仅 `charging == true` 时有效；`-1` / `0` / 缺失 / `> 1440`（含 `65535`）→ `None`（不显示 0 分钟）。放电、充满、外接电源未充电一律 `None`。
- **放电剩余时间**：保留现有 `BatteryHealth.time_remaining_min`（`AvgTimeToEmpty` → `TimeRemaining`，`> 0 && <= 1440`，否则 `None`），来源与口径不变。
- **充放电状态** `BatteryState = charging | discharging | full`（core 归一化，随 `BatteryStats.state` 下发）：
  1. `charging == true` → `charging`（优先，即使电量 100% 正在涓流也算充电）；
  2. 否则 `on_ac && (IOPS Is Charged || percent >= 100)` → `full`；
  3. 其余 → `discharging`（含外接电源但未充电、电量未满的保电/优化充电中间态：无可靠 ETA，UI 显示「剩余 —」）。
- **功率 / 耗电速率**：沿用现有 `BatteryHealth.power_w`（`Option<f32>`，有符号，单位 W，一位小数 = `voltage_mv * amperage_ma / 1e6`；充电为正、放电为负、0 为静置/满电）。**放电耗电速率 = `-power_w`（即 `power_w < 0` 时的绝对值）**，不新增冗余 `drain_w` 字段（同一读数两个字段会分叉）。拿不到电压或电流 → `None`（UI「—」）。
- **UI 文案**（`SystemOverview` 电池卡，按 `BatteryStats.state`）：
  - `charging`：`充满还需 {时长}`（时长 `None` → `充满还需 —`）；
  - `discharging`：`剩余 {时长}`（`BatteryHealth.time_remaining_min`，`None` → `剩余 —`）；
  - `full`：`已充满`；
  - 无电池（`battery == null`）→ `—`。
  - 时长格式：`< 60` → `N 分钟`；整小时 → `N 小时`；否则 `N 小时 M 分`；`None` / `0` → `—`。
  - 功率：`功率 {abs(power_w) 一位小数} W`；`power_w == None` → `功率 —`。
- **兼容**：`BatteryStats` 新字段 `time_to_full_min` / `state` 均 `#[serde(default)]`（旧 payload 缺字段可反序列化：`None` / `discharging`）；`BatteryStats.percent/charging/on_ac` 与 `BatteryHealth` 既有字段全部保留。
- **不改**：`LATEST_SCHEMA_VERSION` 保持 10；不新增设置键（KEYS / CONTRACT_ROWS 不变）；不改历史采样列（电池仍只落 `battery_percent`）。

## 2. 契约表

### 2.1 `BatteryStats`（`crates/yilan-core/src/system.rs`，serde 默认 snake_case）

| 字段 | Rust 类型 | TS 类型 | 默认 / 缺省 | 口径 |
|---|---|---|---|---|
| `percent` | `u8` | `number` | — | 0..=100，`Current/Max Capacity` 四舍五入 |
| `charging` | `bool` | `boolean` | — | IOPS `Is Charging` |
| `on_ac` | `bool` | `boolean` | — | IOPS `Power Source State == "AC Power"` |
| `time_to_full_min` | `Option<u32>` | `number \| null`（可选） | `None`（`#[serde(default)]`） | 充电剩余分钟；仅 `charging` 时非空；`-1`/`0`/缺失/`>1440` → `None` |
| `state` | `BatteryState` | `"charging" \| "discharging" \| "full"`（可选） | `discharging`（`#[serde(default)]`） | 状态判定见 §1（core `battery_state`） |

### 2.2 `BatteryHealth`（字段不变，口径冻结）

| 字段 | 类型 | 口径 |
|---|---|---|
| `power_w` | `Option<f32>` | 有符号功率 W（一位小数）；充电正、放电负；= `voltage_mv * amperage_ma / 1e6` |
| `time_remaining_min` | `Option<u32>` | 放电剩余分钟（` >0 && <=1440`，否则 `None`）【既有】 |
| 其余（`design_capacity_mah` / `max_capacity_mah` / `cycle_count` / `health_percent` / `voltage_mv` / `amperage_ma`） | 既有 | 不变 |

不新增 `drain_w`：耗电速率是 `power_w` 的负半轴（见 §1）。

### 2.3 core 纯函数（`yilan_core`，全部导出）

```rust
pub enum BatteryState { Charging, Discharging, Full }            // serde: charging / discharging / full；Default = Discharging
pub fn battery_state(charging: bool, on_ac: bool, percent: u8, charged: bool) -> BatteryState
pub fn time_to_full_min(raw: Option<i64>, charging: bool) -> Option<u32>   // 仅 charging，1..=1440，其余 None
pub fn battery_from_iops(current: Option<i64>, max: Option<i64>, charging: bool, on_ac: bool, charged: bool, time_to_full_raw: Option<i64>) -> Option<BatteryStats>
pub fn battery_drain_w(power_w: Option<f32>) -> Option<f32>     // 仅 power_w < 0 时返回绝对值，其余 None
pub fn format_battery_minutes(minutes: Option<u32>) -> String   // 与 UI 同文案；None/0 → 」—」
pub fn battery_eta_text(state: BatteryState, time_to_full_min: Option<u32>, time_remaining_min: Option<u32>) -> String
pub fn battery_power_text(power_w: Option<f32>) -> String       // 」10.3 W」/「—」
```

- `battery_state` 优先级：`charging` → `Charging`；否则 `on_ac && (charged || percent >= 100)` → `Full`；否则 `Discharging`。
- `battery_from_iops` 在 `battery_from_capacity` 基础上填 `time_to_full_min` 与 `state`；`percent/charging/on_ac` 口径不变（`max <= 0` 或 `current` 缺失 → `None`）。
- 旧 `battery_from_capacity` 保留（构造的 `BatteryStats` 补 `time_to_full_min: None`、`state` 按 `battery_state(charging, on_ac, percent, false)` 计算）。

### 2.4 platform（`crates/yilan-platform/src/battery.rs`，仅 macOS 分支）

| IOPS / IORegistry 键 | 映射 | 缺省 |
|---|---|---|
| `Current Capacity` / `Max Capacity` | `percent` | 缺失 → 整块 None |
| `Is Charging` | `charging` | 缺失 → false |
| `Power Source State == "AC Power"` | `on_ac` | 缺失 → false |
| `Is Charged`（`kIOPSIsChargedKey`） | `battery_state(..., charged)` 的 `charged` | 缺失 → false（仍可按 `on_ac && percent >= 100` 判满） |
| `Time to Full Charge`（`kIOPSTimeToFullChargeKey`） | `time_to_full_min` | 缺失 / 非 CFNumber → None |
| AppleSmartBattery `Voltage` / `Amperage`（退路 `InstantAmperage`） | `power_w`（既有 `battery_power_w`） | 任一缺失 → None |
| AppleSmartBattery `AvgTimeToEmpty` / `TimeRemaining` | `time_remaining_min`（既有） | 无效 → None |

非 macOS / 无内置电池：`read()` → `None`、`read_health()` → `None`（既有 cfg 分支不变）。

### 2.5 UI（`ui/src/lib/system`）

- `types.ts`：`BatteryState` 类型 + `BatteryStats.time_to_full_min?` / `state?`（可选以兼容旧 payload）。
- 新增 `battery.ts`（纯函数，可 node --test）：`batteryState(battery)`（优先 `state`，缺省按 `charging` / `on_ac && percent >= 100` 回退，与 core 同口径）、`formatMinutes(minutes)`、`batteryEtaText(battery, health)`、`batteryPowerText(health)`。
- `SystemOverview.svelte` 电池卡：hero 下增加 ETA 行（`batteryEtaText`）；`循环 / 电压`、`电流 / 功率` 两行（`batteryPowerText` 取绝对值 + W）。既有设计语言不变。
- `mock.ts`：`battery` 增加 `state: "discharging"`、`time_to_full_min: null`（保持 86% 放电 + 312 分钟剩余样例）。

### 2.6 设置键 / schema

- 设置键：**无新增**（KEYS / CONTRACT_ROWS 不变）。
- store schema：**不变**，`LATEST_SCHEMA_VERSION` 仍为 10。

## 3. 实现落点

| 层 | file:line | 内容 |
|---|---|---|
| core model | `crates/yilan-core/src/system.rs:44` | `BatteryStats` 增 `time_to_full_min` / `state`（均 `#[serde(default)]`） |
| core state | `crates/yilan-core/src/system.rs:61` / `:70` | `BatteryState` 三态 + `battery_state` 判定 |
| core mapping | `crates/yilan-core/src/system.rs:317` / `:338` | `battery_from_capacity` 补状态；`battery_from_iops` 映射 ETA + 状态 |
| core helpers | `crates/yilan-core/src/system_sensors.rs:195` / `:212` / `:218` / `:234` / `:247` | `time_to_full_min` / `battery_drain_w` / `format_battery_minutes` / `battery_eta_text` / `battery_power_text` |
| core exports | `crates/yilan-core/src/lib.rs:31` | 导出新增类型与纯函数 |
| platform | `crates/yilan-platform/src/battery.rs:72` / `:76` / `:77` / `:119` | IOPS `Is Charged`、`Time to Full Charge` → `battery_from_iops`；`power_w` 复用既有 `battery_power_w` |
| platform test | `crates/yilan-platform/src/battery.rs:169` / `:175` | 真机字段自洽测试（无电池跳过） |
| core tests | `crates/yilan-core/src/system.rs:560` / `:584` / `:612`；`crates/yilan-core/src/system_sensors.rs:406` / `:426` / `:435` | 状态优先级、IOPS 映射（-1/0/65535/None）、旧 JSON 缺省、时长/文案/功率格式 |
| literal fixes | `crates/yilan-core/src/metrics.rs:422`（`..Default::default()` 在 426）；`crates/yilan-core/src/system_alert/tests.rs:288`（292） | `BatteryStats` 测试字面量补 `..Default::default()` |
| UI types | `ui/src/lib/types.ts:52` / `:59` / `:61` | `BatteryState` + `BatteryStats` 新可选字段 |
| UI logic | `ui/src/lib/system/battery.ts:5` / `:14` / `:23` / `:35` | 状态回退 / 时长格式 / ETA 文案 / 功率文案 |
| UI test | `ui/src/lib/system/battery.test.ts:26` / `:35` / `:53` / `:62` | 4 条纯函数用例 |
| UI card | `ui/src/lib/system/SystemOverview.svelte:16` / `:256` / `:267` | 引入 helper；hero 下 ETA 行；`电流 / 功率` 行；`循环 / 电压` 行 |
| UI shared | `ui/src/lib/system/shared.ts`（删 `formatMinutes`） | 迁到 `battery.ts`，唯一出处 |
| mock | `ui/src/lib/mock.ts:136` | 电池 mock 补 `state: "discharging"` / `time_to_full_min: null` |

未改：`crates/yilan-metrics/src/system.rs`（同一 5s 节拍采样，新字段随 `BatteryStats` 自动带出）、`apps/yilan-desktop/src/system_info.rs`（只涉及历史导出，未触）、设置键表 / `rows.rs` / schema（不改，`LATEST_SCHEMA_VERSION=10`）。

## 4. 验收命令与真实输出

以下命令均在 worktree `/Users/bsfeng/IdeaProjects/look-wt-m164-battery` 执行，退出码为命令自身真实退出码（先写日志再读）。

### 4.1 纯函数单测

```text
$ cargo test -p yilan-core battery -- --nocapture
... running 9 tests
test system::tests::battery_state_prefers_charging_then_full_then_discharging ... ok
test system::tests::battery_from_iops_maps_eta_and_state ... ok
test system::tests::battery_stats_old_json_defaults_new_fields ... ok
test system_sensors::tests::time_to_full_only_accepts_charging_minutes_in_range ... ok
test system_sensors::tests::battery_drain_w_is_negative_power_magnitude_only ... ok
test system_sensors::tests::battery_texts_format_minutes_state_and_power ... ok
test system::tests::battery_percent_from_capacity ... ok
test system_sensors::tests::battery_health_percent_is_rounded_and_clamped ... ok
test system_sensors::tests::battery_power_w_from_millivolt_and_milliamp ... ok
test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 702 filtered out
exit=0（/tmp/m164-battery-core-test.log）
```

### 4.2 平台真机读数（本机有内置电池）

```text
$ pmset -g batt
Now drawing from 'AC Power'
 -InternalBattery-0 (id=28442723)	100%; charged; 0:00 remaining present: true

$ ioreg -rn AppleSmartBattery | grep -E '"(TimeRemaining|AvgTimeToEmpty|AvgTimeToFull|IsCharging|FullyCharged|ExternalConnected|Amperage|Voltage|CurrentCapacity|MaxCapacity|DesignCapacity|NominalChargeCapacity)"'
  "TimeRemaining" = 65535
  "ExternalConnected" = Yes
  "AvgTimeToEmpty" = 65535
  "Voltage" = 12850
  ... "DesignCapacity"=6075 ... "NominalChargeCapacity"=5566 ...
  "AvgTimeToFull" = 65535
  "FullyCharged" = Yes / "Amperage" = 0 / "IsCharging" = No

$ swift -e 'IOPSCopyPowerSourcesInfo ...' （打印 IOPS 字典并核对 CF 类型）
  Is Charged 1 CFBoolean · Is Charging 0 CFBoolean · Time to Full Charge 0 CFNumber
  Current Capacity 100 CFNumber · Max Capacity 100 CFNumber · Power Source State AC Power CFString

$ cargo test -p yilan-platform battery -- --nocapture
live battery: BatteryStats { percent: 100, charging: false, on_ac: true, time_to_full_min: None, state: Full }
live battery_health: BatteryHealth { design_capacity_mah: Some(6075), max_capacity_mah: Some(5566), cycle_count: Some(89), health_percent: Some(91.6), voltage_mv: Some(12850), amperage_ma: Some(0), power_w: Some(0.0), time_remaining_min: None }
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 104 filtered out
exit=0（/tmp/m164-battery-platform-test.log）

$ YILAN_DUMP_SENSORS=1 cargo test -p yilan-metrics dump_acceptance_readings -- --nocapture
BATTERY_HEALTH {"design_capacity_mah":6075,"max_capacity_mah":5566,"cycle_count":89,"health_percent":91.6,"voltage_mv":12850,"amperage_ma":0,"power_w":0.0,"time_remaining_min":null}
BATTERY {"percent":100,"charging":false,"on_ac":true,"time_to_full_min":null,"state":"full"}
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 12 filtered out
exit=0（/tmp/m164-battery-metrics-dump.log）
```

**对照**：`pmset` 100% charged ↔ `percent=100` / `state=full` / `charging=false`；`pmset` 0:00 remaining 与 ioreg `AvgTimeToEmpty=65535`、`AvgTimeToFull=65535` 均为无效哨兵 → `time_remaining_min=null`、`time_to_full_min=null`（UI「已充满」，不显示 0 分钟）；`Amperage=0 × Voltage=12850mV` → `power_w=0.0`（UI「功率 0.0 W」）；`DesignCapacity=6075` / `NominalChargeCapacity=5566` ↔ `design_capacity_mah=6075` / `max_capacity_mah=5566` / `health_percent=91.6`。

`Time to Full Charge` 真机当前为 `0`（已充满），走 `time_to_full_min` 的 0/非充电 → None 分支；正数充电 ETA 分支由单测 `battery_from_iops_maps_eta_and_state` / `time_to_full_only_accepts_charging_minutes_in_range` 覆盖。无电池 / VM 路径：`battery::read()` 在 IOPS 列表里找不到 `Type == InternalBattery` 或容量缺失 → `None`；`read_health()` 找不到 `AppleSmartBattery` 或容量/电压全空 → `None`；前端 `battery == null` 时 hero、健康、ETA、功率全部显示「—」，不塞假 0。

### 4.3 UI 离屏检查（mock，非真机 webview）

- `pnpm --dir ui check` → svelte-check found **0 errors and 0 warnings**（exit 0，`/tmp/m164-battery-ui-check.log`）
- `pnpm --dir ui test` → **139 passed / 0 failed**（含 `battery.test.ts` 4 条，exit 0，`/tmp/m164-battery-ui-test.log`）
- `pnpm --dir ui build` → exit 0（`/tmp/m164-battery-ui-build.log`）
- Vite mock（`pnpm --dir ui exec vite --port 1421`）+ agent-browser 打开 `系统` 页：电池卡文本实测为「电池 / 健康 92.8% / 86% / 剩余 5 小时 12 分 / 设计 6075 mAh / 满充 5640 mAh / 循环 89 / 电压 12.72 V / 电流 -0.81 A / 功率 10.3 W」，与 mock `battery_health.time_remaining_min=312`、`power_w=-10.3` 对齐；截图 `../look-evidence/m164-battery-system.png`（1280×577）。
- 状态文案三分支由 `battery.test.ts` 覆盖（charging「充满还需 2 小时 5 分」/ 缺 ETA「充满还需 —」/ discharging「剩余 5 小时 12 分」/ 「剩余 —」/ full「已充满」/ 无电池「—」；功率 `10.3 W` / `—`）。

### 4.4 Rust 门禁

| 命令 | 真实结果 |
|---|---|
| `cargo ck` | exit 0（`Finished dev profile [unoptimized + debuginfo] target(s) in 2m 00s`，`/tmp/m164-battery-ck.log`） |
| `cargo lint` | exit 0（`Finished dev profile [unoptimized + debuginfo] target(s) in 2m 29s`，`/tmp/m164-battery-lint.log`） |
| `cargo fmt --all -- --check` | exit 0（最终复跑，`/tmp/m164-battery-fmt.log`） |
| `git diff --check` | exit 0 |

## 5. 未验证项

- 真机 UI（Tauri webview 实际渲染、真实充放电切换时的 1s 刷新）：未验证，仅纯函数单测 + 离屏检查。
- 插电充电中（`Is Charging = 1` 且 `Time to Full Charge > 0`）的真机读数：本机测试时已充满（AC / 100% / Is Charged），充电 ETA 的真实键值仅靠单测与 Swift 读取的 IOPS 字典核对；未在低电量充电状态实拍。
- 外接电源但未充电的中间态（优化充电保电）：按 §1 归为 `discharging`，无真机样本。
- Windows / Linux：`battery.rs` 恒 `None`，未真机跑。
- 多块内置电池：沿用只读第一块（`break`），未处理多电池聚合。

## 6. 未做项

- 电池温度曲线 / 多电池枚举（S6 调研提到的扩展，未纳入本分项）。
- 电池健康新增字段（如设计循环次数）：未扩范围。
- 不新增 `drain_w` 字段（见 §1）。
