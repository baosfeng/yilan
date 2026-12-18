# M16.4 · 系统告警补齐：GPU 利用率 / 内存压力 / 网络断开 / SMART

> 来源：`docs/research/06-M16-监控深挖.md` §S12 剩余项（M16.2 已落 8 指标：cpu / memory / diskFree / thermal / swap / battery / gpuTemp / fanRpm，见 `docs/m16/sys-alerts.md`）。
> 分支 `m164/extra-alerts`；基于 main（已合入 M16.4 其他并行分项）。本轮只新增 4 个指标，不改旧 8 条语义。

## 0 定界

| 栏 | 内容 |
|---|---|
| 新增 | `yilan-platform::net::has_default_route`；`yilan-metrics::system::{SmartCache, spawn_smart_probe}`；UI 纯逻辑模块 `ui/src/lib/settings/alertRules.ts` + 测试 `alertRules.test.ts` |
| 修改 | `yilan-core::system_alert`（新指标 + Reading 两字段 + 文案）；`settings2::notify::system_alert`（4 条默认值）；`settings2::keys/{table,tests}.rs`；`apps/yilan-desktop/src/state.rs`（采样循环喂新读数）；`yilan-metrics/src/{lib,system}.rs`；`ui/src/lib/settings/{defaults,types,catalog}.ts`、`pages/NotificationsPage.svelte`、`search.test.ts` |
| 不碰 | 旧 8 指标的方向 / 阈值 / 旧键语义；`docs/28`、`docs/29`、`README.md`、`docs/03`、`docs/20`、`docs/m16/sys-alerts.md`；`MetricsSnapshot` 结构（SMART / 网络状态不进快照，走告警读数旁路，避免 UI 快照契约扩散） |

## 1 指标集合（新增 4 条，id 冻结）

| id | 名称 / 标题 | 方向 | 单位 | 快照 / 探针来源（None = 本帧拿不到，不触发） | 默认阈值 | 默认持续 | 默认 enabled | 默认回差 |
|---|---|---|---|---|---|---|---|---|
| `gpuUsage` | GPU 占用 / GPU 使用率偏高 | ≥ | % | `snapshot.gpu.usage * 100`（`gpu=None` 或非有限 → None） | 90 | 10s | **false** | 5 |
| `memoryPressure` | 内存压力 / 内存压力偏高 | ≥ | % | `snapshot.memory.pressure_percent`（None / 非有限 → None；与 Activity Monitor 同源） | 80 | 10s | **false** | 5 |
| `networkDown` | 网络连接 / 网络已断开 | ≥ | 布尔值（1=断开，0=正常） | `platform::net::has_default_route()` 取反；socket 创建/未知错误 → None | 1 | 10s | **false** | 0 |
| `smartStatus` | SMART 磁盘健康 / SMART 磁盘健康异常 | ≥ | 布尔值（1=Failing，0=Verified） | `DiskSmart.status`：Failing→1；Verified→0；Unknown / Unsupported → None | 1 | 10s | **false** | 0 |

- 默认全部关闭（沿用 M16.2「新增默认关」口径），旧 8 条保持原默认；方向为指标固有属性：4 条新指标均为 Above。
- 数值文案：`gpuUsage` / `memoryPressure` 带 `%`；`networkDown` 1→「断开」、0→「正常」；`smartStatus` 1→「异常」、0→「正常」。
- 布尔指标的正文单独定稿：
  - Triggered：`<标题>，已持续 <时长>（判定阈值：<format_value(threshold)>）`，例：`网络已断开，已持续 10 秒（判定阈值：断开）`、`SMART 磁盘健康异常，已持续 10 秒（判定阈值：异常）`。
  - Recovered：`<恢复标题>，告警解除`，例：`网络已恢复，告警解除`、`SMART 磁盘健康已恢复，告警解除`。
  - 标题：networkDown 触发「网络已断开」/ 恢复「网络已恢复」；smartStatus 触发「SMART 磁盘健康异常」/ 恢复「SMART 磁盘健康已恢复」。
- 恢复条件复用现有回差规则：networkDown / smartStatus 的 recover 默认 0，值从 1 回到 0（断开→正常 / Failing→Verified）即恢复。Unknown/Unsupported/探针失败是 None → 保持闩锁、不算恢复（传感器掉线不算恢复，沿用 M16.2）。

## 2 口径定义（可判定）

### 2.1 networkDown：无默认路由即断开

- 判定：`yilan-platform::net::has_default_route() -> Option<bool>`。Unix 上创建 `AF_INET` / `SOCK_DGRAM` socket，对 `1.1.1.1:53` 做 `connect()` 查路由表（UDP connect 不发任何包）；返回 0 → `Some(true)`（有默认路由）；`ENETUNREACH` / `EHOSTUNREACH` / `EADDRNOTAVAIL` / `ENETDOWN` → `Some(false)`（无默认路由 = 断开）；socket 创建失败或其他 errno → `None`（无法判定，跳过告警）。非 Unix 平台返回 `None`（本轮只在 macOS 验证）。
- 口径边界：看「是否有默认路由」，不是「能否访问互联网」。连着 Wi-Fi 但上不了外网（强制门户 / 上游断网）仍算有默认路由，不触发；VPN 改默认路由（utun）仍算在线。
- 读取位置：桌面采样循环每个 tick 在 `networkDown.enabled` 为 true 时才调用（关闭时 `Reading.network_down = None`，零额外系统调用）。连续时长由现有规则引擎的 `sustain` 负责。

### 2.2 smartStatus：只认 Failing，Unknown 不当正常也不当异常

- 读取：复用现有 `yilan_platform::disk::smart_status()`（macOS `diskutil info -plist /` 找 `ParentWholeDisk` 再查整盘，2s×2 超时；解析见 `yilan-core::parse_smart_status`）。`Verified` → 0；`Failing` → 1；`Unknown`（工具失败 / 超时 / 无字段）/ `Unsupported`（如外置盘不支持 SMART）→ None。不把 Unknown 当「正常」，也不当「异常」。
- 缓存：`diskutil` 单次最长 2s、两次调用，不能放进 1s 采样节拍。新增 `yilan_metrics::spawn_smart_probe() -> SmartCache`（独立线程立即采一次、之后每 60s 刷新；缓存类型 `Arc<Mutex<Option<DiskSmart>>>`）。桌面采样循环只在 `smartStatus.enabled` 首次为 true 时惰性启动该线程，此后每 tick 只读缓存；规则默认关时不跑 `diskutil`。
- 未验证：本机真机 SMART 读数为 `Verified`（§9）；未制造 Failing 现场；单元测试只用 `Reading` 合成 SmartStatus 序列。

## 3 规则模型与状态机（沿用 M16.2，不改旧行为）

- `AlertMetric::ALL` 8 → **12**（旧顺序不变，新 4 条按 gpuUsage / memoryPressure / networkDown / smartStatus 追加）。
- `AlertRule { metric, threshold, sustain_ms, cooldown_ms, enabled, recover }` 不变；方向由 `AlertMetric::direction` 决定。
- `Reading` 新增字段：`gpu_usage_percent: Option<f64>`、`memory_pressure_percent: Option<f64>`、`network_down: Option<bool>`、`smart_status: Option<SmartStatus>`。前两项由 `Reading::from_snapshot` 填（其余旧字段照旧）；后两项由桌面采样循环用 `with_network_down(Option<bool>)` / `with_smart_status(Option<SmartStatus>)` 链式填入，`Reading::default()` / `from_snapshot` 默认 None。
- `Reading::value(metric)`：gpuUsage / memoryPressure 取对应百分比（非有限→None）；networkDown `Some(true)→1.0`、`Some(false)→0.0`；smartStatus Failing→1.0、Verified→0.0、其余 None。
- 状态机（闩锁 / sustain / cooldown / 回差 / 缺数据不清闩锁 / 断档清计时）完全复用 M16.2 的 `AlertEngine::update`，不新增分支。Triggered / Recovered 沿用 `notify::deliver::deliver_alert`。
- 布尔指标（`is_binary()`）正文与 `format_value` 走专用分支；非布尔指标文案不变。

## 4 设置键（`notify.systemAlertRules.*`）

每条新指标 5 键：`<metric>.threshold`、`<metric>.sustain`、`<metric>.enabled`、`<metric>.recover`、`<metric>.cooldown`；新增 4×5 = **20 键**。

| 键前缀 | threshold 默认 / 范围 | recover 默认 / 范围 | sustain | enabled | cooldown |
|---|---|---|---|---|---|
| `notify.systemAlertRules.gpuUsage` | 90.0 / 10–100（fpct） | 5.0 / 0–100 | 10000 | false | 0 |
| `notify.systemAlertRules.memoryPressure` | 80.0 / 10–100（fpct） | 5.0 / 0–100 | 10000 | false | 0 |
| `notify.systemAlertRules.networkDown` | 1.0 / 0–1（f） | 0.0 / 0–1 | 10000 | false | 0 |
| `notify.systemAlertRules.smartStatus` | 1.0 / 0–1（f） | 0.0 / 0–1 | 10000 | false | 0 |

- `SystemAlertRules` 结构体新增 `gpu_usage / memory_pressure / network_down / smart_status`（serde camelCase + 逐字段 default），`Default` 与 `Normalize` 同步；`threshold(metric)` / `rules()` 覆盖 12 条。旧 JSON 缺新字段按整项默认（新 4 条 enabled=false）。
- 归一化：`threshold` 夹到上表范围（NaN → fallback）；`sustain ≤ 600000`；`recover` 夹到 0–recover_max（NaN → 0）；`cooldown ≤ 86400000`；`enabled` 原样。
- 键表：合并 main（进程网络 +2、菜单栏每指标模板 +1、sparkline 指标 +1）后 `KEYS` 186 → **206**（本轮 +20）；`CONTRACT_ROWS` 仍 **84** 行（全部新键仍由第 77 行 `notify.systemAlertRules.*` 通配覆盖，不新增行 / 无键行名单不变）；`keys/tests.rs` 的 `durations_use_millisecond_unit` 补 4 个 sustain + 4 个 cooldown。
- UI 同步：`ui/src/lib/settings/defaults.ts`（4 条默认值；`./events` 改 `./events.ts` 以便 node 测试直接导入 defaults）、`types.ts`（`SystemAlertRules` 4 字段）、`catalog.ts`（搜索条目补 4 条 → 合 main 后 `ITEMS` 102 → 106，`search.test.ts` 断言同步）、`mock.ts` 自动经 `defaultSettings()` 拿到（无独立清单，未另改）。

## 5 UI（`NotificationsPage.svelte`）

- 分组：`基础指标`（cpu / memory / diskFree / thermal）；`扩展指标（默认关闭）`（swap / battery / gpuTemp / fanRpm / gpuUsage / memoryPressure）；`网络与磁盘健康（默认关闭）`（networkDown / smartStatus）。卡片 meta 改「基础 4 条 + 扩展 8 条」。
- 布尔指标（networkDown / smartStatus）不显示阈值 Slider 与回差 Stepper（阈值恒为 1、回差恒为 0 语义），改为一行判定说明（「无默认路由时触发」/「状态为 Failing 时触发」）；仍显示开关与持续时长 Stepper。键仍在设置里可读写。
- 规则清单一律来自新增纯逻辑模块 `ui/src/lib/settings/alertRules.ts`（`ALERT_RULES` / `ALERT_GROUPS` / `alertRulesInGroup`），`NotificationsPage.svelte` 只渲染；纯逻辑测试 `alertRules.test.ts` 校验 12 条规则 id 与 `defaultSettings().notify.systemAlertRules` 的键一一对应、分组完整、默认值与 core 契约一致、仅布尔指标 binary。
- 不换肤、不新造风格：复用现有 Card / Row / Switch / Slider / Stepper 与 `.alert-label` 样式；未改任何 CSS 规则。

## 6 实现落点（file:line）

| 文件 | 落点 |
|---|---|
| `crates/yilan-core/src/system_alert/mod.rs` | `AlertMetric` 枚举 / `ALL: [AlertMetric; 12]` :20–55；文案 / `format_value` / `is_binary` :132–149；`Reading` 新字段 :238；`from_snapshot`（gpuUsage / memoryPressure）:263；`with_network_down` :322；`with_smart_status` :328；`value` :333；`smart_status_value` :353；`body` 布尔分支 :388；`boolean_text` :542 |
| `crates/yilan-core/src/system_alert/tests.rs` | `assert_lifecycle` 辅助；`gpu_usage_lifecycle...` :55、`memory_pressure_lifecycle...` :65、`network_down_lifecycle...` :75、`smart_status_lifecycle...` :85、`new_metrics_missing_readings_never_fire` :100、`binary_readings_map_to_zero_or_one` :144；原有 `reading_from_snapshot...` / `hit_text...` / `metric_ids...` 扩展 |
| `crates/yilan-core/src/settings2/notify/system_alert.rs` | 默认值函数 :96–110；`SystemAlertRules` 新字段 :120；`threshold()` :189；`Normalize` :207；测试扩展 |
| `crates/yilan-core/src/settings2/keys/table.rs` | 新 20 键 :598–740（`KEYS.len()` 仍为常量数组，`KEYS` 定义 :51） |
| `crates/yilan-core/src/settings2/keys/tests.rs` | 计数 186→206 :20–21；时长断言补 8 项 :272–279 |
| `crates/yilan-platform/src/net.rs` | `has_default_route` :36（Unix UDP connect 查路由 / errno 映射）；非 Unix :69；真机探测测试 :106 |
| `crates/yilan-metrics/src/system.rs` | `SmartCache` :21；`SMART_INTERVAL` 60s；`spawn_smart_probe` :230 |
| `crates/yilan-metrics/src/lib.rs` | 导出 `spawn_smart_probe` / `SmartCache` :20 |
| `apps/yilan-desktop/src/state.rs` | SMART 惰性启动 :245–253；默认路由按需探测 :254–259；`Reading::from_snapshot(...).with_network_down(...).with_smart_status(...)` :260–262；保留 debug selftest 分流 :264–269 |
| `ui/src/lib/settings/alertRules.ts` | `AlertRuleId` :6；`ALERT_GROUPS` :8；`ALERT_RULES`（12 条）:25；`alertRulesInGroup` :41 |
| `ui/src/lib/settings/pages/NotificationsPage.svelte` | 引入 alertRules :12；分组渲染 :154–156；布尔指标固定说明 / 阈值滑杆分支 :169–181；回差分支 :197–209 |
| `ui/src/lib/settings/defaults.ts` | `EVENTS` 导入 `.ts` :3；4 条默认值 :100–103 |
| `ui/src/lib/settings/types.ts` | `SystemAlertRules` 4 字段 :266–269 |
| `ui/src/lib/settings/catalog.ts` | 4 条搜索项 :140–143 |
| `ui/src/lib/settings/alertRules.test.ts` | 3 条 UI 纯逻辑测试 |
| `ui/src/lib/settings/search.test.ts` | `ITEMS.length` 102→106 :44 |

## 7 测试与验收

- 核心（`yilan-core::system_alert`）：4 个新指标各 1 条合成序列「正常不触发 → 连续越线满 sustain 触发 → 闩锁 / 冷却内不重复 → 恢复发 Recovered → 冷却满后再次越线再触发」；None（无 GPU / 无压力读数 / 探针失败 / SMART Unknown 与 Unsupported）不触发；`from_snapshot` 的 gpuUsage / memoryPressure 与 None；布尔文案 / format_value 冻结。
- 设置（`settings2::notify::system_alert`）：新 4 条默认值（关 / 阈值 / 回差）；`rules()` 长度 12；局部对象缺新字段回落默认；归一化 clamp（含 NaN）。
- 键表（`settings2::keys::tests`）：`KEYS.len()==206`、总键数 206；时长列表补 8 项；每键默认与模型默认一致（自动覆盖新 20 键）。
- 平台：`yilan-platform::net` 新增真机调用测试（`has_default_route().is_some()`）；现有测试全绿。
- 桌面：`cargo test -p yilan-desktop --lib alert`（通知层节流键测试，确认 desktop 测试目标编译且通过）。
- UI：`pnpm --dir ui check`、`pnpm --dir ui test`（171 passed，含 `alertRules.test.ts` 3 条）、`pnpm --dir ui build`。
- 门禁：`cargo test -p yilan-core system_alert`、`cargo test -p yilan-core settings2`、`cargo test -p yilan-platform net`、`cargo test -p yilan-desktop --lib alert`、`cargo ck`、`cargo lint`、`cargo fmt --all -- --check`。真实 exit code / passed 数见 §9。

## 8 未验证 / 未做 / 风险

- 未验证（未做真机）：
  - 未在真机上等真实 GPU 高占用 / 内存压力高 / 断网 / 坏盘触发告警，全部为合成 `Reading` 序列。
  - SMART：本机真机自检读到 `{"status":"verified","device":"disk3"}`（§9），只验证 Verified → 0 的读取路径；未制造 Failing 现场，未验证 `diskutil` 超时 / 无权限路径（代码路径 Unknown → None → 不触发）。
  - 网络断开：`has_default_route` 在 macOS 真机验证返回 `Some(_)`（有默认路由）；未真机拔网线 / 关 Wi-Fi 验证 `ENETUNREACH → Some(false)` 分支（该分支由 errno 映射代码锁定，无单测）。非 macOS 平台返回 None（不告警），未在 Windows / Linux 验证。
  - 未启动真机 GUI 检查设置页截图（只做 svelte-check / 单测 / build）；未做截图级视觉验收。
- 未做：
  - 未在 `SystemOverview.svelte` 新增展示（本任务只接告警；概览页既有 GPU / 压力展示已存在）。
  - 每规则独立 `cooldown` 仍只在键 / 默认值生效，UI 不单独暴露（沿用 M16.2）。
  - networkDown 不区分「有默认路由但无 Internet」；不探测 DNS / HTTP。
  - SMART 探针线程启动后每 60s 刷新；关闭规则后线程不退出（进程生命周期内保留，重启后不再启动）——可接受的小代价。
  - `docs/m16/sys-alerts.md` 里「SMART / 网络断开 / GPU 利用率本轮不做」的历史表述不回改，以本文件为准（lead 收口统一回写 docs/28、29）。

## 9 验收记录（2026-12-18，本 worktree）

| 命令 | 真实结果 |
|---|---|
| `cargo ck` | exit 0（`Finished dev profile ... in 7.23s`） |
| `cargo test -p yilan-core system_alert` | exit 0：30 passed, 0 failed（其中 `system_alert::tests::` 22 条、`settings2::notify::system_alert::tests::` 5 条 + 3 条名称命中） |
| `cargo test -p yilan-core settings2` | exit 0：115 passed, 0 failed |
| `cargo test -p yilan-platform net` | exit 0：9 passed, 0 failed, 1 ignored |
| `cargo test -p yilan-desktop --lib alert` | exit 0：1 passed, 0 failed |
| `YILAN_DUMP_SENSORS=1 cargo test -p yilan-metrics dump_acceptance_readings -- --nocapture` | exit 0：1 passed；`SMART {"status":"verified","device":"disk3"}` |
| `cargo lint` | exit 0（`Finished dev profile ... in 23.63s`） |
| `cargo fmt --all -- --check` | exit 0 |
| `pnpm --dir ui check` | exit 0：`svelte-check found 0 errors and 0 warnings` |
| `pnpm --dir ui test` | exit 0：171 tests, 171 pass, 0 fail（含新增 `alertRules.test.ts` 3 条） |
| `pnpm --dir ui build` | exit 0（`✓ built in 3.82s`） |

备注：`cargo test -p yilan-core system_alert` 的 30 条包含 `settings2::notify::tests::system_alert_*` 名称命中的 3 条既有测试；新指标核心测试为 4 条生命周期序列 + 缺读数 / 布尔映射 / 文案与快照断言扩展。

合并备注：以上为合入 main 最新（`ca9de7f`，含标注气泡 / Token 定价 / 菜单栏每指标等）后的重跑结果；自动合并 `keys/table.rs`、`state.rs`、`defaults.ts`、`types.ts`、`catalog.ts` 无冲突，先后两轮合并均只需手工解决 `keys/tests.rs`（最终 186→206）与 `search.test.ts`（最终 102→106）两处计数冲突。
