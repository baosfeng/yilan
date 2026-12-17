# M15 gap · 通用未消费设置键（gap-general）

> 子 agent：gap-general · tree `tree-d32856759ad7c3c6` · tasks `gap-general` · 基线 HEAD `aad5ee2`
> write scope：`ui/src/App.svelte`、`ui/src/lib/**`（新增滚动/格式化/排序模块与测试）、`ui/src/lib/settings/pages/GeneralPage.svelte`、`ui/src/lib/settings/pages/AppearancePage.svelte`（仅接 renderTier 时）、`ui/src/lib/settings/catalog.ts`、`ui/src/lib/settings/search.test.ts`、`crates/yilan-core/src/**`（仅纯逻辑与测试）、`docs/m15-gap/general.md`。
> 未 commit / 未 push；未碰 panel.rs / notify / snip / token / TokenPage / ClipboardPage / SystemPage；未跑全量 cargo t / lint / pnpm build。

## 1. 任务与最终结论

- **任务 A（必做）✅**：`scroll.smoothing.*` 五把键生效。只有 `enabled=true` 才接管面板 `.content` 的纵向 wheel；其余情况不 preventDefault，默认（false）与现状完全一致。纯计算在 `ui/src/lib/scrollSmoothing.ts`，6 条单测；App.svelte 的 `$effect` 负责 rAF + DOM 回落。
- **任务 B（必做）✅**：`settings.order.panelTabs` 生效。顺序/文案唯一真源 `ui/src/lib/settings/defaults.ts` 的 `PANEL_TABS`；`resolvePanelTabs` 排序规则：设置里的已知 id 在前（去重），未列出的默认页按默认顺序追加，未知 id 忽略（**不隐藏页签**）。GeneralPage 新增「面板」卡（↑↓ 重排，写回完整六页数组）。**默认=现状**：core 两处与 UI 的默认常量同步改为当前真实六页 `[network, clipboard, snip, billing, token, system]`（旧值里的 transfer 已随 M7 取消，billing 已进面板，旧顺序从未被消费）。
- **任务 C ✅（numberUnitStyle）**：`display.numberUnitStyle` 接入统一格式化入口 `format.ts`；`automatic`（默认）逐字保持现状：容量紧凑（K/M/G）、速率完整（KB/s、MB/s）；`short` 全部紧凑（K/M、K/s）；`full` 全部完整（KB/MB、KB/s）。settings API 层每次读到/改完设置写入当前档，面板与设置窗口各自 JS 上下文都经此路径。3 条单测。
- **任务 C ❌（renderTier，未接）**：语义不明确 + 改动面大，未造半吊子开关（原因与建议见 §6）。
- **追加项（lead 追派）✅**：`appearance.theme` 主面板生效（docs/26 第 56/189 行指出只在设置窗口生效）。`App.svelte` 复用 `ui/src/lib/settings/theme.ts` 的 `applyColorScheme` / `watchSystemScheme`，按 `settings.appearance.theme` 应用到主面板并监听 `settings:changed`（既有 settingsGet 刷新路径）与系统主题变化；mock 模式正常。

## 2. 开工前已确认事实（文件:行号）

- `crates/yilan-core/src/settings2/general.rs:153` `DEFAULT_PANEL_TABS`（原 `[network, system, clipboard, snip, transfer, token]`）；`OrderLists::default`（:176-184）与 `Normalize`（:188-198）直接用它。
- `crates/yilan-core/src/settings2/keys/table.rs:34` 是第二份 `DEFAULT_PANEL_TABS`（原同值）；`:49/:53/:58-62/:77` 键定义。
- `ui/src/lib/settings/defaults.ts:27-35` 原 `PANEL_TABS` 同 core 旧默认（含 transfer、缺 billing）；`defaultSettings()` :104 用它生成 `settings.order.panelTabs`。
- `ui/src/App.svelte:27-34`（改动前）固定 `TABS = [network, clipboard, snip, billing, token, system]`；`:68-87` 已 `settingsGet()` + 真实模式监听 `settings:changed` 刷新 `panelSettings`；`.content` 是唯一面板滚动容器（改动前 :201-205）。
- `ui/src/lib/settings/pages/GeneralPage.svelte`（改动前 :95-101 数值单位控件；:186-240 平滑滚动五把键控件；:242-244 旧注释「面板分页顺序列 P1」）。
- 全仓检索（`grep -rn 'panelTabs\|panel_tabs\|numberUnitStyle\|number_unit_style\|renderTier\|render_tier\|smoothing' crates apps ui/src`）：改动前除 core 模型/键表与设置页控件外无消费方。

## 3. 冻结口径

### 3.1 scroll.smoothing.*

| 键 | 语义 |
|---|---|
| `enabled` | false（默认）→ 不挂 wheel 监听、不 preventDefault，原生滚动完全不变；true 才接管 `.content` 的纵向 wheel。 |
| `speedGain` | 单次 wheel 位移乘数（0.1–10，默认 1）。 |
| `duration` | 缓动时长 ms（0–2000，默认 300）：cubic ease-out，从事件时 scrollTop 滚到累计目标；0 = 立即到位。 |
| `minStep` | 单次 wheel 事件的最小位移下限 px（0–100，默认 0.5）：`|deltaY*speedGain|` 不足时补到 minStep。 |
| `reverse` | true 时反转滚动方向（方向也参与边界判断）。 |

回落（不 preventDefault，交还原生）：`enabled=false`、`prefers-reduced-motion: reduce`、粗指针 `(pointer: coarse)`、`ctrlKey`（捏合缩放）、`|deltaX|>|deltaY|`（横向）、容器不可纵向滚动（computed `overflow-y` 非 auto/scroll/overlay 或 `scrollHeight<=clientHeight`）、已到边界且继续向外（保留系统回弹）、事件目标到容器之间存在能沿该方向滚动的内层可滚元素（textarea / 内层列表）。键盘、滚动条不拦截；动画中检测到 `scrollTop` 被外部改动超过 1px 即终止动画交出控制。deltaMode=line 按 16px/行、page 按容器视口高度换算。配置值非法（NaN 等）回落默认。

实现位置：`ui/src/lib/scrollSmoothing.ts` 导出 `wheelScrollDelta`、`normalizeWheelDelta`、`clampScrollTop`、`easeOutCubic`、`smoothScrollFrame`；DOM 接线在 `ui/src/App.svelte:124-139`（`innerCanScroll`）+ `:141-217`（`$effect`）。

### 3.2 settings.order.panelTabs

- 默认值三处同步（`crates/yilan-core/src/settings2/general.rs:153`、`crates/yilan-core/src/settings2/keys/table.rs:34`、`ui/src/lib/settings/defaults.ts:29`）= 当前面板真实六页顺序 `[network, clipboard, snip, billing, token, system]`。`docs/16-M8契约.md` 第 11 行只规定「六页全开」，不冲突。
- core 归一化保持原语义：去重、丢弃未知 id、空数组回默认（不补齐）；UI 的 `resolvePanelTabs` 再把遗漏的默认页按默认顺序追加，所以旧存档（含 transfer、缺 billing）不会丢页签：`[network,system,clipboard,snip,transfer,token]` → `[network,system,clipboard,snip,token,billing]`。
- 排序显示唯一入口 `resolvePanelTabs(saved, defaults)`（`ui/src/lib/settings/panelOrder.ts`）；`movePanelTab` 负责 ↑↓ 并写回完整六页数组。
- GeneralPage「面板」卡（`ui/src/lib/settings/pages/GeneralPage.svelte:251-265`）：行 `#row-panelTabs` 显示生效顺序（`剪贴板 › 网络 › …`），下方 `PanelTabOrder.svelte` 逐页 ↑/↓ 按钮（首/末禁用，aria-label 上移/下移 + 页名），沿用 OrderedMetrics 的列表样式；无隐藏开关。
- App.svelte：`TABS = PANEL_TABS`（:32），`panelTabs = $derived(resolvePanelTabs(panelSettings?.settings.order.panelTabs, TABS))`（:50），页签 `{#each panelTabs}`（:220）。`TAB_IDS`/`?tab=` 校验仍基于默认六页。

### 3.3 display.numberUnitStyle

| 档 | 容量 `formatBytes` | 速率 `formatRate` | 示例（9_290_000） |
|---|---|---|---|
| `automatic`（默认=现状） | 紧凑 B/K/M/G/T | 数值紧凑 + 完整单位（旧口径） | `9.29 M` / `9.29 MB/s` |
| `short` | 紧凑 B/K/M/G/T | 全部紧凑 | `9.29 M` / `9.29 M/s` |
| `full` | 完整 B/KB/MB/GB/TB | 全部完整 | `9.29 MB` / `9.29 MB/s` |

- 入口：`ui/src/lib/format.ts` 的 `formatBytes(bytes, style?)`；旧 `formatBytesShort(bytes)` 委托它并读当前档，`formatRate(bytesPerSecond, style?)` 同理；显式传 style 时优先于全局档；非法值回落 `automatic`（`setNumberUnitStyle`）。
- 写入：`ui/src/lib/settings/api.ts:41-44` `applyNumberUnitStyle`，在 `settingsGet` / `settingsPatch` / `settingsResetSection` / `settingsRestoreBackup` 的返回值上调用（既有函数签名不变）。面板与设置窗口是独立 JS 上下文，两者都会经这些函数读到设置。
- 覆盖范围：所有调用 `formatBytesShort`/`formatRate` 的 UI（系统页、网络页、磁盘/内存/压力详情、剪贴板设置页存储等）。**不覆盖**：`menuBar.unitStyle`（core 菜单栏独立一档）、`token/format.ts` 的 Token 计数、`formatMbps`/温度/功耗/负载/百分比/IOPS（非字节单位）。
- 生效时机：面板子页随下一次 metrics tick / props 更新（≤1s）重绘；设置窗口随 settings prop 重绘；mock 下两个浏览器标签间无 `settings:changed`（既有机制，刷新/重开生效）。

### 3.4 appearance.renderTier（未接）

见 §6。

### 3.5 appearance.theme（追加项）

- 主面板与设置窗口共用 `ui/src/lib/settings/theme.ts`：`applyColorScheme(theme)` 写 `document.documentElement.dataset.theme`；`resolveScheme`：dark→dark、light→light、system→matchMedia 当前值、apple/graphite/cream→light（旧主题值兼容按浅色）。
- `App.svelte:20` import；`:54-57` `$effect` 在 `panelSettings` 就绪/刷新时应用；`:77-79` `watchSystemScheme` 在系统主题变化时按当前 panelSettings 重算；`:105/:117` 分别在 mock / 真实两路 onMount cleanup 中取消监听。设置刷新复用既有 `settingsGet` + 真实模式 `settings:changed` 路径。

## 4. 改动文件

| 文件 | 改动 |
|---|---|
| `crates/yilan-core/src/settings2/general.rs` | :153 `DEFAULT_PANEL_TABS` 改为现状六页（含注释）；新增测试 `panel_tabs_default_matches_current_panel`（:379）。既有 `panel_tabs_drop_unknown_and_dedupe` 仍绿。 |
| `crates/yilan-core/src/settings2/keys/table.rs` | :34 `DEFAULT_PANEL_TABS` 同步为现状六页。 |
| `ui/src/lib/settings/defaults.ts` | :27-35 `PANEL_TABS` 改为当前真实六页（network/clipboard/snip/billing/token/system），与 core 默认同步。 |
| `ui/src/lib/settings/panelOrder.ts`（新） | `resolvePanelTabs` / `movePanelTab` 纯逻辑。 |
| `ui/src/lib/settings/panelOrder.test.ts`（新） | 3 条单测：默认/空/未知；排序+去重+遗漏追加+旧存档迁移；上移/下移/越界/未知。 |
| `ui/src/lib/settings/controls/PanelTabOrder.svelte`（新） | 六页重排控件（↑↓，沿用 OrderedMetrics 样式）。 |
| `ui/src/App.svelte` | :17-33 引入 PANEL_TABS/resolvePanelTabs/scrollSmoothing/theme；:48-52 contentEl + panelTabs + smoothing；:124-139 `innerCanScroll`；:141-217 平滑滚动 `$effect`；:231 用 panelTabs 渲染；:240 `bind:this={contentEl}`。 |
| `ui/src/App.svelte`（追加主题） | :20 引入 applyColorScheme/watchSystemScheme；:54-57 主题 `$effect`；:77-79 `watchSystemScheme`；:105/:117 cleanup。 |
| `ui/src/lib/scrollSmoothing.ts`（新） | 纯计算：normalizeWheelDelta / wheelScrollDelta（反向、增益、minStep、边界、横向/捏合回落）/ clampScrollTop / easeOutCubic / smoothScrollFrame。 |
| `ui/src/lib/scrollSmoothing.test.ts`（新） | 6 条单测（共 9 pass 含 panelOrder 3 条，见证据）。 |
| `ui/src/lib/settings/pages/GeneralPage.svelte` | :5/:10-11/:86 引入面板顺序；:95-99 数值单位 hint 改写；:251-265 新增「面板」卡与重排控件；:267 旧注释更新为只剩「菜单栏超限告警列 P1」。 |
| `ui/src/lib/settings/catalog.ts` | 「数值单位」锚点 `numberUnit`、「面板分页顺序」锚点 `panelTabs`（ITEMS 计数不变 88）。 |
| `ui/src/lib/settings/search.test.ts` | 新增两个锚点命中断言（ITEMS 仍 88）。 |
| `ui/src/lib/format.ts` | :1-51 引入 NumberUnitStyle，`activeNumberUnitStyle` 默认 automatic，`setNumberUnitStyle`/`getNumberUnitStyle`/`formatBytes`；`formatBytesShort`/`formatRate` 改为档位感知（automatic 逐字不变）。 |
| `ui/src/lib/settings/api.ts` | :6 import，:41-44 `applyNumberUnitStyle`，:47/:54/:61/:73 四个返回 Settings 的函数 `.then(applyNumberUnitStyle)`；函数签名不变。 |
| `ui/src/lib/format.test.ts`（新） | 3 条单测：automatic 现状口径、short/full、setNumberUnitStyle 全局与非法回落、显式 style 优先。 |
| `docs/m15-gap/general.md` | 本文件。 |

## 5. 证据（本轮实测）

| 命令 | exit | 结果 |
|---|---|---|
| `cargo test -p yilan-core settings2` | 0 | **101 passed / 0 failed / 538 filtered**（含新增 `panel_tabs_default_matches_current_panel`） |
| `cargo test -p yilan-core settings2` | 0 | **106 passed / 0 failed / 538 filtered**（末次复跑；含新增 `panel_tabs_default_matches_current_panel`；101→106 为并行子 agent 同期新增测试） |
| `cargo ck` | 0 | `Finished dev profile ... in 7.74s` |
| `cd ui && pnpm check` | 0 | `svelte-check found 0 errors and 0 warnings` |
| `cd ui && pnpm test` | 0 | **tests 106 / pass 106 / fail 0**（含 scrollSmoothing 6 + panelOrder 3 + format 3 条新增；103→106 为并行子 agent 同期新增测试） |
| `rustfmt --edition 2021 crates/yilan-core/src/settings2/general.rs crates/yilan-core/src/settings2/keys/table.rs`；`git diff --check` | 0 / 0 | 已格式化，无空白错误 |

**浏览器实测**（独立 Vite 端口 1475、`agent-browser --session gap-general-1475 --profile /tmp/gap-general-browser-1475`，自起自停：已 close session、删临时 profile、`lsof -iTCP:1475` → `port1475_free`；截图全部移出仓库）：

- 设置页 `?window=settings&tab=general`：`#row-numberUnit` 初始按钮「自动」active；点击「完整」后 localStorage mock `display.numberUnitStyle="full"`；`?tab=system` 文本样本 `4.67 GB / 16.0 GB / 17.9 MB / 6.50 MB / 402 GB / 1.00 TB`（automatic 下同页为 `4.73 G / 16.0 G / 18.7 MB/s`，见 04 截图）。
- 排序：设置页点击 `下移 网络` → localStorage `settings.order.panelTabs = ["clipboard","network","snip","billing","token","system"]`，行文本 `剪贴板 › 网络 › 截图 › 额度 › Token › 系统`；重新打开面板 `[...document.querySelectorAll('.tabs .tab')].map(e=>e.textContent)` = `["剪贴板","网络","截图","额度","Token","系统"]`。
- 平滑滚动启用（speedGain=2, duration=400, minStep=1, reverse=false；780×560，scrollHeight 520/clientHeight 484，max 36）：合成 `WheelEvent(deltaY=100)` → `defaultPrevented=true, dispatchEvent 返回 false`；采样 `[62ms,11] [122ms,23] [182ms,30] [243ms,33] [300ms,35] [362ms,36] [422ms,36] …`（ease-out 到 clamp 36）。
- 关闭回落（enabled=false）：同一事件 `dispatchEvent 返回 true, defaultPrevented=false, scrollTopAfter=0`（不拦截）。
- 反向（reverse=true, duration=200）：`scrollTop=100` → `WheelEvent(deltaY=50)` → `defaultPrevented=true`，320ms 后 `endTop=50`（max 196）。
- 主题（追加项）：设置页 `?window=settings&tab=appearance` 点「深色」→ mock `appearance.theme="dark"`；打开主面板 `?tab=system` → `document.documentElement.dataset.theme="dark"`，`--bg=rgba(24, 26, 30, 0.985)`、`--ink=#e8eaee`；再点「跟随系统」（mock theme=`system`）→ 面板初始 `light`，`set media dark` 后 `dark`，`set media light` 后 `light`（watchSystemScheme 生效）。真实模式 `settings:changed` → `settingsGet` → `panelSettings` 更新 → `$effect` 重应用（代码路径，浏览器 mock 无该事件）。

**截图（仓库外 `../look-evidence/m15-general/`，已逐张查看 01–05）**：
| 文件 | 尺寸 | 内容 |
|---|---|---|
| `01-general-panel-order.png` | 780×1000 | 通用页下方「面板 6 页」卡：面板分页顺序行 `网络 › 剪贴板 › 截图 › 额度 › Token › 系统`，六行 ↑↓ 按钮（首行 ↑ 禁用、末行 ↓ 禁用） |
| `02-general-reordered.png` | 780×1000 | 点击下移后：`剪贴板 › 网络 › 截图 › 额度 › Token › 系统`，列表第一行为剪贴板 |
| `03-panel-reordered.png` | 780×1000 | 面板顶栏页签顺序 `剪贴板 网络 截图 额度 Token 系统`（排序已生效） |
| `04-panel-smoothing-enabled.png` | 780×560 | 系统页 automatic 单位现状（4.73 G / 16.0 G 容量紧凑，18.7 MB/s 速率完整） |
| `05-system-units-full.png` | 780×900 | 系统页 full 单位（4.67 GB / 16.0 GB / 17.9 MB / 6.50 MB / 402 GB / 1.00 TB） |
| `06-panel-dark.png` | 780×900 | 主面板系统页深色主题（深底浅字、`data-theme=dark`） |

## 6. 未完成 / 风险 / 需决策

- **renderTier 未接（判定为不做）**：现状 UI 没有持续渲染循环/帧调度器（metrics 1/s 事件驱动；动效只有 CSS transition/keyframes，由合成器执行，改 JS 帧率管不到；唯一 rAF 在截图覆盖层 `ui/src/lib/snip/Overlay.svelte:355,1029`，属另一窗口上下文且不在本任务范围）。`AppearancePage.svelte:54` 文案「高（60fps）」承诺的是渲染帧率，若用「缩短 CSS 过渡/节流 setInterval」冒充属于半吊子开关。**建议**：后续里程碑定义明确消费点（例如统一 rAF 调度器把数值 tick 合并到每帧，low 30fps / standard 60fps / high 120fps），或先把该控件标「即将支持」/隐藏；本轮不动 AppearancePage，避免造无效 UI。
- **主题已接（追加项）**：主面板随 `appearance.theme` 变化；系统主题监听按当前设置重算。注意面板内个别组件仍可能有硬编码浅色（如 `.band` 背景 `rgba(255,255,255,0.5)`，App.svelte 样式区），属既有样式债，不在本次审计键范围。
- **默认值改动风险（需 lead 知会）**：core 两份 `DEFAULT_PANEL_TABS` 从旧值改为当前面板六页 —— 依据「默认=现状」。若 lead 坚持 core 默认保持旧值，可回退 core 两处、UI 保留 `resolvePanelTabs` 追加逻辑；但那样默认面板顺序会变（system 提前、billing 末尾），不符合「默认行为不变」，所以本轮选择改默认。旧存档含 transfer 时 core 归一化会丢弃 transfer、UI 末尾补 billing，六页不丢。
- `docs/16-M8契约.md` §2 第 3/11/13/17 行的「新仓」状态列未更新（不在我的 write scope；建议 lead 统一回写：3/11/13 已消费，17 未接）。
- `menuBar.alertsEnabled/cpuAlert/memoryAlert` 仍 P1（GeneralPage 底部 note 已更新为只提它）；不在本任务范围。
- `numberUnitStyle` 是 format.ts 模块级当前档（无 Svelte 细粒度响应）：改档后靠 settings prop / 下一次 metrics tick 重绘；已在浏览器实测 `full` 生效。mock 下跨标签页无 `settings:changed` 是既有机制，真实 Tauri 有。
- 未跑全量 `cargo t` / `cargo lint` / `pnpm build`（按派发纪律，由 lead 收尾复跑）；只读/未动 `apps/yilan-desktop/src/panel.rs` 等他人文件。
