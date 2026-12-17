# M15 gap · 菜单栏未消费设置键

> 子 agent：gap-menubar · tree `tree-d32856759ad7c3c6` · tasks `gap-menubar` · 基线 HEAD `aad5ee2`
> write scope：`crates/yilan-core/src/menubar.rs`、`crates/yilan-core/src/settings2/general.rs`（仅常量别名）、`apps/yilan-desktop/src/state.rs`、`ui/src/lib/settings/pages/GeneralPage.svelte`、`ui/src/lib/settings/pages/SystemPage.svelte`、`ui/src/lib/settings/catalog.ts`、`ui/src/lib/settings/search.test.ts`、`docs/m15-gap/menubar.md`。

## 任务

让以下 4 把菜单栏相关未消费设置键在 core 渲染 / 桌面端接线 / 设置页控件三层真正生效：
`menuBar.template`、`menuBar.labelStyle`、`menuBar.customLabels`、`systemMonitor.menuBar.showsCPU`。

## 键语义（本轮冻结口径）

| 键 | 取值 | 语义 |
|---|---|---|
| `menuBar.template` | `default`（默认） | 现状：按 `menuBar.metrics` 勾选顺序，应用 `density` / `layout` / `labelStyle` / `customLabels`。全部样式键为默认值（compact/singleLine/full/空表）时输出与旧 `render_title_styled` 逐字节一致。 |
| | `minimal` | 极简预设：强制单行 + 紧凑 1 空格 + 隐藏标签（只留数值）；忽略 `density` / `layout` / `labelStyle` / `customLabels`，仍消费 `metrics` 顺序与 `showsCPU`。 |
| | `custom` | 自定义前缀预设：保留 `density` / `layout` 与 `customLabels`，只显示已填写自定义前缀的指标标签（`<前缀> <数值>`），未填写前缀的指标只留数值；`labelStyle` 不参与。与 `default` 的差别：`default` 未填前缀回落内置标签档，`custom` 未填只留数值。 |
| | 非法值 | 回落 `default`（core `Normalize` 已把非法值归一成 `default`；渲染层再兜底一次）。 |
| `menuBar.labelStyle` | `full`（默认） | 现状：CPU/MEM 全标签，网络 `↓`/`↑`、今日总量 `Σ` 紧贴数值；缺失显示 `—`。 |
| | `compact` | 短标签：CPU→`C`、MEM→`M`（带空格），`↓`/`↑`/`Σ` 保持紧凑单字符。 |
| | `hidden` | 不显示任何标签，只留数值：`CPU 12%`→`12%`、`↓12.5 K/s`→`12.5 K/s`、`Σ1.5 MB`→`1.5 MB`、缺失仍为 `—`。 |
| | 非法值 | 回落 `full`。 |
| `menuBar.customLabels` | map metricId→文本 | 指标前缀覆盖：填写后替换该指标的内置前缀，格式为 `<前缀> <数值>`（如 `cpu=处理器` → `处理器 12%`、`downlink=下载` → `下载 12.5 K/s`、缺失指标 `load=负载` → `负载 —`）。`default` 模板下 `labelStyle=hidden` 时仍不显示前缀（hidden 优先）；`minimal` 模板忽略前缀；`custom` 模板下未填写的指标只留数值。空白/全空白由 core 归一并由渲染层再次忽略（`default` 回落内置标签、`custom` 只留数值）。 |
| `systemMonitor.menuBar.showsCPU` | bool（默认 false） | `true` 时把 CPU 追加进有效指标列表（已勾选 CPU 则保持原位、不重复）；`false` 时不删用户勾选的 CPU，仅不强制注入。渲染与 sparkline 选指标都用同一有效列表；`minimal` 下同样强制包含 CPU。 |

实现结构：`MenubarConfig`（旧序列化形状不变）之外新增 `menubar::RenderOptions { density, layout, template, label_style, custom_labels, shows_cpu }`，新入口 `render_title_with(config, options, snap)`；旧 `render_title_styled` / `render_title` / `format_metric` / `sparkline_metric` 保持签名与默认行为不变。`effective_enabled(config, shows_cpu)` 是 showsCPU 与 metrics 组合的唯一入口；`sparkline_metric_with(config, shows_cpu)` 复用同一列表。`TEMPLATES` / `LABEL_STYLES` 常量下沉到 `menubar.rs`，`settings2/general.rs` 仅改为别名，避免两处漂移。`format_metric_styled` 接受内部档 `custom`（有前缀显示前缀，否则只留数值），供 `template=custom` 使用。

## 改动清单

1. `crates/yilan-core/src/menubar.rs`：新增 `TEMPLATES`/`LABEL_STYLES`/`RenderOptions`、`effective_enabled`、`format_metric_styled`、`render_title_with`、`sparkline_metric_with`；旧 API 委托新实现保持默认原样；新增单测（labelStyle 三档+非法回落、customLabels 前缀覆盖/空白回落/hidden 优先、template 三档+非法回落+default 与旧渲染等价、showsCPU 强制注入/去重/与 metrics 顺序组合/sparkline）。
2. `crates/yilan-core/src/settings2/general.rs`：`TEMPLATES`/`LABEL_STYLES` 改为引用 `crate::menubar::*`（值不变）。
3. `apps/yilan-desktop/src/state.rs`：采样循环从 `current.menu_bar` + `current.system_monitor.menu_bar.shows_cpu` 构造 `RenderOptions` 调 `render_title_with`；sparkline 改调 `sparkline_metric_with`。
4. `ui/src/lib/settings/pages/GeneralPage.svelte`：菜单栏卡新增 快捷模板（默认/极简/自定义）、标签档（完整/短标签/纯数值）、逐项自定义前缀（按当前勾选指标逐项输入，放在指标列表之前，清空即回落）；接 `menuBar.template` / `menuBar.labelStyle` / `menuBar.customLabels` patch。
5. `ui/src/lib/settings/pages/SystemPage.svelte`：新增「菜单栏显示 CPU」开关，接 `systemMonitor.menuBar.showsCPU`。
6. `ui/src/lib/settings/catalog.ts`：给「快捷模板」「菜单栏标签档」「逐项自定义前缀」补锚点 `menubarTemplate` / `menubarLabelStyle` / `menubarCustomLabels`；系统页补「菜单栏显示 CPU」行（锚点 `menubarShowsCPU`），ITEMS 87→88。
7. `ui/src/lib/settings/search.test.ts`：计数 87→88 + 新锚点命中断言。

## 证据

| 命令 | exit | 结果（2026-12-17） |
|---|---|---|
| `cargo ck` | 0 | 全仓类型检查通过（含其他并行子 agent 已落盘的改动） |
| `cargo test -p yilan-core menubar` | 0 | **17 passed / 0 failed / 616 filtered**（其中 5 条本轮新增：labelStyle 三档+非法回落、customLabels 覆盖/空白回落/hidden 优先、template 三档+非法回落、showsCPU 注入/去重、defaultRenderOptions 等价旧渲染） |
| `cargo test -p yilan-desktop settings` | 0 | **22 passed / 0 failed**；`cargo test -p yilan-desktop menubar` exit 0（过滤命中 0 tests，桌面端无 menubar 单测，仅证明 test target 编译） |
| `cd ui && pnpm check` | 0 | `svelte-check found 0 errors and 0 warnings` |
| `cd ui && pnpm test` | 0 | **87 passed / 0 failed**（含 catalog 88 条计数 + 新锚点命中断言） |
| `rustfmt --edition 2021` 三个改动 Rust 文件 | 0 | 已格式化；`git diff --check` exit 0 |

**离屏截图验收**（独立 Vite 端口 1462 + agent-browser 独立 session，已 `close` 并停掉自起 Vite；复查 `lsof -nP -iTCP:1462 -sTCP:LISTEN` 无残留、`port1462_free`）：

| 文件（仓库外 `../look-evidence/m15-menubar/`） | 内容 |
|---|---|
| `01-general.png` | 760×980 通用页：菜单栏卡可见 快捷模板/标签档控件、逐项自定义前缀（下载/上传/今日/本周 4 个输入框）在指标列表之前 |
| `01-system.png` | 760×980 系统页：菜单栏卡「菜单栏显示 CPU」开关（默认关，meta 未强制） |
| `02-general-custom.png` | 交互后：模板「自定义」、标签档「短标签」、下载速度前缀输入「下载」→ 计数「已自定义 1 项」；localStorage mock 中 `template=custom,labelStyle=compact,customLabels={downlink:"下载"}` |
| `02-system-cpu-on.png` | 交互后：showsCPU 开关开、卡片 meta「CPU 已强制」；mock localStorage `systemMonitor.menuBar.showsCPU=true` |

**关键单测断言**：默认选项下 `render_title_with == render_title_styled`；`full`/`compact`/`hidden` 分别输出 `↓12.5 K/s CPU 12% MEM 50%` / `↓12.5 K/s C 12% M 50%` / `12.5 K/s 12% 50%`，非法档回落 full；`cpu=处理器` 覆盖为 `处理器 12%`、空白项回落、hidden 优先；template 默认/极简/自定义三档互不相同，非法回落 default；showsCPU=true 追加不重复 `CPU 12%`，已勾选保持原位，关闭不删用户勾选，sparkline 共用有效列表。

**未跑全量**：按派发纪律不跑 `cargo t` / `cargo lint` / `pnpm build`，由 lead 收尾复跑。

## 未完成 / 风险

- 真实 Tauri 托盘与设置窗口未启动验证（不抢用户界面）；以 core 单测 + 编译 + 离屏 Vite/headless 截图为准。
- `template=custom` 与 `default` 的差别已定义为「未填前缀的指标只留数值」；如果 lead 更希望 custom 与 default 完全等价或采用别的语义，需要确认后调整。
- UI 离屏截图是 Vite mock（localStorage）非 Tauri webview；截图只验证控件布局/状态切换与 mock patch 持久化，不验证真实 command IPC。`settings_patch` 对 `menuBar.template` / `menuBar.labelStyle` / `menuBar.customLabels` / `systemMonitor.menuBar.showsCPU` 的落盘属于既有通用 patch 管线（core normalize 已锁契约），未另加 desktop 单测。
