# 00-brief · 一览非设置页原型重设计

platform: desktop
canvas: 432x560
canvas-clipboard: 1280x800
canvas-free: 1280x800
responsive: no
breakpoints: none
theme: light+dark
theme-default: light
language: zh-CN
deliverable: 单文件自包含 HTML 原型套件（.open-design/redesign/）
design-language: 沿用 M17–M20（ui/src/app.css 的 :root / dark token，名称不改）
scope: 除设置窗（?window=settings）之外的全部页面 / 详情 / 二级页 / 浮层 / 覆盖层

## 来源与边界

- 任务：按现有设计语言重新适配一览除设置窗外的全部界面，可交互原型。
- 不是重做风格、不是发明新功能：信息架构 / 层级 / 入口可优化，现有功能、状态、数据项不得遗漏；文案中文，数值参考现有 mock 与组件文案，禁止 lorem/TODO/占位空卡。
- 真源：`ui/src/app.css` 的 `:root` 与 `:root[data-theme="dark"]`（逐字拷贝进 `src/tokens.css`，token 名不改）；冻结规则见 `.open-design/redesign/CONTRACT.md`。
- 生产代码（`ui/`、`crates/`、`apps/`、`docs/`）不在本次范围内，不改动。

## 平台与画布

- 平台：desktop（macOS 面板形态，非手机 App）。
- 主面板（五页：网络 / 额度 / Token / 系统 / 截图）：432×560 = 顶栏 4 页签（网络 / 额度 / Token / 系统，高 40px）+ 内容区（可滚动）+ 24px 底带（CPU 38% 微条、内存 82% 微条、v0.4.2 · 采样中、`?` 速查）。panel 主面板不再包含剪贴板。
- 剪贴板底部弹出条：`kind=free`，`canvas=1280x800`、`tab=none`、`domain=clip`——独立 non-activating 浮层条，从 1280×800 桌面画布底部居中弹出（底层虚化前台编辑器/浏览器窗口；宽 min(1100, 86vw)、默认高 232、圆角 16、底边距 16 避开 Dock）；不套面板 chrome、不是主面板页、不是详情页、没有吸底详情条。
- free 类视图（剪贴板弹出条 / 截图覆盖层 / OCR 面板 / 贴图等）：`kind=free`，按片段自报的 `canvas`（1280×800 或组件框）直接呈现在桌面墙纸舞台上，不套面板 chrome；free 舞台底部预留 56px dock 带，底座 dock 位于画布下方右下角，不遮挡弹出条。
- 无需响应式：不做断点适配；视口小于画布时仅允许滚动查看，不缩放。

## 深浅色与交互

- 默认浅色；`?theme=dark` 或页面右下角 dock（演示件，非产品界面）切换；`?theme=dark` 在页签、`?` 按钮、返回索引之间由 shell.js 保留。
- 交互状态：hover / focus-visible / active / disabled / 空态 / 加载 / 失败重试 / 成功反馈，每页按需取 1–2 个可切换演示（不要求全做）。
- 模态：关闭 / 遮罩 / Esc；二级页：返回条；分段：`aria-pressed` 切换；演示控件统一标 `data-rd-chrome="demo-only"`（dock）。
- 可点区 ≥28px（关键控件 32px），图标按钮同样 28px 命中区；辅助信息最小 11px。

## 范围清单（契约 §5，必须逐项覆盖；id 可按实现细化）

| group | 视图 | 画布 / 形态 | 说明 |
|---|---|---|---|
| panel（作者 home） | `network` | 432×560 panel，tab=network | 实时速率 hero + 速率历史（1h/6h/24h/7d）+ 今日流量分段 + 进程流量 Top10 两列（按应用/按进程、搜索、点击展开曲线）+ Wi‑Fi；另 `network-process`（进程详情展开态） |
| panel | `billing` | 432×560 panel，tab=billing | 页头、聚合折叠带、provider 卡列表（一屏 4–5 张）；**每张卡可点进详情**：Claude/Codex/Cursor → `billing--detail-quota-{claude,codex,cursor}`，DeepSeek/Moonshot → `billing--detail-balance-{deepseek,moonshot}`，OpenRouter → `billing--detail-key-openrouter`，Ollama → `panel--billing-expanded`，Open Design → `billing--detail-error-open-design`；Claude「3 个账号」→ `panel--billing-merged`；空态 → `panel--billing-empty` |
| panel | `token` | 432×560 panel，tab=token | 页头（来源 chip/时段/刷新）、总览·分布切换（分布→token--distro.html）、总 Token hero→trend、2×2 指标卡→cache/trend、命中率条→cache、5h 窗口→hourly、走势图（柱→bucket、按小时三段→hourly、14 天→trend）、状态行；来源 chips 真实缩放数据并同步 URL |
| panel | `system` | 432×560 panel，tab=system | 页头（采样信息/时间范围/导出）、CPU/GPU/内存/压力 vitals、GPU、压力、磁盘、内存、CPU 每核、电池、传感器、进程榜等卡片（以 `ui/src/lib/system/SystemOverview.svelte` 为准） |
| panel | （无 snip） | — | 旧 `panel--snip` 已废弃：截图是屏幕级浮层，全部在 snip 组；截图历史/输出增强/贴图管理改为屏幕浮层 |
| system（作者 sys） | `cpu` `gpu` `memory` `disk` `pressure` `sensors` `process-tree` `history-export` | panel，tab=system | 六个系统详情页（DetailShell 返回条 / 面包屑、指标、历史曲线、Top 进程榜）；进程树（搜索、树形展开、详情面板）；历史导出（范围/格式选择或菜单态） |
| billing（作者 billing-token） | `instances` `credential-dialog` `usage-chart` `detail-quota-claude` `detail-quota-codex` `detail-quota-cursor` `detail-balance-deepseek` `detail-balance-moonshot` `detail-key-openrouter` `detail-error-open-design` | panel，tab=billing | 实例管理（增删改、凭据、提醒开关、每行进详情）；凭据弹层（按来源上下文、空/格式错/成功三态、取消/×/遮罩/Esc 返回）；用量趋势（Ollama 用量 24h/7d/30d 读数、返回 Ollama 详情）；7 个详情页（多窗口配额/已限流、余额型、Key 额度、查询失败与凭据更新），详情可互跳 credential-dialog / instances / usage-chart |
| token（作者 billing-token） | `detail-cache` `detail-bucket` `detail-hourly` `detail-trend` `distro` | panel，tab=token | 缓存命中 / 分桶 / 小时 / 趋势详情（DetailFrame 返回条；互链、`?bucket=`/`?day=` 直达、返回恢复 range/source/theme）；分布屏（维度/来源/范围切换、行展开三段明细 + 详情入口、总览返回） |
| clipboard（作者 clip；剪贴板底部弹出条） | `popup-default` `popup-search` `popup-favorites` `popup-filters` `popup-preview` `popup-actions` `popup-stack` `popup-snippets` `popup-organize` `popup-trash` `popup-confirm` `popup-import` `popup-lock` `popup-empty` `popup-spec` | kind=free，canvas=1280x800，tab=none，domain=clip | 屏幕底部弹出条：默认 / 输入即搜 / 收藏 / 筛选 / 预览 / 动作 / 多选顺序粘贴 / 片段 / 整理 / 最近删除 / 确认 / 导入导出 / 锁定 / 空态 / 规格；三段（顶行 48 + 卡片行 132 + 页脚 32），滚轮=移动选中而非容器滚动，详见 CONTRACT §5 clipboard 与 `research/clipboard-popup.md` |
| snip（作者 snip；截图浮层） | `overlay-select` `overlay-window` `overlay-annotate` `overlay-options` `overlay-text` `overlay-ocr-flow` `ocr-panel` `overlay-scroll` `overlay-multi` `overlay-delay` `overlay-quick` `overlay-pin-edit` `pin-window` `pin-menu` `history-gallery` `pin-manager` `snip-spec` | 全部 kind=free，canvas=1280x800，tab=none，domain=snip | 屏幕级截图：冻结桌面 + 框选/窗口控件吸附/多选拼合/延时倒计时/标注工具条与选项/文字气泡序号/OCR 流程与结果面板/长截图/快速动作/贴图再标注/贴图窗口与右键菜单/截图历史浮层（输出增强+命名模板+多选合并+更多菜单）/贴图管理/规格速查；详见 CONTRACT §5 snip 与 `research/snip-overlay.md` |
| global（作者 home 或 core） | `shortcuts-sheet` | panel 内模态 | 快捷键速查浮层（分组、Esc/关闭、焦点还回）；底带 `?` 按钮链到此视图 |
| sample（core 自测） | `demo` | panel 432×560，tab=network | 壳示例（非交付视图，仅验证外壳：二级返回条、卡片、进度条、分段） |

## 生成物

- `views/<group>--<id>.html`：每个视图一个自包含单文件（tokens + shell + 全部 domain CSS + 片段 + shell.js 内联）。
- `index.html`：总索引（分组、页数统计、搜索、主题切换）。
- 构建：`node .open-design/redesign/build.mjs`（零依赖，node≥18）；解析失败会报出 `文件:1: 原因` 并以非零退出。
