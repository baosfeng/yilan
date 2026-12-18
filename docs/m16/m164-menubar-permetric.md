# M16.4 · 菜单栏每指标模板 + sparkline 指标可选（S8）

> 分支 `m164/menubar-permetric`（基线 `main@455f451`）· 调研依据：`docs/research/06-M16-监控深挖.md` §S8。
> 本任务只做 S8 剩余项里的「每指标模板」与「sparkline 指标可选」；多托盘项按任务不做。
> write scope：`crates/yilan-core/src/menubar.rs`、`crates/yilan-core/src/settings2/{general.rs,keys/{table.rs,rows.rs,tests.rs}}`、`apps/yilan-desktop/src/state.rs`、`ui/src/lib/settings/{defaults.ts,types.ts,catalog.ts,pages/GeneralPage.svelte,search.test.ts}`、本文件。
> 不改 `docs/28`、`docs/29`、README、`docs/03`、`docs/20`；不改 store schema（`LATEST_SCHEMA_VERSION` 仍 10）；不改 `ui/src/lib/settings/mock.ts`（无显式菜单栏字段，由 `defaultSettings()` + localStorage 深合并派生）。

## 1. 语义定稿

### 1.1 每指标模板 `menuBar.metricTemplates`

- **数据形状**：JSON 对象 map，key = 指标 id（`MetricId` 的 17 个白名单之一），value = 模板串。默认 `{}`（全部走全局模板）。
- **归一化**（core `normalize_metric_templates`，同时被 `MenuBarSettings::normalize` 与渲染层调用）：
  - key 不在 17 指标白名单 → 整条丢弃；
  - value `trim` 后为空 → 整条丢弃（= 清空该项模板，回退全局模板）；
  - value `trim` 后超过 **64 个 Unicode 字符** → 整条丢弃（不截断）；
  - 通过的值按 `trim` 后的文本保存，key 规范化为 `MetricId::as_str()`。
- **消费**：`render_title_with` 对每个有效启用指标（`effective_enabled` = `menuBar.metrics` 顺序 + `showsCPU` 注入的 CPU）逐项判断：该 id 有合法模板 → 用模板渲染；否则走原有 `format_metric_styled`（全局 template/density/labelStyle/customLabels 全不变）。
  - per-metric 模板优先于全局 `template`（default / minimal / custom 均适用）：该项由模板自己决定标签与单位怎么写；未设置模板的项仍按全局 template 口径。
  - 密度（项间分隔符）、布局（twoLine 均衡拆分）与 `showsCPU` 不受影响，仍在拼接层生效。
- **占位符白名单**（唯一四个；只做字面替换，无格式串 / 表达式 / 条件 / 宽度小数）：

| 占位符 | 替换为 | 说明 |
|---|---|---|
| `{label}` | 自定义前缀优先：`customLabels[id]`（trim 非空）→ 否则内置 full 标签（↓ ↑ Σ CPU MEM）→ 否则空串 | 不受全局 template=minimal/custom 的标签处理影响 |
| `{labelShort}` | 内置 compact 标签：↓ ↑ Σ C M；无内置标签 → 空串 | 不读 `customLabels` |
| `{value}` | 数值主体（不含单位）：如 `12.5` / `1.50` / `12` / `800` | 缺失时不走模板，整项为 `—` |
| `{unit}` | 单位尾段，保留原格式前导空格：如 ` K/s` / ` M` / `%` / ` B`；缺失为空串 | 与 `{value}` 直接拼接即旧格式 `12.5 K/s` / `1.50 M` / `12%` |

- **未知占位符**：`{foo}`、`{CPU}`、`{}` 等不在白名单的 `{...}` 原样保留（含花括号）；未闭合的 `{` 原样输出；替换结果不再递归扫描（`customLabels` 里写了 `{value}` 也不会二次展开）。
- **数据缺失**：当该指标数值为 `—`（`metric_value == MISSING`）时，整项固定输出 `—`（不套模板，不显示模板里的标签/符号）。
- **默认行为不变**：`metricTemplates == {}` 时 `render_title_with` 的输出与改动前逐字节相同；`render_title_styled` / `render_title` 旧入口仍用空 map。
- 示例：`cpu` 的模板 `{label} {value}{unit}`（labelStyle=full）→ `CPU 12%`；`{labelShort}:{value}{unit}` → `C:12%`；`[{labelShort}] {value}` → `[C] 12`；缺数据的 `load` 模板随意 → `—`；未设置模板的 `downlink` 仍按全局 → `↓12.5 K/s`。

### 1.2 sparkline 指标选择 `menuBar.sparklineMetric`

- **取值**：`auto` + 17 个指标 id（`MetricId::ALL` 顺序），默认 `auto`。core 常量 `SPARKLINE_SELECTIONS`（单一真源，keys 表直接引用）。
- **归一化**：`one_of`（trim + 大小写不敏感）；非法值 → `auto`。
- **`auto`（现逻辑不变）**：在有效启用指标（含 `showsCPU` 注入）中按 `cpu` → `memory` → `downlink` 取第一个。
- **显式选择某个指标 id**：直接用该指标，**不受** `menuBar.metrics` / `showsCPU` 限制（它是 sparkline 的独立选择）。
- **序列来源**：桌面 `Histories` 每 tick 对 `MetricId::ALL` 记录 `core::menubar::sparkline_value(id, snap)` 返回的值（最多 24 点，`HISTORY_LEN`）；返回 `None` 的指标不记录（不写假 0）。序列不足 2 点 → 不画 sparkline（既有门槛），若此前在显示则恢复原托盘图标。
- **值映射**（`sparkline_value`，只用于趋势，尺度不影响画线）：

| 指标 id | 取值 | 缺失条件 |
|---|---|---|
| downlink / uplink | `network.rx_rate` / `network.tx_rate` | `network == None` |
| todayTotal | `today_rx + today_tx`（当日累计，字节） | `network == None` |
| weekTotal | `None` | 尚未采集周累计（不伪造） |
| cpu | `snap.cpu`（0..=1） | — |
| gpu | `gpu.usage`（0..=1） | `gpu == None` |
| memory | `snap.mem_ratio()` | — |
| pressure | `memory.pressure_percent`（0..=100） | `None` |
| disk | 磁盘空闲百分比 `(total - used) / total * 100`（与菜单栏「磁盘空闲」同向） | `disk == None` 或 `total == 0` |
| temp | `thermal.cpu_temp_c` | `thermal == None` 或字段 `None` |
| power | `thermal.gpu_power_w`（现有唯一功耗读数） | 同上 |
| wifi | `network.wifi.rssi`（dBm，越近 0 越强） | `network`/`wifi` 为 `None` |
| battery | `battery.percent`（0..=100） | `battery == None` |
| load | `load.one` | — |
| tokenToday / token7d / cacheHitRate | `None` | 快照不含 token 聚合（不伪造） |

- 非有限值（NaN/Inf）不记录。

### 1.3 `RenderOptions` / 旧入口

- `RenderOptions` 新增 `metric_templates: &'a BTreeMap<String, String>` 与 `sparkline_metric: &'a str`；桌面 `state.rs` 从 `current.menu_bar.metric_templates` / `.sparkline_metric` 填入。
- 新入口 `sparkline_metric_for(config, options) -> Option<MetricId>`：显式 17 指标 id → `Some(id)`（不受 `menuBar.metrics` / showsCPU 限制）；`auto` / 未知 / 空 → `sparkline_metric_with(config, options.shows_cpu)`（旧逻辑）。
- 旧入口 `render_title_styled` / `render_title` / `sparkline_metric` / `sparkline_metric_with` 保留：等价于空 `metric_templates` / `auto`。

## 2. 契约表

### 2.1 设置键（KEYS 182 → 184，CONTRACT_ROWS 84 → 85；schema 不变 = 10）

| 键 | 类型 | 默认 | 范围 / 枚举 | 段 | 行 |
|---|---|---|---|---|---|
| `menuBar.metricTemplates` | Map | `{}` | key ∈ 17 指标 id；value ≤ 64 chars，trim 空丢弃 | General | 9（并入「逐项自定义前缀 / 每指标模板」） |
| `menuBar.sparklineMetric` | Enum | `auto` | `auto` + 17 指标 id（见 §1.2） | General | 85（新行「菜单栏 sparkline 指标（M16.4）」） |

- `rows.rs`：第 9 行标题改为「逐项自定义前缀 / 每指标模板」，keys 加 `menuBar.metricTemplates`；末尾新增第 85 行。
- `keys/tests.rs`：`KEYS.len() == 184`、`CONTRACT_ROWS.len() == 85` 与注释同步；新增枚举白名单断言。

### 2.2 设置模型（`crates/yilan-core/src/settings2/general.rs` `MenuBarSettings`，serde camelCase）

| 字段 | 类型 | 默认 | 归一化 |
|---|---|---|---|
| `metricTemplates` | `BTreeMap<String, String>` | `{}` | `normalize_metric_templates`（未知 key / 空白 / 超 64 chars 丢弃，value trim） |
| `sparklineMetric` | `String` | `"auto"` | `one_of(&SPARKLINE_SELECTIONS, "auto")` |

### 2.3 core `yilan_core::menubar` 纯函数

```rust
pub const METRIC_TEMPLATE_MAX_CHARS: usize = 64;
pub const SPARKLINE_AUTO: &str = "auto";
pub const SPARKLINE_SELECTIONS: [&str; 18];             // auto + MetricId::ALL 顺序
pub struct MetricParts { pub value: String, pub unit: String }
pub fn normalize_template(raw: &str) -> Option<String>
pub fn normalize_metric_templates(raw: &BTreeMap<String, String>) -> BTreeMap<String, String>
pub fn render_metric_template(template: &str, label: &str, label_short: &str, value: &str, unit: &str) -> String
pub fn sparkline_value(id: MetricId, snap: &MetricsSnapshot) -> Option<f32>
pub fn sparkline_metric_for(config: &MenubarConfig, options: &RenderOptions) -> Option<MetricId>
// RenderOptions 新增字段：metric_templates: &'a BTreeMap<String, String>、sparkline_metric: &'a str
```

- `metric_value` 改为由内部 `metric_parts`（value + unit）拼接，旧输出逐字节不变。

### 2.4 桌面（`apps/yilan-desktop/src/state.rs`）

- `RenderOptions` 填 `metric_templates` / `sparkline_metric`；sparkline 改调 `sparkline_metric_for(&config, &options)`。
- `Histories` 改为按 `MetricId` 存序列的 map（`{ series: BTreeMap<MetricId, Vec<f32>> }`），`record` 遍历 `MetricId::ALL` 用 `sparkline_value` 取当前值，`series()` 缺失返回空切片。

### 2.5 UI（`ui/src/lib/settings`）

- `types.ts`：`MenuBarSettings` 加 `metricTemplates: Record<string, string>`、`sparklineMetric: string`。
- `defaults.ts`：`defaultSettings().menuBar` 加 `metricTemplates: {}`、`sparklineMetric: "auto"`；导出 `MENU_TEMPLATE_MAX_CHARS = 64` 与 `SPARKLINE_OPTIONS`（`auto` 自动 + `METRICS` 的 17 项）。
- `catalog.ts`：通用页新增两项索引（「逐指标模板」anchor `menubarMetricTemplates`、「sparkline 指标」anchor `menubarSparkline`）；`search.test.ts` 的 `ITEMS.length` 97 → 99。
- `pages/GeneralPage.svelte`：菜单栏卡片新增
  - 「逐指标模板」Row（anchor `menubarMetricTemplates`，带已设置计数）+ 与自定义前缀同款的 `prefix-list` 网格（仅对当前勾选指标，`maxlength=64`，placeholder `{label} {value}{unit}`，onchange → `patch({ menuBar: { metricTemplates: { [id]: value } } })`）；留空即清空 = 回退全局模板。
  - 「sparkline 指标」Row（anchor `menubarSparkline`）+ `Select`（`auto` + 17 指标），onchange → `patch({ menuBar: { sparklineMetric: value } })`；hint 写明未采集的指标不画 sparkline。
- `mock.ts` 无显式菜单栏字段，默认值由 `defaultSettings()` 派生、旧 localStorage 深合并补齐，无需改动。

## 3. 实现落点

- **core 纯逻辑** `crates/yilan-core/src/menubar.rs`
  - 常量 :27-52（`METRIC_TEMPLATE_MAX_CHARS = 64`、`SPARKLINE_AUTO`、`SPARKLINE_SELECTIONS` 18 项：auto + 17 指标）；`MetricId` 派生加 `PartialOrd, Ord` :54（桌面 `Histories` 的 `BTreeMap<MetricId, _>` 需要）。
  - `RenderOptions` 新字段 :187-199（`metric_templates` / `sparkline_metric`）。
  - `MetricParts` :260、`metric_parts` :314；`missing_parts` :265、`split_bytes_unit` :273、`percent_parts` :286、`rate_parts` :300；`metric_value` :251 改为 `{value}{unit}` 拼接（旧输出逐字节一致）。
  - `normalize_template` :345、`normalize_metric_templates` :354、`render_metric_template` :366、`format_metric_template` :402。
  - `render_title_with` :482：每项先查 `metric_templates`（`normalize_template` 过滤），命中 → `format_metric_template`（缺失固定 `—`），未命中 → 原 `format_metric_styled`（全局 density/layout/labelStyle/customLabels 原逻辑）。
  - `sparkline_metric_for` :560（显式 id → `MetricId::parse`；auto/未知/空 → 旧 `sparkline_metric_with` :551）、`sparkline_value` :569（17 指标 → 快照值，缺失 None，过滤非有限）。
  - 单测 :1137 / :1165 / :1188 / :1251 / :1259 / :1287（新增 6 条）；`EMPTY_TEMPLATES` / `templates()` :713-721、`base_options` :962 补 `metric_templates` / `sparkline_metric` 字段；原 16 条 menubar 单测断言未改，全部通过。
- **设置模型** `crates/yilan-core/src/settings2/general.rs`：`use` :7、`metric_templates` :73、`sparkline_metric` :75、默认 :99-100、归一化 :122-123（`normalize_metric_templates` + `one_of(&SPARKLINE_SELECTIONS, "auto")`）；单测 :361 / :382。
- **键表** `crates/yilan-core/src/settings2/keys/table.rs`：`SPARKLINE_METRICS`（引用 core 常量，单一真源）:15、`menuBar.metricTemplates` :64、`menuBar.sparklineMetric` :66-72（Enum 18 项、默认 auto、row 85）。
- **契约行** `crates/yilan-core/src/settings2/keys/rows.rs`：第 9 行 :45-51（标题「逐项自定义前缀 / 每指标模板」，keys 加 `menuBar.metricTemplates`）、新增第 85 行 :427-432（`menuBar.sparklineMetric`，General）。
- **键测试** `crates/yilan-core/src/settings2/keys/tests.rs`：KEYS 184 :17-25、CONTRACT_ROWS 85 :96-103、新断言 :230-246（Map 默认 / Enum 白名单 == `SPARKLINE_SELECTIONS` / 默认 auto / row 85）。
- **桌面渲染** `apps/yilan-desktop/src/state.rs`：`use std::collections::BTreeMap` :5、`RenderOptions` 新字段 :148-149、`sparkline_metric_for` :155、`Histories { series: BTreeMap<MetricId, Vec<f32>> }` :244-263（`record` :252 遍历 `MetricId::ALL` 调 `sparkline_value`；`series` :261 缺失返回 `&[]`）。
- **1s 内生效路径**（既有机制 + 新字段）：`settings:changed` 事件在 `payload.contains("menuBar")` 时 `wake_tx.try_send(())`（state.rs :46-57）→ 采样循环 `wake_rx.try_recv()` 后 `settings.current()`（:82-84）→ 新 `RenderOptions`（:142-150）→ `render_title_with`（:152）→ `set_tray_title`（:199）。
- **UI**
  - `ui/src/lib/settings/defaults.ts`：`MENU_TEMPLATE_MAX_CHARS = 64` :27-28、`SPARKLINE_OPTIONS`（auto + 17 项）:30-34、默认 `metricTemplates: {}` / `sparklineMetric: "auto"` :118-119。
  - `ui/src/lib/settings/types.ts` :49-52：`metricTemplates: Record<string, string>`、`sparklineMetric: string`。
  - `ui/src/lib/settings/catalog.ts` :72-73：新增「每指标模板」`menubarMetricTemplates`、「菜单栏 sparkline 指标」`menubarSparkline`；`search.test.ts` :43：`ITEMS.length` 97 → 99。
  - `ui/src/lib/settings/pages/GeneralPage.svelte`：import :12、`templateCount` :87-89、`setMetricTemplate` :98-101、模板 Row + 同款 `prefix-list` 网格 :195-217（`maxlength={MENU_TEMPLATE_MAX_CHARS}`、placeholder `{label} {value}{unit}`、onchange → `patch({ menuBar: { metricTemplates: { [id]: value } } })`）、sparkline Row + `Select` :218-229。
  - `ui/src/lib/settings/mock.ts`：未改（无显式 menuBar 字段；`load()` 用 `defaultSettings()` + `mergeInto(localStorage)`，新字段自动补齐）。

## 4. 验收命令与真实输出

均在 worktree `/Users/bsfeng/IdeaProjects/look-wt-m164-menubar-permetric` 执行；日志 `/tmp/m164-menubar-*.log`（未接 `tail`，直接记录真实 exit code）。

| 命令 | 真实结果 | 日志 |
|---|---|---|
| `cargo test -p yilan-core menubar::` | **22 passed / 0 failed / 0 ignored**（734 filtered）；`menubar_exit=0` | `/tmp/m164-menubar-core-menubar.log` |
| `cargo test -p yilan-core settings2::` | **114 passed / 0 failed / 0 ignored**（642 filtered）；`settings2_exit=0` | `/tmp/m164-menubar-core-settings2.log` |
| `cargo test -p yilan-desktop settings::` | **23 passed / 0 failed / 0 ignored**（153 filtered）；`exit=0` | `/tmp/m164-menubar-desktop-settings.log` |
| `cargo ck` | **exit=0**，`Finished dev profile ... in 21.77s` | `/tmp/m164-menubar-ck.log` |
| `cargo lint` | **exit=0**，`Finished dev profile ... in 13.67s` | `/tmp/m164-menubar-lint.log` |
| `cargo fmt --all -- --check` | **exit=0**（先 `cargo fmt --all` 一次） | `/tmp/m164-menubar-fmt.log` |
| `pnpm --dir ui install --frozen-lockfile --offline` | **exit=0** | `/tmp/m164-menubar-ui-install.log` |
| `pnpm --dir ui check` | **0 errors / 0 warnings**，`check_exit=0` | `/tmp/m164-menubar-ui-check.log` |
| `pnpm --dir ui test` | **tests 143 / pass 143 / fail 0**，`test_exit=0` | `/tmp/m164-menubar-ui-test.log` |
| `pnpm --dir ui build` | **exit=0**，`✓ built in 900ms`（仅既有 INEFFECTIVE_DYNAMIC_IMPORT 警告） | `/tmp/m164-menubar-ui-build.log` |

- 未跑全量 `cargo test`（按任务约束，只跑本范围定向）；未跑 `scripts/package.sh`、未安装 `/Applications`、未 push。
- 新单测覆盖：模板归一化（trim / 未知 key / 空白 / 64 vs 65 Unicode 字符）/ 白名单占位符 + 未知与未闭合占位符原样 + 不递归 / per-metric 覆盖与空串、超长回退 / 缺数据固定 `—` / minimal 下模板仍优先 / 密度布局仍生效 / sparkline 选择（显式不受 enabled 限制、auto/未知/大写回落）/ 17 指标值映射与缺失 `None`（含 disk.total=0 不伪造）/ 键表 184 与 85 行和新枚举断言。

## 5. 未验证项

- **真实 GUI 目视验收未做**：未启动 Tauri 应用 / macOS 菜单栏实测；设置页新控件的排版、可点击性未截图验收（只做了 `pnpm check/test/build`）。
- **「模板改动 1s 内生效」未做秒表实测**：仅代码路径验证（settings:changed 唤醒采样线程 → 下一 tick 重读设置 → 渲染/设置托盘标题，见 §3）；事件 payload 含 `menuBar` 的既有唤醒逻辑未改。
- **多指标 sparkline 的真实序列未在运行态观察**：`sparkline_value` 的 17 指标映射、缺失返回 None 由 core 单测验证；桌面 `Histories` 的记录/取序列是胶水代码，未单独写桌面单测、未在运行态看托盘图标。
- 未跑 release / 全量测试 / 打包；未做旧版本 settings.json 的真实迁移冒烟（`serde(default)` 缺新字段回落默认由模型 Default 与既有 `unknown_ids_are_dropped_on_deserialize` 同型测试覆盖，未单独加迁移单测）。
- 模板超长用 Unicode 字符数判断；UI `maxlength` 按 UTF-16 码元，含 emoji 时前端截断点可能早于 core 上限（core 为准：超长整条丢弃、回退全局模板）。

## 6. 未做项

- 多托盘项（多个独立菜单栏 tray 项）：按任务本次不做，属 P2。
- 每指标独立颜色 / 图标 / 独立采样节拍：调研卡列在 S8 但不在本任务范围。
- 17 指标在菜单栏标题里的数据接入（core `metric_value` 对 weekTotal/gpu 等仍为既有 `—` 占位）：不在本任务范围，未改。
- Token / 周累计的 sparkline 序列采集：快照无该聚合，`sparkline_value` 返回 `None`（选了不画，不伪造）。
- 模板不允许格式化表达式 / 条件 / 正则：按任务只做白名单占位符。
