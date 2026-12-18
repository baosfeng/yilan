# M16.2 · 系统告警规则细化 + 旧告警键清理契约

> 来源：`docs/research/06-M16-监控深挖.md` §S12 + §S8 旧键部分。分支 `m16/sys-alerts`，基线 `614fd5a`。
> 范围：`yilan-core::system_alert`、`settings2::notify::system_alert`、键表/契约行、桌面告警循环与投递、设置页通知段。

## 1 指标集合（8 条，id 冻结）

| id | 名称 / 标题 | 方向 | 单位 | 快照来源（None = 本帧拿不到） | 默认阈值 | 默认持续 | 默认 enabled | 默认回差 |
|---|---|---|---|---|---|---|---|---|
| `cpu` | CPU 占用 / CPU 持续偏高 | ≥ | % | `snapshot.cpu`（非有限→None） | 90 | 10s | true | 0 |
| `memory` | 内存占用 / 内存占用持续偏高 | ≥ | % | `mem_ratio()`（`mem_total==0`→None） | 90 | 10s | true | 0 |
| `diskFree` | 根卷剩余 / 磁盘剩余不足 | ≤ | % | `snapshot.disk`（`total==0`→None） | 10 | 10s | true | 0 |
| `thermal` | SoC 温度 / SoC 温度偏高 | ≥ | ℃ | `thermal.cpu_temp_c` | 95 | 10s | true | 0 |
| `swap` | 交换空间占用 / 交换空间占用偏高 | ≥ | % | `memory.swap_used_bytes / swap_total_bytes`（两者皆 Some 且 total>0） | 80 | 10s | **false** | 5 |
| `battery` | 电池电量 / 电池电量偏低 | ≤ | % | `snapshot.battery.percent`（无电池→None） | 20 | 10s | **false** | 5 |
| `gpuTemp` | GPU 温度 / GPU 温度偏高 | ≥ | ℃ | `snapshot.sensors` 中 category=Gpu 且 kind=Temperature 的有效读数取最大 | 95 | 10s | **false** | 5 |
| `fanRpm` | 风扇转速 / 风扇转速偏低 | ≤ | RPM | `snapshot.sensors.fans` 中有效 rpm 取最小（任一路停转即算）；无风扇→None | 100 | 10s | **false** | 100 |

- 平台差异：不新增平台调用；全部只用既有 `MetricsSnapshot` 真值。传感器探针打不开 / 台式机无电池 / 无 swap → 对应项 `None`，不触发、不把缺失当 0。
- 明确不做：SMART 告警（快照无该字段）、网络断开、GPU 利用率 / 功耗 / 内存压力告警。
- 方向为指标固有属性：`diskFree / battery / fanRpm` 为 Below，其余 Above。数值文案：温度 `℃`、风扇 `N RPM`、其余 `%`。

## 2 规则模型与状态机（`yilan-core::system_alert`）

`AlertRule { metric, threshold, sustain_ms, cooldown_ms, enabled, recover }`：`new(..)` 默认 `enabled=true, recover=0.0`（旧行为不变）；`with_enabled(bool)` / `with_recover(f64)` 链式覆盖。

- 越线：Above `value >= threshold`；Below `value <= threshold`（边界包含，沿用旧口径）。
- 恢复（回差）：Above `value < threshold - recover`；Below `value > threshold + recover`；`recover<=0` 时退化为「不再越线即恢复」。`recover` 非有限或负值按 0 处理。
- `enabled=false`：整条跳过并清空本条状态（不触发、不发恢复）。
- 缺读数 `None`：中断连续计时，但**不**解除闩锁、不算恢复（传感器掉线不是恢复）。
- 采样间隔 > `MAX_GAP_MS(5000ms)` 或时间回退：清全部连续计时，保留闩锁与冷却记账。
- 状态机：连续越线满 `sustain_ms` 且距上次触发满 `cooldown_ms` → 触发一次并闩锁；闩锁期间不重复；读数满足恢复条件 → 解除闩锁、清连续计时、产出一条 **Recovered** 通知；恢复后再次越线重新数满持续时长并受冷却期约束。
- 回差带内（已越线触发、但未满足恢复条件）：保持闩锁，不重复触发；若回落到阈值内但未越过回差带，仅中断连续计时，仍保持闩锁。
- `AlertHit` 新增 `kind: AlertKind::{Triggered, Recovered}`；触发文案不变；恢复文案：Above `「<名称> <值>，已回落至阈值 <阈值> 以下，告警解除」`，Below `「<名称> <值>，已回升至阈值 <阈值> 以上，告警解除」`，标题 `<名称>已恢复`。

## 3 设置键（`notify.systemAlertRules.*`）

每条指标 5 键：`<metric>.threshold`、`<metric>.sustain`（ms，0–600000）、`<metric>.enabled`（bool）、`<metric>.recover`（回差，同阈值单位）、`<metric>.cooldown`（ms，**0 = 沿用全局 `cooldown`**，>0 = 本条独立冷却，上限 24h）；全局 `notify.systemAlertRules.cooldown`（默认 300000ms）保留。

- 旧 4 条：`enabled=true`、`recover=0`、`cooldown=0`，与 M13.5 行为完全一致。新 4 条：`enabled=false`、`recover` 见 §1、`cooldown=0`。
- serde：`AlertThreshold` 新增字段均带默认（`enabled=true`、`recover=0.0`、`cooldown=0`）；旧 JSON 缺字段仍按旧语义启用。注意：手写局部对象缺 `enabled` 会按 `true` 补齐（兼容旧配置）；新指标要显式写 `enabled:false` 或整项缺省。
- 归一化：`threshold` 范围 cpu/memory/swap 10–100、diskFree 1–100、thermal/gpuTemp 30–120、battery 0–100、fanRpm 0–10000、默认值见 §1；`sustain ≤ 600000`；`recover` 夹到 0–100（温度 0–90、风扇 0–10000），NaN→0；`cooldown ≤ 86400000`；`enabled` 原样。
- 键表：每指标新增 `enabled`、`recover`、`cooldown` 3 键（共 +24），删除 3 个旧键；`KEYS` 139 → **168**；`CONTRACT_ROWS` 仍 78 行，第 12 行标题改为「菜单栏超限告警（已迁移至系统告警）」、keys 置空并入无键行名单。`defaults.ts` / `types.ts` / `rows.rs` / `table.rs` 同步。

## 4 旧键迁移与清理（`menuBar.alertsEnabled/cpuAlert/memoryAlert`）

- 从 `MenuBarSettings` 模型、键表、契约行、`defaults.ts`、`types.ts` 删除 3 个旧键；保存后的 settings.json 不再出现它们。
- 读取旧文件（`SettingsV2::from_value`）时先看原始 JSON：仅当 `menuBar.alertsEnabled == true` 时做 opt-in 映射 —— `cpu.enabled = menuBar.cpuAlert == true`、`memory.enabled = menuBar.memoryAlert == true`；其余情况（旧默认全 false 或未写）**不动**新规则默认，保证旧 4 条默认行为不变。旧字段随后被 serde 忽略，下次写入即消失；迁移幂等。
- 无旧值证据时不做反向关闭（旧键本无消费方、无控件，默认 false）。

## 5 桌面投递与 UI

- `state.rs`：引擎 `update()` 返回 Triggered 与 Recovered 两类 hit，均走 `notify::deliver::deliver_alert`（同一 `SystemAlert` 事件偏好/声音/权限）；日志区分「命中 / 恢复」。自检 selftest 补新 Reading 字段。
- 节流键：触发 `systemAlert:<metric>`（不变）；恢复 `systemAlert:<metric>:recover`（不与触发共享 60s 窗口）。通知层 60s 同键 / 每小时 20 条兜底仍生效（沿用 `SystemAlert` 事件 throttle），可能吞掉极短时间内的重复恢复提醒。
- `NotificationsPage.svelte`：分「基础指标」「扩展指标（默认关闭）」两组；每行提供开关（Switch）、阈值 Slider、持续 Stepper；新指标标注数据来源（Swap 来自 swap 真值、电池需有电池、GPU 温度/风扇来自传感器快照，拿不到跳过）与回差 Stepper。
- 旧 4 条与新 4 条共用全局冷却期输入；每规则独立 cooldown 仅经设置键/默认值生效，UI 本轮不单独暴露。

## 6 测试与验收

- 核心：合成 `Reading` 序列覆盖每条新指标（swap/battery/gpuTemp/fanRpm）「不触发→持续越线触发→冷却内不重复→回落复位→再触发」；回差、enabled=false、恢复事件文案；旧 4 条既有回归测试全绿；`Reading::from_snapshot` 对 swap/battery/GPU 传感器/风扇取值的 None 与真值断言。
- 设置：默认值、部分对象回退、归一化、per-rule cooldown 覆盖/继承、rules() 的 enabled/recover。
- 键表：计数 168、无键行新增 12、时长单位列表补新 cooldown/sustain、模型默认值逐键一致。
- 迁移：旧 JSON 三键（enabled=true 时映射；false/缺省时不改默认），输出不再含旧键，二次解析幂等。
- 门禁：`cargo test -p yilan-core system_alert`、`cargo test -p yilan-core settings2`、desktop 告警相关测试、`cargo ck`、`cargo lint`、`cargo fmt --all -- --check`；UI `svelte-check` / `node --test` / `vite build`。真实 exit code 记录在交付回报。

## 7 未验证 / 风险 / 不做

- 未在真机 GUI 操作设置页（仅类型检查 / 构建 / 单测）；未用真实传感器制造 GPU 高温/风扇停转/低电量现场，仅快照合成。
- GPU 温度取「Gpu 分类温度传感器最大值」、风扇取「全部风扇最小 rpm」，多风扇机型任一路低速即可能触发（默认关）；命名依赖 `sensor_category` 既有规则。
- 每规则独立 cooldown 不在 UI 暴露；通知层节流可能延迟/吞掉 60s 内的恢复提醒（沿用现有体系，不新增事件类型）。
- SMART / 网络断开 / GPU 利用率告警本轮不做；`docs/26`、`docs/27` 中旧键的核对结论以本文件为准（历史文档不回改）。
## 8 验证记录（2026-12-18，本 worktree）

- `cargo test -p yilan-core system_alert` exit 0：24 passed（含 swap/battery/GPU 温度/风扇、回差、恢复、旧 4 条回归、快照取值）。
- `cargo test -p yilan-core settings2` exit 0：108 passed（含默认值、归一化、per-rule cooldown、旧键迁移）。
- `cargo test -p yilan-core --lib` exit 0：662 passed；`cargo test -p yilan-desktop --lib` exit 0：136 passed（2 ignored）；`cargo test -p yilan-desktop alert` exit 0。
- `cargo ck` exit 0；`cargo lint` exit 0；`cargo fmt --all -- --check` exit 0。
- UI（软链依赖直跑二进制）：`svelte-check --tsconfig ./tsconfig.json` exit 0（0 errors/0 warnings）；`node --test "src/lib/**/*.test.ts"` exit 0（110 passed）；`vite build` exit 0。
- 未启动真机 GUI 截图；未在真实传感器/电池/swap 上等阈值触发（只用合成快照与单测）。
