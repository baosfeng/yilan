# 一览 · 非设置页原型重设计契约（redesign）

> 2026-12-22 冻结。项目：一览（Rust + Tauri 2 + Svelte 5，当前 v0.4.2 / M20.2）。
> 本契约由 leader 维护；作者不改本文件。所有原型产物落在 `.open-design/redesign/`。

## 1. 目标与范围

为**除设置窗（`?window=settings`）之外的所有页面**重新设计可交互原型，对齐当前实现：
- 主面板五页：网络、额度、Token、系统、截图（432×560）；**剪贴板不是主面板页**——它是独立底部弹出条（见 §5 clipboard 与 research/clipboard-popup.md）；
- 所有详情页 / 二级页 / 对话框 / 浮层 / 覆盖层（见 §5 清单）。

原型是「按现有设计语言重新适配」，不是重做风格，也不是发明新功能：信息架构、层级、操作入口可优化，但现有功能、状态、数据项不得遗漏；文案用中文、数值参考各模块现有 mock 与组件文案，禁止 lorem/TODO/占位空卡。

## 2. 冻结的设计语言（沿用 M17–M20）

- 真源：`ui/src/app.css` 的 `:root` 与 `:root[data-theme="dark"]` token；`tokens.css` 从它拷贝，不改名。
- macOS 原生毛玻璃：窗口 veil → chrome → card → raised 四级；卡片无外投影；**不做渐变发光、大面积 backdrop-filter、常驻动画**。
- 字阶：正文 12–13px，辅助信息最小 11px；大数字 19–31px + `tabular-nums`；等宽用于路径/凭据/令牌。
- 可点区 ≥28px（关键控件 32px）；图标按钮也需 28 命中区。
- 一个主强调色 `--accent` 只给选中/主操作/链接；语义色 `--success/--warning/--danger/--purple/--teal`。
- 交互状态：hover / focus-visible / active / disabled / 空态 / 加载 / 失败重试 / 成功反馈，按页面取有意义的 1–2 个状态做可切换演示（不要求每页全做）。
- 画布：主面板 432×560（顶栏页签 + 内容 + 底带）；截图覆盖层与剪贴板弹出条用 `kind=free` 自定义（1280×800 桌面画布）。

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
  - `tab`：`network|billing|token|system|clipboard|snip|none` 决定高亮页签（clipboard/snip 不高亮任何页签）；剪贴板弹出条全部 `tab=none`；二级页仍按所属主屏页签高亮。
  - `canvas`：panel 默认 `432x560`；剪贴板弹出条与截图覆盖层用 free `1280x800`（按需 1280x860/1080x680）。
  - `flush`：panel 内容区去内边距并隐藏溢出（自管滚动的片段用）；剪贴板弹出条为 free，不使用 flush。
  - `domain`：对应 CSS 作用域（剪贴板弹出条统一用 `clip`；`clip-sheets.css` 为其附属样式，片段 meta.domain 仍写 `clip`，根 class 仍为 `rd-clip`）。
- 根元素：`<div class="rd rd-<domain>" data-view="<group>/<id>">…</div>`。
- 页签跳转：外壳会把 4 个页签链到 `views/panel--<tab>.html`（存在才链）；二级页点页签即回该主屏。snip 页由 index.html / 托盘进入；剪贴板弹出条是独立浮层（不走主面板页签）。
- CSS 一律写进 `src/domains/<domain>.css`（以 `.rd-<domain>` 作用域），不要写 `<style>` 在片段里（`<style>` 仅限 free 视图需要独立动画 keyframes 时用）。
- 深浅色：默认浅色；`<html data-theme>` 会被 shell.js 从 `?theme=dark` 或 dock 切换；片段只用 token，不硬编码颜色。
- 交互：每页关键控件应可点出反馈（至少：二级页的返回条、模态的关闭/遮罩/Esc、列表选中态、分段切换、状态切换演示）。纯展示项可静态。

## 5. 视图清单（必须逐项覆盖；id 可按实现细化，但名字可增不可漏，并回报最终映射）

### panel（主面板六页；作者：home）
- `network` 网络主屏（432×560）：实时速率 hero + 速率历史（1h/6h/24h/7d）+ 今日流量分段 + 进程流量 Top10 两列（按应用/按进程、搜索、点击展开曲线）+ Wi‑Fi；另 `network-process` 或等价进程详情展开态。
- `billing` 额度主屏（432×560）：页头、聚合折叠带、provider 卡列表（一屏 4–5 张）；另 `billing-expanded`（单卡展开：全部窗口、余额明细、用量趋势 UsageChart）、`billing-merged`（同 provider 多账号合并卡展开）、空/未配置态。
- `token` Token 总览屏（432×560）：页头（来源 chip/时段/刷新）、总览·分布切换、总 Token hero、2×2 指标卡、命中率条、5h 窗口、走势图、状态行。
- `system` 系统总览（432×560）：页头（采样信息/时间范围/导出）、CPU/GPU/内存/压力 vitals、GPU、压力、磁盘、内存、CPU 每核、电池、传感器、进程榜等卡片（以 `ui/src/lib/system/SystemOverview.svelte` 为准）。
- **原 `panel--clipboard` / `panel--clipboard-locked` 已废弃删除：剪贴板不再是主面板页，也没有吸底详情条/详情页。** 全部剪贴板原型在 `clipboard` 组（见下）。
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

### clipboard · 剪贴板底部弹出条（作者：clip；kind=free，canvas=1280x800，domain=clip；2026-12-22 按用户纠正重做）
> 用户纠正：「剪贴板没有详情页。只会在屏幕底下弹出，然后可以鼠标滚轮或者触摸板来选择或搜索，然后点击回车可以输入或粘贴，也支持收藏等特性」。调研见 `research/clipboard-popup.md`。
- **唤醒热键**：沿用设置 `clipboard.hotkey`（现有默认 `⌥⌘V` = ⌥+⌘+V，`ui/src/lib/settings/defaults.ts:137`）；原型中的引导文案统一写 `⌥⌘V`。粘贴栈「一次粘贴」用 `⌥⌘↵`，不与唤醒热键冲突。
- **形态**：不是主面板页、不是详情页。独立 non-activating 浮层条，从当前工作屏的底部居中弹出（宽 min(1100, 86vw)、默认高 232、圆角 16、底边距 16 避开 Dock）。原型场景：1280×800 桌面画布，底层一个虚化的前台编辑器/浏览器窗口（含输入光标），底部条固定贴底居中；可切浅/深。
- **条内三段**：顶行 48（搜索框「搜索剪贴板… ⌘F」+ 收藏 chip + 类型 chips 全部/文本/链接/图片/文件 + 集合 chips + 右侧「片段」入口与 `?`）；卡片行 132（横向一行固定 136×132 卡片：内联摘要 3 行截断 / 图片缩略图 / 域名+标题，来源 App、时间、类型、⌘1–9 角标、右上角星标，选中卡 accent 描边放大；不做吸底详情条）；页脚 32（键位提示 `↵ 粘贴 · ⌥↵ 纯文本 · ⌘↵ 仅复制 · 空格 预览 · ⌘D 收藏` + 右侧 `N / 总数` 或集合名）。
- **交互口径（冻结）**：
  - 选择：←/→ 与 ↑/↓ 移动；Home/End 或 ⌘↑/↓ 首尾；Tab 切搜索与卡片；悬停只做视觉不改选中；单击选中、双击粘贴。
  - **滚轮/触摸板 = 移动选中，不是容器滚动**：取 max(|deltaX|,|deltaY|) 的方向，累积约 40px 步进 1 张，90ms 冷却，到首尾钳制不回环；选中变化后横向 scrollIntoView 居中。原型用真实 wheel 事件映射，鼠标滚轮也能演示。
  - 搜索：输入即搜；大小写不敏感、空格分词 AND；命中最多高亮 2 处；无结果给「清除搜索（Esc）」出口；筛选 chips（类型/来源/集合/排序：最近·首次·次数）可叠加。
  - 粘贴：`↵` 粘贴到前台 App 光标处；`⌥↵` 纯文本粘贴；`⌘↵` 仅复制不注入；`⌘1–9` 快贴第 N 张（`⌥⌘1–9` 纯文本快贴）。**无辅助功能权限降级**：页脚给非模态提示「直接粘贴需要辅助功能权限 · 去开启 ｜ 仅复制」，点仅复制执行 ⌘↵ 语义并关条。
  - 收藏：`⌘D` 星标 toggle，不重排列表、不改变选中；顶行「收藏」chip 可筛选；空收藏态给「按 ⌘D 收藏常用内容」引导。
  - 预览：`Space` 在条上方开 popover（宽 560–720、最大高 480），文本/代码/图片/链接/敏感/文件；再按 Space 或 Esc 关闭（Esc 分层：预览 → 清搜索 → 清筛选 → 关闭条）。
  - 其它键：`⌘E` 编辑文本（条上方小编辑器）；`⌘R` 重命名；`⌘S` 选中文本存为片段；`⌘←/→` 切集合；`Delete` 软删进最近删除；`⌘T` 暂停监听；`?` 速查。
  - 片段：条上方二级区（搜索片段 + 片段卡片 + 占位符 `{{date}}` 实时预览；含占位符的片段按 ↵ 先弹 1 行填写区，最多 3 字段）。
  - 集合/标签/回收站/导入导出/锁定的 CRUD 表单只在条上方浮层或主面板管理入口出现；条内不做多字段 CRUD 大表单。
  - 锁定：锁定时条内只显锁头 +「一览已锁定」+ 解锁按钮，内容遮罩且不可搜索/收藏/片段不可用；解锁后原位恢复。
  - 空态/加载/失败：无历史给三步引导（复制 → 唤起 → ↵ 粘贴）+ 打开主面板/查看快捷键；加载优先展示缓存不闪 spinner；读取失败给「读取失败 · 重试」。

视图清单（全部 `kind=free`，`canvas=1280x800`，`tab=none`，`domain=clip`，group=clipboard；每张都含同一套前台 App 背景 + 底部条，条上方按状态出弹层）：
- `popup-default` 默认弹出条：搜索入口 + 收藏/类型/集合 chips + 单行横向卡片（选中项高亮、⌘1–9 角标、来源/时间/类型、星标、滚轮提示）+ 页脚键位。
- `popup-search` 输入即搜：查询词、命中高亮、搜索模式（模糊/精确/混合/正则）、内联过滤建议 chips、无结果态（页内切换）。
- `popup-favorites` 收藏视图：收藏 chip 开启、星标切换反馈（不重排）、空收藏态。
- `popup-filters` 类型/来源/标签/集合筛选展开浮层 + 排序（最近/首次/次数）；已选条件可移除。
- `popup-preview` Space 预览 popover：文本 / 图片（含 OCR 文本）/ 链接 / 敏感（打码→显示）四态切换；不是常驻详情条。
- `popup-actions` 键位提示 / ⋯ 快捷动作菜单：粘贴、纯文本、仅复制、收藏、编辑、重命名、加入集合、贴到屏幕、删除、在主面板中打开。
- `popup-stack` 多选与顺序粘贴：⇧←→ / ⌘ 点击多选、选中序号、Paste Stack 队首与剩余、逐条粘贴/一次粘贴/清空。
- `popup-snippets` 片段选择（条上方二级区）：片段列表、搜索、占位符实时预览与 1 行填写区、粘贴。
- `popup-organize` 标签/集合整理浮层（当前条）：标签 chips、已有标签建议、集合勾选/新建/删除、保存。
- `popup-trash` 最近删除浮层：7 天保留、恢复、清空内嵌确认、空态。
- `popup-confirm` 破坏性确认（删除所选 / 清空最近删除 / 处理中）。
- `popup-import` 导入确认 + 导出/导入结果条（包路径、条数、备份路径、失败态、访达显示）。
- `popup-lock` 锁定/解锁（口令输入、错误、尝试次数/倒计时、暂停采集说明；解锁后回到默认条画面）。
- `popup-empty` 空态三态：无历史（三步引导）/ 监听已暂停 / 读取失败重试。
- `popup-spec` 交互规格速查（非产品态，data-demo-only）：条尺寸/卡片尺寸/滚轮语义/键位表/命中区/权限降级/演示隔离说明。

**已删除旧视图**：`panel/clipboard`、`panel/clipboard-locked`、`clipboard/detail-strip`、`batch-bar`、`stack-bar`、`snippets`、`organize-dialog`、`trash-dialog`、`confirm-dialog`、`import-confirm`、`backup-bar`、`lock`；旧 `panel-clipboard.css` 一并清理；`shots/` 对应旧图删除。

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
| home（清理旧 panel clipboard） | 删除 `src/views/panel/08-clipboard.html`、`09-clipboard-locked.html`、`src/domains/panel-clipboard.css`、`shots/panel--clipboard*` |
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
