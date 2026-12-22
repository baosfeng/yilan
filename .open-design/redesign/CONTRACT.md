# 一览 · 非设置页原型重设计契约（redesign）

> 2026-12-22 冻结。项目：一览（Rust + Tauri 2 + Svelte 5，当前 v0.4.2 / M20.2）。
> 本契约由 leader 维护；作者不改本文件。所有原型产物落在 `.open-design/redesign/`。

## 1. 目标与范围

为**除设置窗（`?window=settings`）之外的所有页面**重新设计可交互原型，对齐当前实现：
- 主面板六页：网络、额度、Token、系统、剪贴板（隐藏页，432×620）、截图（隐藏页，432×560）；
- 所有详情页 / 二级页 / 对话框 / 浮层 / 覆盖层（见 §5 清单）。

原型是「按现有设计语言重新适配」，不是重做风格，也不是发明新功能：信息架构、层级、操作入口可优化，但现有功能、状态、数据项不得遗漏；文案用中文、数值参考各模块现有 mock 与组件文案，禁止 lorem/TODO/占位空卡。

## 2. 冻结的设计语言（沿用 M17–M20）

- 真源：`ui/src/app.css` 的 `:root` 与 `:root[data-theme="dark"]` token；`tokens.css` 从它拷贝，不改名。
- macOS 原生毛玻璃：窗口 veil → chrome → card → raised 四级；卡片无外投影；**不做渐变发光、大面积 backdrop-filter、常驻动画**。
- 字阶：正文 12–13px，辅助信息最小 11px；大数字 19–31px + `tabular-nums`；等宽用于路径/凭据/令牌。
- 可点区 ≥28px（关键控件 32px）；图标按钮也需 28 命中区。
- 一个主强调色 `--accent` 只给选中/主操作/链接；语义色 `--success/--warning/--danger/--purple/--teal`。
- 交互状态：hover / focus-visible / active / disabled / 空态 / 加载 / 失败重试 / 成功反馈，按页面取有意义的 1–2 个状态做可切换演示（不要求每页全做）。
- 画布：主面板 432×560（顶栏页签 + 内容 + 底带）；剪贴板页 432×620；覆盖层类视图用 `kind=free` 自定义（桌面 1280×800 或组件框）。

## 3. 目录与构建

```
.open-design/redesign/
  CONTRACT.md        # 本文件（leader 维护）
  00-brief.md        # core 写：平台/画布/范围/清单
  build.mjs          # core 写：零依赖 node 构建器，自动发现片段 → 单文件视图 + index.html
  index.html         # core 生成：总索引（分组、主题切换、打开每个视图）
  views/<group>--<id>.html   # 生成：每个原型单文件自包含（可直接 file:// 打开）
  shots/             # 截图（jpg/png，按 <group>--<id>-<theme>.jpg 命名）
  src/
    tokens.css       # core：从 ui/src/app.css 拷贝 :root + dark 覆盖 + 基础 reset
    shell.css        # core：面板壳、页签栏、底带、free 舞台、dock/index 样式
    shell.js         # core：主题切换、页签跳转（?theme=dark 支持）、辅助交互
    icons.mjs / charts.mjs     # core：共享内联 SVG 图标与图表 helper（可选使用）
    domains/<domain>.css       # 各域作者写；选择器以 .rd-<domain> 根作用域限定
    views/<group>/<NN-id>.html # 各域作者写页面片段
```

## 4. 片段契约

- 每个片段只含该视图内容（允许内联 `<script>`，自包含、不依赖其它片段 DOM）。
- 第一行必须为可解析的 JSON 注释（键顺序不重要）：
  `<!-- view {"group":"system","id":"cpu","title":"系统 · CPU","kind":"panel","tab":"system","canvas":"432x560","flush":false,"domain":"system"} -->`
  - `kind`：`panel` = 由外壳包 432 宽的面板（顶栏 4 页签 + 内容 + 底带）；`free` = 不包面板外壳，片段自己给出 canvas（如 `1280x800`）放独立舞台。
  - `tab`：`network|billing|token|system|clipboard|snip|none` 决定高亮页签（clipboard/snip 不高亮任何页签）；二级页仍按所属主屏页签高亮。
  - `canvas`：panel 默认 `432x560`；剪贴板相关用 `432x620`；free 按需。
  - `flush`：内容区去内边距（剪贴板主屏等自管滚动的视图）。
  - `domain`：对应 `src/domains/<domain>.css`。
- 根元素：`<div class="rd rd-<domain>" data-view="<group>/<id>">…</div>`。
- 页签跳转：外壳会把 4 个页签链到 `views/panel--<tab>.html`（存在才链）；二级页点页签即回该主屏。clipboard/snip 由 index.html 进入。
- CSS 一律写进 `src/domains/<domain>.css`（以 `.rd-<domain>` 作用域），不要写 `<style>` 在片段里（`<style>` 仅限 free 视图需要独立动画 keyframes 时用）。
- 深浅色：默认浅色；`<html data-theme>` 会被 shell.js 从 `?theme=dark` 或 dock 切换；片段只用 token，不硬编码颜色。
- 交互：每页关键控件应可点出反馈（至少：二级页的返回条、模态的关闭/遮罩/Esc、列表选中态、分段切换、状态切换演示）。纯展示项可静态。

## 5. 视图清单（必须逐项覆盖；id 可按实现细化，但名字可增不可漏，并回报最终映射）

### panel（主面板六页；作者：home）
- `network` 网络主屏（432×560）：实时速率 hero + 速率历史（1h/6h/24h/7d）+ 今日流量分段 + 进程流量 Top10 两列（按应用/按进程、搜索、点击展开曲线）+ Wi‑Fi；另 `network-process` 或等价进程详情展开态。
- `billing` 额度主屏（432×560）：页头、聚合折叠带、provider 卡列表（一屏 4–5 张）；另 `billing-expanded`（单卡展开：全部窗口、余额明细、用量趋势 UsageChart）、`billing-merged`（同 provider 多账号合并卡展开）、空/未配置态。
- `token` Token 总览屏（432×560）：页头（来源 chip/时段/刷新）、总览·分布切换、总 Token hero、2×2 指标卡、命中率条、5h 窗口、走势图、状态行。
- `system` 系统总览（432×560）：页头（采样信息/时间范围/导出）、CPU/GPU/内存/压力 vitals、GPU、压力、磁盘、内存、CPU 每核、电池、传感器、进程榜等卡片（以 `ui/src/lib/system/SystemOverview.svelte` 为准）。
- `clipboard` 剪贴板主屏（432×620，flush）：页头（计数 + 立即采集/片段/多选/搜索/更多）、筛选 chips、排序、融合列表、粘贴栈、吸底详情条、操作条；含锁定态/空态切换。
- `snip` 截图页（432×560）：页头、输出增强（分段预设 + 说明 + 命名模板）、最近截图（多选合并、条目主操作 + ⋯菜单）、贴图管理入口/列表。

### system（作者：sys；kind=panel，tab=system）
- `cpu`、`gpu`、`memory`、`disk`、`pressure`、`sensors` 六个系统详情页（含 `DetailShell` 返回条 / 面包屑、各自指标、历史曲线、Top 进程榜等，以现有组件为准）。
- `process-tree` 进程树（ProcessTree：搜索、树形展开、详情面板；看它由哪个页面进入）。
- `history-export` 历史导出（范围/格式选择或菜单态）。

### billing（作者：billing-token；kind=panel，tab=billing）
- `instances` 额度实例管理二级页（多实例增删改、每家凭据配置/替换/清除、提醒开关）。
- `credential-dialog` 凭据弹层（密码输入、已配置可替换、错误态）。
- `usage-chart` 用量趋势图悬浮读数态（可并入 expanded，但需单独可查）。

### token（作者：billing-token；kind=panel，tab=token）
- `detail-cache` 缓存命中详情、`detail-bucket` 分桶详情、`detail-hourly` 小时详情、`detail-trend` 趋势详情（DetailFrame 返回条、数据块以现有组件为准）。
- `distro` 分布屏（总览/分布切换后半屏：维度切换、来源、占比）。

### clipboard（作者：clip；kind=panel，tab=clipboard，canvas=432x620，flush=true）
- `detail-strip` 吸底详情条（按类型：文本/图片/文件/链接/密钥等，现有 DetailStrip）。
- `batch-bar` 多选底栏、`stack-bar` 粘贴栈条。
- `snippets` 片段面板（列表/新建/编辑/删除/占位符预览/直接粘贴）。
- `organize-dialog` 标签/集合整理弹层、`trash-dialog` 最近删除（恢复/清空）、`confirm-dialog` 破坏性确认、`import-confirm` 导入确认、`backup-bar` 导入/导出结果条。
- `lock` 剪贴板锁定/解锁态（看实现是否面板内模态）。

### snip（作者：snip；自由画布或按需 kind=free/panel 内模态）
以 `ui/src/lib/snip/` 为准：
- `overlay-select` 截图覆盖层框选态（暗幕 + 选区 + 尺寸提示 + 放大镜 + 工具条）。
- `overlay-annotate` 标注态（矩形/箭头/画笔/文字/马赛克/序号/气泡等 + 颜色/线宽/字号面板）。
- `overlay-pin` 贴图 / 历史编辑 / 连续识别 / OCR 流程等覆盖层模式（可拆多个视图）。
- `ocr-panel` OCR 结果面板（文本块列表、全选/单块复制、贴图、返回标注、隐私候选一键马赛克、倍率、二维码）。
- `toolbar` 截图工具条（工具/颜色/线宽/字号/快捷动作/水印等）。
- `magnifier` 放大镜（120pt、8×、rgb/hex）。
- `pin-manager` 贴图管理、`history-edit` 历史截图编辑/合并拼接（查 SnipPage 内二级入口）。

### global（作者：home 或 core；kind=panel 内模态）
- `shortcuts-sheet` 快捷键速查浮层（分组、Esc/关闭、焦点还回）。

## 6. 写入范围（并行隔离）

| 角色 | 只可写 |
|---|---|
| core（底座） | `redesign/{build.mjs,index.html,00-brief.md}`、`src/{tokens.css,shell.css,shell.js,icons.mjs,charts.mjs}`、`views/*` 生成物、`shots/core-*` |
| home（主屏+全局浮层） | `src/views/panel/`、`src/views/global/`、`src/domains/panel*.css`、`src/domains/global.css`、`shots/panel-*`、`shots/global-*` |
| sys | `src/views/system/`、`src/domains/system.css`、`shots/system-*` |
| billing-token | `src/views/billing/`、`src/views/token/`、`src/domains/billing.css`、`src/domains/token.css`、`shots/billing-*`、`shots/token-*` |
| clip | `src/views/clipboard/`、`src/domains/clipboard.css`、`shots/clipboard-*` |
| snip | `src/views/snip/`、`src/domains/snip.css`、`shots/snip-*` |

任何作者都**不改** `ui/`、`crates/`、`apps/`、`docs/`、`AGENTS.md`、旧 `.open-design/*.html` 与 `src/*`（旧 M17 原型）。需要改共享层（shell/tokens/build）时回报 leader，由 core 改。

## 7. 构建与自测命令

- 构建：`node .open-design/redesign/build.mjs`（零依赖，node≥18）。
- 打开：`agent-browser --session rd-<domain> open "file://$PWD/.open-design/redesign/views/<group>--<id>.html"`。
- 截图：`agent-browser --session rd-<domain> screenshot --screenshot-format jpeg --screenshot-quality 80 .open-design/redesign/shots/<group>--<id>-light.jpg`（深色加 `?theme=dark`）。
- 量测（一次脚本跑完）：`agent-browser ... eval "JSON.stringify({sw:document.documentElement.scrollWidth,cw:document.documentElement.clientWidth,over:[...document.querySelectorAll('*')].filter(e=>e.getBoundingClientRect().right>innerWidth+1).map(e=>e.className).slice(0,5),minFont:Math.min(...[...document.querySelectorAll('*')].filter(e=>e.childElementCount===0&&e.textContent.trim()).map(e=>parseFloat(getComputedStyle(e).fontSize)))})"`
- 收工只关自己的会话：`agent-browser --session rd-<domain> close`，禁用 `close --all`。
- 机器门禁（可选）：`odops verify <views/xxx.html> --platform desktop`（daemon 未启动时官方 lint 会标没跑，按实情写）。

## 8. 回报格式（每条发给 leader 的消息只需以下三行 + 清单）

1. 做了什么：视图清单（id + 文件路径 + 对应实现文件）
2. 自测结果：构建 exit、逐视图截图路径、量测关键数字（溢出/字号/可点区）、发现并已修的问题
3. 未覆盖 / 待办 / 需要 leader 协调的共享层改动
