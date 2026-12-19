# 一览 M17 · Vibrancy 设计规格（macOS 原生毛玻璃）

> r1 · 2026-12-19 · 设计负责人 designer · 适用：Tauri 2 + Svelte 5，主面板 520×620、设置窗口 760×540
> 原型：`.open-design/08-prototype.html`（交互评审）+ `.open-design/views/*.html`（12 张单文件 1x 视图，构建源 `.open-design/build.mjs`、`.open-design/src/**`）
> 截图：`../look-evidence/m17-design/screenshots/01…12-*.jpg`（1x）+ `screenshots/2x/*@2x.png`；量测：`.open-design/qa/metrics.txt`、`.open-design/qa/lint.json`

## 0. 结论先行

- **方向「Vibrancy」**：系统材质负责模糊，WebView 只叠薄 veil；去掉「白卡堆叠」，改成 macOS inset-grouped 卡片 + 一条 46px 分段页签栏 + 28px 状态带。
- **材质**：面板 root 用 `NSVisualEffectView.Material.popover`（`behindWindow` + `followsWindowActiveState`）；设置侧栏 `.sidebar`、主区 `.underWindowBackground`；**生产 WebView 内 0 个 `backdrop-filter`**（原型里仅 `.window` 一个节点用于模拟材质，标注 `[prototype-only]`）。
- **关键 wins**：标题 18/22px、核心数字 28–31px（原来全部 11–13px）；可点控件最小 28px、关键控件 32px；主面板 6 页及 Token 每页首屏 546px 内无滚动溢出（额度页为列表滚动：546/727，底部 18px 渐隐提示）。
- **自动化证据**：`odops lint .open-design/08-prototype.html --json` → `ok:true, p0:p1:p2 = 0:0:0`；agent-browser 逐页审计：字号 <11px = 0、非 ellipsis 截断 = 0、可点区 <28px = 0（search 的内层 input 19px 高，命中区是其 28px 的 `.search` label）。
- **待真机验证**：真实 `NSVisualEffectView` 在 macOS 14/15 的观感与 `titleBarStyle Overlay` 下的拖拽/红黄绿位置；本规格的材质与降级按 AppKit 语义给出，原型只做 alpha 模拟。

## 1. 设计原则

1. **原生材质，不做玻璃拟态**：模糊、饱和度、失焦去饱和交给系统材质。WebView 只放半透明纯色（veil/chrome/card/raised）与 1px hairline；没有渐变发光、没有大面积半透明白色描边。
2. **一层 veil 定调，信息在卡片之上**：window veil 是唯一的整体染色；卡片比 veil 亮一档（light）/亮 7% 白（dark），浮层再亮一档。层级只靠 2–3 档透明度 + hairline 区分，不靠投影。
3. **信息密度来自排版，不来自缩小字号**：正文 12–13px，辅助信息最小 11px（旧版大量 9.5–11px）；密集列表靠行高 26–28px、2 列/3 列栅格和对齐，不靠 10px 字。
4. **一个主强调色**：系统蓝只出现在选中项/主按钮/链接型控件；下载/上传沿用蓝/紫双序列，成功/警告/危险按语义着色。白字实底另用 `--accent-solid`（#0066d6 / #0a6fd8，与白字对比 ≥5:1）。
5. **可点即 ≥28px，关键控件 32px**：icon 按钮 28×28、chip 28、switch 命中区 38×28、settings 分段槽 32（按钮 28）、stepper 32；完整行都是命中区。键盘焦点 `:focus-visible` 2px accent，不靠 hover 作为唯一入口。
6. **动效只服务状态识别**：hover/选中 120ms，位置/展开 180ms，`ease-standard = cubic-bezier(.2,.8,.2,1)`；无常驻动画、无自动轮播、无 JS rAF 全屏循环。

## 2. 材质层级（实现口径）

### 2.1 自外向内分层

```mermaid
flowchart TB
  A["桌面壁纸 / 窗口外内容"] --> B["NSVisualEffectView · behindWindow（系统负责模糊与饱和度）"]
  B --> C["WebView 透明底（html,body,#app 全 transparent）"]
  C --> D["veil 层：--window-veil（窗根）→ --chrome（工具栏/状态带）→ --card（卡片）→ --raised（详情/浮层）"]
  D --> E["文字/图标/控件：--ink 系 + --accent-solid"]
```

原型里 `.window { background: var(--window-veil); backdrop-filter: blur(34px) saturate(180%) }` 是**唯一**模拟点（`src/app.css` 注释 `[prototype-only]`）；生产代码删除 backdrop-filter 两行即可，其余规则原样复用。壁纸只存在于原型/评审页，产品里不存在。

### 2.2 选哪个 NSVisualEffectView.Material

| 区域 | 推荐 Material | blendingMode | state | 理由 / 备选 |
|---|---|---|---|---|
| 主面板 520×620（无边框圆角浮层） | **`.popover`** | `.behindWindow` | `.followsWindowActiveState` | 苹果给「菜单栏弹出面板/浮层」的语义材质；light 模式亮、dark 模式自动转深。备选 `.underWindowBackground`（更「内容区」，略厚）；**不选 `.hudWindow`**——它天生偏暗偏重，会压掉 light 主题且离系统设置/弹出面板观感远。 |
| 设置窗口 root（可选） | `.underWindowBackground` | `.behindWindow` | `.followsWindowActiveState` | 兜底：只挂一个 effect view；再叠 `--pane`。 |
| 设置侧栏 188px | **`.sidebar`** | `.behindWindow` | `.followsWindowActiveState` | 与系统设置同款半透明侧栏；用独立 NSVisualEffectView（或 root=underWindowBackground + 自绘 `.s-side` 染色，原型后者的观感）。 |
| 设置主区 572px | **`.underWindowBackground`** | `.behindWindow` | `.followsWindowActiveState` | 正文区域要求更高可读性：underWindowBackground 之上再叠 `--pane`（light .36 / dark .32）。 |
| 卡片 / 详情条 / popover | —（不要原生材质） | — | — | 直接 `--card`/`--raised` 纯色 alpha；多层 backdrop 会成倍吃 GPU。 |

落地要点：
- 面板已有 `transparent(true)` + `decorations(false)`（`apps/yilan-desktop/src/panel.rs:54-56`）；在 window 内容视图底层放 NSVisualEffectView，WebView 设透明，`html,body,#app` background transparent。
- 设置窗口已是 `titleBarStyle: Overlay` + `hiddenTitle(true)` + `transparent(true)`（`apps/yilan-desktop/src/settings/window.rs:35-41`），保留红黄绿原生按钮；左上红黄绿所在 40px 条对应原型的 `.s-lights`（`s-side` 顶部）。窗口 drag 区放在侧栏顶部与主区空白（`data-tauri-drag-region` / 现有拖动实现）。
- 侧栏/主区若只做一个 root effect view：root 用 `.underWindowBackground`，`.s-side` 只叠 `--sidebar`；这是本原型截图所用的观感，优先级低于真机双材质。

### 2.3 激活 / 非激活

- 设置 `state = .followsWindowActiveState`：系统自动降饱和/提灰；**不要**为了失焦切到不透明底、不要暂停采样或隐藏内容。
- 可选 CSS：`html[data-window-active="false"]`（由 window focus/blur 事件写）——`.side-item.is-active` 改 `background: var(--fill-2); color: var(--ink); box-shadow:none`，选中图标回 `--ink-2`；同时给 `.window` 的 `--window-veil` alpha +0.04（亮度更稳），标题与数字保持 `--ink`。
- 失焦时主按钮保留 accent-solid 但不再 hover 提亮；输入框 focus ring 只在真正 focus 时出现。

### 2.4 深色

- 系统材质随 `NSAppearance` 自动转深；主题为 `dark` 时把 window/appearance 设为 `NSAppearanceNameDarkAqua`（`apple`=跟随系统）。
- WebView 侧用 `:root[data-theme="dark"]` 覆盖同一组 token（见 §3）；不要深色下只换背景不换 ink。卡片在深色用 `rgba(255,255,255,.07)`（不是深灰实底），才能保留材质透感。
- 深色截图：`07-panel-network-dark.jpg`、`12-settings-appearance-dark.jpg`（外观预览窗在深色下用 `var(--window-veil)` 而非硬编码浅底）。

### 2.5 降级

- **Reduce Transparency**：`NSWorkspace.shared.accessibilityDisplayShouldReduceTransparency == true` 时不挂 NSVisualEffectView（隐藏），WebView 用不透明兜底；CSS 同时给 `@media (prefers-reduced-transparency: reduce)` 覆盖（已写在 `app-pages.css` 末尾）：`--window-veil:#f4f4f6; --card:#fff; --sidebar:#ececf0; --pane:#f7f7f9`（dark: #1c1c20 / #2a2a2f / #1f1f24 / #232327），并 `backdrop-filter:none`。
- **Reduce Motion**：`@media (prefers-reduced-motion: reduce) { *,*::before,*::after { transition-duration:.01ms!important; animation:none!important } }`；原型的 scroll 平滑关闭逻辑（App.svelte:156）继续保持。
- **无 vibrancy 的旧系统/GPU 异常**：窗根直接换成实体 `--window-veil`（同上不透明 token），不改变布局。

## 3. Token 表（`src/tokens.css`；已按此表同步到 `ui/src/app.css`）

### 3.1 材质 / 表面

| token | light | dark | 用途 |
|---|---|---|---|
| `--window-veil` | `rgba(246,247,250,.56)` | `rgba(22,23,27,.58)` | 窗根 veil（面板浮层 / 设置 underWindowBackground 之上） |
| `--chrome` | `rgba(252,252,254,.34)` | `rgba(255,255,255,.045)` | 46px 工具栏、28px 状态带 |
| `--card` | `rgba(255,255,255,.58)` | `rgba(255,255,255,.07)` | 卡片 / inset grouped / 列表底 |
| `--raised` | `rgba(255,255,255,.82)` | `rgba(56,57,64,.82)` | 剪贴板底部详情条、浮层、popover |
| `--control` | `rgba(255,255,255,.70)` | `rgba(255,255,255,.105)` | 按钮、输入、popup、分段槽的选中白片底 |
| `--fill` | `rgba(0,0,0,.052)` | `rgba(255,255,255,.075)` | 分段槽 / chip / hover 的 well |
| `--fill-2` | `rgba(0,0,0,.085)` | `rgba(255,255,255,.13)` | hover 加强 / 关闭的开关轨道 |
| `--track` | `rgba(0,0,0,.075)` | `rgba(255,255,255,.10)` | 进度条轨道 |
| `--hairline` | `rgba(0,0,0,.085)` | `rgba(255,255,255,.10)` | 卡片 1px 边、行分隔（用 inset shadow 或 border） |
| `--hairline-strong` | `rgba(0,0,0,.16)` | `rgba(255,255,255,.20)` | checkbox 边、可交互描边 |
| `--card-highlight` | `rgba(255,255,255,.55)` | `rgba(255,255,255,.07)` | 卡片顶 0.5px 高光 |
| `--window-bevel` / `--window-edge` | `.60` / `.12` | `.16` / `.55` | 窗内描边 / 外 0.5px 轮廓 |
| `--selected` / `--selected-ink` | `rgba(0,122,255,.13)` / `#0060d0` | `rgba(10,132,255,.24)` / `#7ab8ff` | 列表选中行（左 3px accent 条 + 底） |
| `--sidebar` / `--pane` | `rgba(255,255,255,.16)` / `rgba(252,252,254,.36)` | `rgba(255,255,255,.03)` / `rgba(36,37,43,.32)` | 设置侧栏 / 设置主区 |
| `--scrim` | `rgba(0,0,0,.28)` | `rgba(0,0,0,.55)` | 模态遮罩（现有 dialog 用） |

### 3.2 文字与语义色

| token | light | dark | 用途 |
|---|---|---|---|
| `--ink` | `#1c1c1e` | `#f2f2f7` | 主文字/标题/数字 |
| `--ink-2` | `#4b4b50` | `#b9b9c4` | 次级正文/标签 |
| `--ink-3` | `#5f5f66` | `#9696a2` | 辅助说明、单位、坐标轴（对浅色卡 ≥4.5:1） |
| `--ink-disabled` | `#a1a1a6` | `#5c5c66` | 禁用（不用于正文） |
| `--accent` | `#007aff` | `#0a84ff` | 图标、ring、图表主序列、开关 on 轨 |
| `--accent-solid` | `#0066d6` | `#0a6fd8` | **白字实底**（primary 按钮、侧栏选中、选中圆点/复选）对比 ≥5:1 |
| `--accent-hover` / `--accent-solid-hover` | `#0068db` / `#0059bd` | `#2894ff` / `#2484ea` | hover |
| `--accent-ink` | `#0062cc` | `#6fb2ff` | 浅底上的蓝色文字（chip.is-on、链接） |
| `--accent-tint` | `rgba(0,122,255,.12)` | `rgba(10,132,255,.22)` | 选中 chip / tint 按钮底 |
| `--on-accent` | `#ffffff` | `#ffffff` | 实底上的文字 |
| `--success` / `--success-fill` / `--success-tint` | `#248a3d` / `#34c759` / `rgba(52,199,89,.16)` | `#32d74b` / `#30d158` / `rgba(48,209,88,.18)` | 文字 / 进度条·点 / 底 |
| `--warning` / `--warning-fill` / `--warning-tint` | `#9a4c00` / `#ff9500` / `rgba(255,149,0,.16)` | `#ffb340` / `#ff9f0a` / `rgba(255,159,10,.18)` | 同上（warning 文字用深色 #9a4c00，不用 #ff9500 压小字） |
| `--danger` / `--danger-fill` / `--danger-tint` | `#c50012` / `#ff3b30` / `rgba(255,59,48,.14)` | `#ff6961` / `#ff453a` / `rgba(255,69,58,.20)` | 同上 |
| `--purple` / `--purple-fill` / `--teal` / `--teal-fill` | `#8944ab` / `#af52de` / `#0071a4` / `#32ade6` | `#d0a3ff` / `#bf5af2` / `#70d7ff` / `#64d2ff` | GPU、上传、缓存读、磁盘等 |
| `--series-down` / `--series-up` | `#007aff` / `#af52de` | `#0a84ff` / `#bf5af2` | 网络下行/上行两根曲线 |

### 3.3 阴影 / 圆角 / 间距 / 线宽 / 动效

| 类别 | 值 | 备注 |
|---|---|---|
| 窗阴影 `--shadow-window` | light `0 26px 70px rgba(0,0,0,.26), 0 3px 10px rgba(0,0,0,.12)`；dark `0 30px 80px rgba(0,0,0,.55), 0 3px 12px rgba(0,0,0,.35)` | 仅窗根；浮层 `--shadow-pop` light `0 12px 32px rgba(0,0,0,.16)` / dark `0 14px 36px rgba(0,0,0,.42)`；控件 `--shadow-control` 0 1px 1.5px rgba(0,0,0,.10)；**卡片无投影** |
| 圆角 | `--r-window:16px` · `--r-card:12px` · `--r-control:7px` · `--r-pill:999px` | 控件 6–8px；卡片 12；窗 16（浮层面板） |
| 间距刻度 | 2 / 4 / 6 / 8 / 12 / 16 / 20 / 24（`--sp-1..8`） | 内容 padding 8 12 8、gap 6；卡片 padding 7–12；设置行 padding 7 12 |
| 关键尺寸 | 工具栏 46（分段槽 36，段 30）· 状态带 28 · 设置侧栏 188 · 设置主区 572 · 设置 sseg 32（段 28）· switch 命中 38×28（轨 34×20、钮 16）· stepper 32（按钮 30）· icon 按钮 28 · chip 28 · 滚动条 6 | 桌面端最小命中 28px；关键控件 32px |
| 动效 | `--dur-fast:120ms`、`--dur:180ms`、`--ease:cubic-bezier(.2,.8,.2,1)` | 只过渡 background/color/transform/filter；不动 blur，不加 loop |

## 4. 字阶（字号 / 行高 / 字重）

字体栈：`-apple-system, BlinkMacSystemFont, "SF Pro Text", "SF Pro Display", "PingFang SC", "Hiragino Sans GB", "Helvetica Neue", sans-serif`；数字专用 `--font-num: "SF Pro Display", -apple-system, …`；等宽仅 PID/hash：`ui-monospace, "SF Mono", Menlo`。中文用 PingFang SC，与 SF Pro 混排时统一基线；中文加粗用 600/650 真字重，不 faux bold；数字一律 `font-variant-numeric: tabular-nums`。

| 角色 | 字号/行高 | 字重 | 用在哪 |
|---|---|---|---|
| 设置大标题 `.s-title` | 22/28 · `-.014em` | 700 | 设置窗口页标题（原 20/700） |
| 页面标题 `.pagehead h1` | 18/24 · `-.012em` | 650 | 面板六页标题 |
| Hero 数字 `.metric-v` / `.ht-v` | 28–31 / 31–34 · `-.022em` | 600 | 网络 8.30/2.38；Token 2.47B |
| 中号数字 `.vv` / `.tile-big` / `.bal-v` | 22 / 25–26 | 600 | 系统四联、额度余额 |
| 次大数字 `.qv` / `.fam .fv` | 15–16 / 18–20 | 600 | 额度窗口百分比、Token 构成 |
| 卡片标题 `.card-title` / `.sec-cap` | 12–12.5 / 16–17 | 600 | 区块标题、分组说明 |
| 正文 | 12.5–13 / 17–18 | 450–500 | 设置行标题、列表内容、详情标题 |
| 次级 | 11.5 / 15–16 | 450–500 | 指标标签、说明、搜索占位 |
| 辅助（下限） | **11 / 14–16** | 450–500 | 提示、坐标轴、单位、chip、tag、kbd、footer；**全站不得 <11px** |
| 设置 `.srow-h` / `.setnote` | 11 / 15 · 1.55 | 450 | 设置解释文案 |

## 5. 组件规格

| 组件 | 规格（类名 / token） | 状态与备注 |
|---|---|---|
| 顶部页签栏 `.tb` + `.seg` + `.seg-btn` | 46px 高、`--chrome` 底 + 下 hairline；分段槽 36 高、10 圆角、`--fill` 底、padding 2、gap 2、flex:1（520 宽时每段≈75px）；段 30 高、8 圆角、12px/500、图标 14px + 5px gap；选中：白片 `.95`（dark `rgba(255,255,255,.17)`）+ `0 .5px 2px rgba(0,0,0,.18)` + 0.5px 黑边、600 字重、图标 `--accent`；hover 白 22% / dark 6% | `role=tablist`/`role=tab aria-selected`；右侧 28×28 `.ibtn` 齿轮；页签栏空白可拖动（`data-tauri-drag-region`/现有 `startPanelDrag`，`App.svelte:123-127` 不动） |
| 设置分段 `.sseg` | 32 高槽（`--fill`，8 圆角，padding 2，gap 1）；按钮 28 高、6 圆角、12/500；选中白片 `.95` + `0 .5px 2px rgba(0,0,0,.16)` / dark `.17`+inset 高光；`aria-pressed` | 给设置行用；`.range`（网络区间）是 30 高、按钮 28 的小号同款 |
| 卡片 `.card` / `.scard` | `--card` 底、1px `--hairline`、12 圆角、`inset 0 .5px 0 var(--card-highlight)`；padding 7–12；无外投影、不嵌套 | `.detail` 例外：`--raised` + `--shadow-pop`；设置用 `.scard` + `.srow` 分隔（`inset 0 1px 0 var(--hairline)`） |
| 按钮 `.btn` | 28 高、圆角 7、padding 0 10、12/500、`--control` 底 + hairline + 顶部高光 + `--shadow-control`；`.primary` = `--accent-solid` 渐变（白字 600）；`.tint` = `--accent-tint` + `--accent-ink` 600；`.ghost` 透明，hover `--fill`；`.danger` = `--danger` 文字 | 关键控件 32 由 sseg/stepper 承担；focus-visible 2px `--accent`；disabled 用 `--ink-disabled` 且不 hover |
| 图标按钮 `.ibtn` | 28×28、圆角 7、透明底、图标 16；hover `--fill`、active `--fill-2`；`.outline` 带 control 底 + hairline | 必有 `aria-label`；同类右侧动作可用 13–14px 图标 |
| Chip `.chip` / Tag `.tag` | chip 28 高 pill、padding 0 9–10、11.5–12px；选中 `.is-on` = `--accent-tint` 底 + `--accent-ink` 字 + 30% accent 边、600；tag 18 高、5 圆角、11px、`--fill` 底；语义 `.red/.green/.orange/.blue/.purple` 用 tint 底 + 对应文字色 | Tag 不可点、不承担命中区；Chip 可点独占选中（示例：剪贴板类型过滤、额度状态过滤） |
| 输入框 `.input` / `.search` | 28 高、7–8 圆角、`--control` 底 + hairline + inset 阴影；placeholder `--ink-3`；focus-within：1px `--accent` + 3px `--accent-tint` 环；`.search` 为 label（28 命中），内层 input 19 行高；`⌘F` kbd 18 高 | `.popup` 下拉按钮 28 高、7 圆角，右 chevron-updown 11px；`.kbd` 20 高、圆角 5、11px |
| 开关 `.switch` | `<button role="switch" aria-checked>` 38×28 命中区；::before 轨 34×20、圆角 pill、`--fill-2`→ on `--accent`；::after 钮 16、translateX 14 | 替换旧 success-fill on 轨（inset 0 0 0 .5px 修正）；键盘 Space/Enter 可切 |
| Stepper `.stepper` | 32 高、7 圆角、hairline、control 底；按钮 30×30、`−`/`+` 图标 12；值 12px 等宽数字居中、min-width 56 | 用于面板高度 620 pt、最大条数 500 条、保留 30 天、存储 100 MB |
| 滚动条 | 6px 宽，轨道透明，静止 thumb 透明；容器 hover 时 thumb = `color-mix(in srgb,var(--ink-3) 42%,transparent)`、圆角 3；`scrollbar-width: thin` | 可滚动区 `.content`/`.cliplist`/`.s-scroll`；列表滚动容器 `.cliplist` 自滚（282/350），页面不滚；额度页整页滚动并加 18px 底部 mask 渐隐 |
| 空态 | 居中列：18–20px 线性图标（`--ink-3`，可置 32 圆浅底）→ 12.5/600 标题 `--ink` → 11–11.5 `--ink-3` 说明（≤ 44ch）→ 单个主按钮（有可执行动作时）。间距 4/6 | 文案沿用现有：`还没有截图` / `按 ⌃⇧S 框选区域…`；`没有贴图` / `截图后点工具条的「贴图」…`；`额度数据不可用` + `重试`；剪贴板空库 `数据库不可用时历史列表为空，不显示假数据。`；`设置读取失败，未显示任何缓存或示例数据。` + `重试`；加载态同位置文案 `正在读取设置…` / `加载额度…`，不用骨架屏闪动 |
| Toast | 沿用现有定位（底 14px 居中、max-width 420），`color-mix(in srgb,var(--ink) 88%, transparent)` 底 + `--on-accent` 字、圆角 7、11px、`--shadow-pop`；4.2s 自动消失 | 不进顶部遮挡内容；`role=status` |

## 6. 页面布局骨架（实测高度：content 546 = 620 − 46 工具栏 − 28 状态带）

通用：`.content` padding 8 12 8、gap 6，子块 flex:none。首屏内容高度用 agent-browser 量测，`ch=sh` 表示首屏无滚动。

### 6.1 网络（`01-panel-network-light.jpg` / `07-…-dark.jpg`；ch=sh=546）

| 区块（自上而下） | 高 | 规格 |
|---|---|---|
| `.pagehead` | 26 | `网络` 18/650 + `采样 1 s · 486 进程` 11.5 `--ink-3` |
| `.hero` | 217 | ① 顶部两列：下行 8.30 MB/s、上行 2.38 MB/s（`.metric-v` 28/600，`--series-down/--series-up` 箭头 + 11.5 标签），右侧 11px「合计」叠 13px「10.7 MB/s」；② `.hist-head` 28：`速率历史` + `.range` 4 档（1 小时/6 小时/24 小时/7 天，24 小时选中）；③ 54px 双序列面积线图（下行蓝填充 22%→0、上行紫线 1.5px；虚线网格；末点圆点 2.6）；④ axis 11px 左 `12-18 23:26` 中 `近 24 小时` 右 `现在`；⑤ `.today` 顶 hairline：`今日流量` + 下行 `3.22 G · 87%` + 上行 `465 M · 13%`，6px 堆叠条（87/13） |
| `.proc` | 214 | 标题 `进程流量` 12/600 + `按实时速率 · Top 10` 11；控制行 32：`按应用/按进程` sseg + 28 搜索框；`.prow` 28×5（google chrome helper 1.32M/397K、chrome、node、safari、spotify）；序号 11 `--ink-3`，名称 12，右侧 11.5 等宽数字（↓ 蓝/↑ 紫小箭头） |
| `.wifi` | 40 | wifi 图标 `--accent` + `Wi‑Fi` 12.5/600 + 绿点 `已连接` 11.5 + 右 `信道 149 · −55 dBm · 867 Mbps` 11.5 + 4 格信号条（12px 高） |

**与现状差异 / 理由**：旧版「实时速率 / 速率历史 / 今日流量」三张白卡 → 合并为一张 217px `.hero`，首屏信息更聚合、少 2 个圆角与边距；旧 5 张卡 14px 间距 → 6px 紧凑；指标数字 26→28，标题 16→18；去掉彩色小圆点标题（装饰噪音），保留图例色只在数据上；进程表旧图 780 宽 10 行 → 520 宽首屏 5 行 28px（其余随列表滚动，见实现注意）。

### 6.2 剪贴板（`02-panel-clipboard-light.jpg`）

| 区块 | 高 | 规格 |
|---|---|---|
| `.pagehead` | 28 | `剪贴板` 18/650 + `9 / 500` 11.5；右侧：`立即采集`、`片段`（`.btn.sm` 28）+ 多选/更多 `.ibtn` 28 |
| `.search-row` | 28 | 搜索 label 28（放大镜 13 + placeholder `搜索文本、来源 App…` + ⌘F kbd）+ `.popup` `最近复制` 28 |
| `.chips` | 28 | 全部（is-on）/文本/图片/文件/收藏/来源/标签/集合：28 高 pill、11.5px |
| `.cliplist` | 282（自滚 282/350） | 一个 `.card` 圆角 12，行 7 条 `cliprow`（每条约 47 = 6+17+3+17+6）；首行选中 `--selected` + 左 3px accent 条；行 = `.c1`（appdot 7 + Safari 12/600 + 摘要 12 ellipsis + 类型 tag + 星标）+ `.c2`（itag #收藏/#工作 + 右 11 `2 分钟前 · ×2`）；含敏感（•• 已隐藏 + red tag）、命令、图片、富文本等真实文案；溢出用 ellipsis，绝无裸裁切 |
| `.detail` | 136 | `--raised` 圆角 12 + `--shadow-pop`；① 28px stack 行：`Paste Stack` + 3 个 28 圆按钮（1 选中 accent-solid）+ `队首 1 / 3` + `点击清空`；② 详情：站点 11 + 标题 13/600 + URL 11.5 ellipsis + 右元信息 11（已收藏/复制 2 次/48 字符）；③ 操作行 28：`复制` primary、`粘贴`、`纯文本`、`贴到屏幕`、`入栈`、`整理`、`编辑` ghost、右 `⋯`（含 标为敏感/删除） |

**差异 / 理由**：旧版每条一张 78–120px 独立白卡 → 合并为一个 inset grouped 列表，行距密度 +1；旧头部的一排图标（搜索/更多等）→ 搜索常显 + 片段/立即采集保留，更多收进 ⋯；旧 9 个平铺文字按钮 520 宽拥挤 → 2 个主按钮 + 5 个 ghost + ⋯（保留全部动作）；`Paste Stack` 从顶部横条移入详情卡并使用 28px 圆形序号；底部详情卡 `--raised` 与列表层级分开。

### 6.3 截图（`03-panel-snip-light.jpg`；ch=sh=546）

| 区块 | 高 | 规格 |
|---|---|---|
| `.pagehead` | 28 | `截图` 18/650 + `最近 20 条 · 可重新打开继续标注` 11.5 + `6 / 20` badge + 刷新 ibtn |
| `.cfg` | 86 | 两行 32：`输出增强` 标签 54px + sseg 5 档（无选中 / 留白 / 圆角留白 / 阴影留白 / 卡片）；`命名模板` + input 170px（`Snipaste_{date}_{time}`）+ 预览文件名 11 ellipsis（`Snipaste_2026-12-19_10-08-22.png`） |
| `.sechead` | 28 | `最近截图` 12/600 + `勾选 2 张后可合并` 11 + 右 `多选合并` ghost（28） |
| `.shotlist` | 254 | 6 行 × 42（4+33+4+padding? 实测 42）：28 复选（`.shot-check` 内 15 box）+ 46×30 圆角缩略图 + `.shot-main`（文件名 12/600 17 + meta 11 16：`刚刚 · 1280×800 · 区域 · 卡片` + `3 标注` tag）+ 右 `继续标注` tint 28 + `⋯` 28 |
| `.sechead` + 贴图卡 | 28 + 70 | `贴图管理 · 3 张` + `全部隐藏 / 恢复显示`；2 行 pin（34）：#1 / #2，`图片 320×200 · x 220 y 180 · 100% · 参考图` + 显示/穿透/关闭 28 |

**差异 / 理由**：旧版每行 6+ 控件（多选/缩略/文件名/旋转/缩放/继续标注/复制/Finder/删除）在 520 宽放不下 → 每行只留 `继续标注` + `⋯` 菜单（复制、Finder、旋转 90°、缩放另存、删除；危险操作仍二次确认）；行高 42（旧约 56）+ 缩略图 46×30；旧显示绝对时间也显示相对时间，520 下列宽不足 → 行内只留相对时间（精确时间放 `title`/详情），避免截断；输出增强 5 档由大按钮改成 sseg。数据密度：首屏 6 条截图 + 2 条贴图。

### 6.4 额度（`04-panel-billing-light.jpg`；content 546/727 滚动 + 底 18px 渐隐）

| 区块 | 高 | 规格 |
|---|---|---|
| `.pagehead` | 28 | `额度` 18/650 + `16 个来源 · 每 5 分钟刷新` 11.5 + 刷新 ibtn |
| `.bill-chips` | 28 | 全部（is-on）/ 正常 / 偏低 / 用尽 / 未配置（28 chip 11.5）+ 右 `按紧迫程度` popup 28 |
| Claude `.prov` | 135 | header：8px 品牌点 `#d97757` + Claude 12.5/650 + `2 个账号` tag + 右 `更新于 10:08` 11；`.qgrid --cols:3`：5 个 `.qcell` 分两行（5 小时 62% · 剩 2 小时 41 分；每周 41% [warn 橙]；每周 Sonnet 78%；每周 Opus 3.7% [danger 红]；额外用量 55% · $45 / $100 · 剩 18 天）。cell= qtop（qn 11.5 + qv 15/600）+ 4px 条 + qsub 11 |
| Codex `.prov` | 86 | cols 2：5 小时 87% / 每周 64% |
| Cursor `.prov` | 86 | `用尽` red tag；cols 1：本月 0% 红 + `已用尽 · 200 / 200 · 剩 12 天` |
| `.balances` | 80 | 2 列 grid（各 244）：DeepSeek `¥86.42`、Moonshot / Kimi `¥12.30`（`.bal-v` 22/600，11 余额 · CNY · 更新于） |
| 其余（滚动） | — | Ollama（每月 85% / 5 小时 92% / 每周 55%）、OpenRouter（Key 34% warn · $6.58 / $10）、Open Design 未配置（48 行 + `更新凭据…`） |

**差异 / 理由**：旧卡片是纵向逐窗口列表（每行 4 个文本指标）→ 改为 1–3 列 `.qgrid` 窗口格，每格只突出「剩余%」+ bar + 重置时间，5 个窗口 2 行展示；warn/danger 用语义色同时染百分比与条；余额从「一行 hero 文本」升为 2 列卡并用 22px 数字；筛选 chip 加在列表上方；首屏就是 Claude→Codex→Cursor→余额，剩余在滚动内。为长列表保留滚动，底部 mask 渐隐 18px 提示还有内容。

### 6.5 Token（`05-panel-token-light.jpg`；ch=sh=546）

| 区块 | 高 | 规格 |
|---|---|---|
| `.pagehead.tok-head` | 32 | `Token` 18/650 + `近 7 天 · 2,536 会话` 11.5 + 右 sseg（今日/近 7 天[选中]/近 30 天，32 高） |
| `.herotok` | 78 | 左：`总 Token · 近 7 天` 11.5 + `2.47 B tok`（31/34，B 19px、tok 11.5 `--ink-3`）；右：`↑ 69.8% 较上期 1.46 B` 11.5 绿 + `成本 $39.18 · 64,550 请求 · 98.6% 缓存命中` 11 |
| `.families` | 66 | 4 列等分 + 竖 hairline：未缓存输入 33.4M（占 1.4%）、输出 13.5M（0.5%）、缓存读 2.43B（98.1%）、请求数 64,550（2,536 会话）；fk 11 / fv 16/600 / fs 11 |
| `.cacherow` | 42 | 可点整行卡片：26px ring（98.6%）+ `98.6% 缓存命中` 12/600 + `缓存读 2.43B · 未缓存 33.4M · 节省 $685.22` 11 + 右 chevron |
| `.blockcard` | 113 | 头部 `5h 窗口` 12/600 + `06:00–11:00` 11 + 右 `剩 44 分` 11/500；3 列统计（已用 3.06M / $0.10 · 66 请求；burn 19.4K /min；预测 3.90M）；底部 11px 逐小时：06 538.5K … 10 526.0K |
| `.chartcard` | 156 | 头 32：`用量走势` + `近 7 天 · 峰值 671M（12-18）` + 右 sseg Token/请求 + `按小时 ›` ghost；88px SVG 柱图 7 柱（12-13…今天，[472,332,225,null,386,671,389]M，null 画 2px 基线，末柱 389M 标注 + 12-18 是峰值柱）；foot 11：每日总 Token / 无数据 / 右 `每柱可点开明细` |

**数据来源（证据）**：`mockToken` 实测 `mockSnapshot("days7","project","all")`（2026-12-19，用 Node 原生 TS 跑 `ui/src/lib/token/mock.ts`）：total 2.47B / prev 1.46B（+69.8%）/ requests 64,550 / sessions 2,536 / cache 98.64% / cost $39.18 / cacheSaved $685.22 / usage 33.4M+13.5M+2.43B（cache_write 0）/ series 同上 / block label 06:00–11:00、remaining 2,618,824ms≈44 分、burn 19,366.8/min、projected 3.90M、hours 538.5K/526.1K/904.0K/563.3K/526.0K。

**差异 / 理由**：旧页顶部 hero 13px 级文本 + 小 spark 多卡 → 31px 主数字 + 4 列 families 一条 + cache 行 + block + chart，层级明确；时间范围从卡片内的小 segmented 移到页头（32 高）；缺失桶继续保留 2px 基线（不伪造 0）；把「峰值」文字从 SVG 内移出，避免与末柱数值重叠。

### 6.6 系统（`06-panel-system-light.jpg`；ch=sh=546）

| 区块 | 高 | 规格 |
|---|---|---|
| `.pagehead` | 28 | `系统` 18/650 + `采样 1 s · 10 核 · macOS` + 右 `导出 CSV` / `导出 JSON` ghost 28 |
| `.vitals` | 75 | 4 列等分 + 竖 hairline：CPU 39% / GPU 51% / 内存 82% / 负载 2.94；vk 11、vv 22/600、`.vs` spark 16px（蓝/紫/绿/橙） |
| grid2（GPU / 压力） | 88 | GPU：`显存 29%` meta、51% 22px、紫条、`显存 4.67 G / 16.0 G`；压力：meta `5m 2.18 · 15m 1.96`、2.94、橙条、`Top 进程 —` + `正常` |
| grid2（磁盘 / 内存） | 90 | 磁盘：meta `387 IOPS`、`↓17.5 MB/s ↑6.22 MB/s`（16/600，青条）、`容量 402 G / 1.00 T`；内存：`82%`、4 段 6px 条（应用 44.8%/联动 16.9%/压缩 6.9%/缓存 13.8%）、2×2 legend（7.17/2.70/1.10/2.20 G）、`交换 1.61 G / 4.29 G` + 正常 |
| CPU tile | 61 | 12px 标题 CPU + meta `10 核 · 每核利用率`；10 根 24px 高圆角柱（蓝 82%） |
| grid2（电池 / 传感器） | 115 | 电池：`健康 92.8%` 绿 badge（18 高）、86%、4px 绿条、`剩余 5 小时 12 分 · 循环 89`、16px 电量 spark；传感器：`8 / 9 路`、56°C、`GPU — · 电池 30°C · SSD 42°C`、`风扇 2334 / 2506 RPM`、`查看逐路读数 ›` |
| `.statusstrip` | 40 | 4 列（0.8/0.8/0.8/1.6 fr）：温度 56°C / 电量 86% / 功耗 3.5 W / Wi‑Fi `● 已连接 −55 dBm`（最后一列加宽 1.6fr 防截断）；sk 11 / sv 12 等宽 |

**差异 / 理由**：旧版 780 宽下 11 张卡片，520 宽放不下 → 收成 6 块（四联 vitals、2×2 GPU/压力、磁盘/内存、CPU、电池/传感器、状态带）；大数字 22px；「电池历史」从独立大卡缩为电池卡内 16px spark；旧的彩色圆点标题全部去掉；`压力`、`内存`、`温度` 等数值保持 mock 原值（不重算造数）。

### 6.7 设置窗口（760×540；`08…12-settings-*.jpg`）

**壳**：`.window.settings-win` 圆角 16 + 原生材质；`window-inner` flex；`.s-side` 188px（左边框 hairline）+ `.s-main` 572px。侧栏自上而下：`.s-lights` 40px（红黄绿 12px，原生 `titleBarStyle Overlay`）+ `.s-search` 28px（`搜索设置项…` + ⌘K）+ `.s-nav`（组标题 11px：常规[通用/外观]、功能[额度 Provider/剪贴板/截图与贴图/通知与音效/Token 用量]、系统[系统/系统权限/关于]；item 28 高、图标 15、圆角 7、选中 `--accent-solid` 蓝底白字 600 / 失焦灰）+ `.s-foot`（v0.1.0 · M8 / 一览）。主区：`.s-head` padding 20 24 12（`.s-title` 22/700、`.s-sub` 11.5 `--ink-3`、右 `.s-status`），`.s-scroll` padding 0 24 22、gap 14、ch 462（`scrollHeight`：通用 700 / 外观 462 / 剪贴板 958 / 系统 738）。

| 页 | 区块顺序与关键内容 | 与现状差异 / 理由 |
|---|---|---|
| **通用**（08） | `启动`：开机自启动(关) / 数值单位(自动·段)；`提醒`：额度用尽提醒(开)；`菜单栏 4 项`：快捷模板(默认) / 单位档(完整) / 密度(舒适) / 布局(双行) / 标签档(完整) / 逐项自定义前缀(未自定义 tag) / sparkline 指标(popup) / 菜单栏指标(前 4 项 tag) + setnote。`s-row` 38–62px，hint 11px | 旧系统标题栏 + 42 工具栏 + 面包屑 + 居中搜索 + 红黄绿在系统栏 → overlay 标题栏、交通灯在侧栏顶、22px 大标题、搜索搬到侧栏、行高 38 更紧（原 min 40 + 旧 9.5–10.5 辅助字） |
| **外观**（09 浅 / 12 深） | `主题`：主题(跟随系统/浅色/深色/Apple 经典，浅色页选跟随系统；深色页选深色) + `.lookprev` 122px 材质预览（`lp-win` 180×94、`lp-btn` primary、`lp-pill`、壁纸→原生材质→veil 说明）；`渲染`：渲染帧率档(高(60fps)/标准/省电，标准选中) + setnote 说明 NSVisualEffectView | 原 4 个 `--set-surface/--set-card/--blue/--set-band` 色板（偏开发）→ 换成真实材质预览；深色用 `var(--window-veil)`/`var(--raised)` 修掉浅底浅字；画面总高刚好 462 不滚动 |
| **剪贴板**（10） | 头部右侧绿 badge `已授权 · 386 条`；`面板`：呼出面板快捷键(⌥⌘V 键帽 btn) / 面板位置(鼠标所在屏 popup) / 面板最后位置(重置位置 btn) / 置顶项位置(置顶/置底 seg) / 面板高度档(紧凑/标准/加高) / 面板高度(620 pt stepper) / 默认排序(最近复制 popup) / ⌘1–⌘9 快速粘贴(on) / Quick Mode(on) / 预览显示特殊符号(on)；`采集`：采集模式(轮询（实时）) / 暂停采集(off) / 最大条数 500 / 保留天数 30 / 存储上限 100 MB / 图片文字识别(on)；`链接预览`：链接视觉预览(on)。行 38–62，总 958 滚动 | 旧行 40 高、7–11.5px 标签 → 38 行、12.5 标题 / 11 hint；控件统一 28/32 高；popup/键帽样式变量化；原「面板最后位置」直接显示坐标纯文本改为 hint + 重置按钮；卡片、分隔、滚动条 token 化 |
| **系统**（11） | `采样 1000 ms`：采样周期(0.5s/1s[选]/2s/5s) / 历史保留期(7 天[选]/14/30 天) / 传感器历史(on，hint 2 行)；`进程网络历史 采集中`：进程级网络历史(on) / 进程网络采样间隔(3s/5s[选]/10s/30s/60s)；`菜单栏 未强制`：菜单栏显示 CPU(off)；`面板显示项 5 / 5 开`：CPU/GPU/内存/磁盘/SoC 温度(全 on) + setnote。总 738 滚动 | 同通用：大标题 22、说明 11、seg 32/28；去掉底部技术性 setnote（代码键名不进产品），只保留用户向说明；该页 layout 在 520 面板 `?tab=system` 的入口不变 |

## 7. 动效与降级

- **时长/曲线**：hover、color、background 用 `--dur-fast` 120ms；分段选中/按钮过渡 120ms；`.window` 尺寸变化 160ms（仅原型评审，不在产品）；不出现 > 200ms 的动效。
- **只动廉价属性**：background-color、color、transform（switch 钮、chevron）、box-shadow 只用于静态；**不 transition filter/backdrop-filter**（backdrop 产品里不存在）。
- **不常驻**：无 loading spinner 循环、无闪烁点动画、无自动轮播；`采样中` 用静态绿点。悬浮提示（如 `title`/自绘 tooltip）最多 250ms 延迟；本原型未画浮层 tooltip。
- **Reduce Motion**：§2.5 的 CSS 已在 `app-pages.css` 末尾；滚动平滑关闭逻辑保持 `ui/src/App.svelte:156-157` 的 reduced-motion 早退。
- **Reduce Transparency/无 vibrancy**：§2.5；原生侧 `accessibilityDisplayShouldReduceTransparency` 隐藏 NSVisualEffectView，WebView 用不透明 token。
- **内存/性能预算**：全原型无外部字体/图片/JS 库（08 交互版 216KB 单文件，内联 SVG 图标 + CSS 图表）；生产不引入任何前端 runtime；CSS 只用 static gradient；`will-change` 不常驻；去除 `backdrop-filter` 后 GPU 只承载一个系统材质。

## 8. 与现有代码的映射（实现清单）

> 行号取 HEAD ac97469；lead 已在工作区开始落地（`ui/src/App.svelte`、`app.css`、`lib/**` 多文件已改），以类名/选择器为准。本规格的 token 源以 `.open-design/src/tokens.css` 为唯一准绳（含 r1 新增 `--accent-solid` / `--accent-solid-hover`）。

| 位置（ac97469） | 现状 | 改成 |
|---|---|---|
| `ui/src/app.css:1-20` `:root` | `--bg rgba(246,247,249,.975)` `--card #fff` `--line rgba(15,23,42,.07)` `--ink #0f172a` `--ink-2 #475569` `--ink-3 #94a3b8` `--blue #2f6bff` `--cyan/#06b6d4` `--green #10b981` `--violet #8b5cf6` `--amber #f59e0b` `--red #ef4444`、`font-size:13px` | 用 `src/tokens.css` §3 全表替换（`--window-veil/--chrome/--card/--raised/--control/--fill/--track/--hairline/--ink*/--accent*/--success*/--warning*/--danger*/--purple*/--teal*/--series-*/--shadow-*/--r-*/--sp-*`）；`font-size` 仍 13；`font-family` 加 `"SF Pro Display"` 于 PingFang 前；保留 `--on-accent` |
| `ui/src/app.css:60-69` 设置 token | `--set-surface #f5f6f8` `--set-sidebar rgba(255,255,255,.66)` `--set-card #fff` … | 删除/置空：改用 `--sidebar`（侧栏）、`--pane`（主区）、`--card`、`--hairline`、`--fill`、`--selected`。`--set-surface` 不再作为实底（透明窗根）；兼容期可令旧名指向新 token |
| `ui/src/app.css:71-88` dark | 仅覆盖部分 token（bg/card/line/ink/blue/on-accent + set-*） | 用 `src/tokens.css` 的 `:root[data-theme="dark"]` 全量覆盖（所有材质/表面/语义色/阴影），不再漏 `--green` 等 |
| 旧 color 变量（各页组件仍有 `var(--line)` 43 处、`var(--bg)` 0 处） | `--line`/`--blue`/`--cyan`/`--green`/`--violet`/`--amber`/`--red` | 兼容别名块（短期）：`--line: var(--hairline); --blue: var(--accent); --cyan: var(--teal-fill); --green: var(--success); --violet: var(--purple-fill); --amber: var(--warning-fill); --red: var(--danger-fill)`；但**小字语义色**（成功/警告/危险文字）改 `var(--success)/var(--warning)/var(--danger)`，填充条/点才用 `*-fill` |
| `ui/src/App.svelte:237-279` 面板 markup | `<header class="tabs">` 内 6 个纯文字 `<button class="tab">`；无图标、无右侧按钮；`.content` 包裹各页；`.band` 仅两段文字 | 改为 `<header class="tb">` > `<div class="seg" role="tablist">` 6 个 `.seg-btn`（图标 + label，`aria-selected`）+ `.tb-right` 的 gear `.ibtn`；`.content` 不改 id/绑定；`.band` 内容增加 CPU/内存 meter + 绿点 采样中 + v0.1.0（数据仍取 `snap`） |
| `ui/src/App.svelte:283-293` `.panel` | `background: var(--bg)`（实底）+ `border:1px` + `border-radius:16px` + `backdrop-filter: blur(24px) saturate(180%)` + `box-shadow 0 18px 48px…` | `background: var(--window-veil); border:0; border-radius:var(--r-window); box-shadow: 0 0 0 .5px var(--window-edge), var(--shadow-window);` **删除 backdrop-filter 两行**；增 `::after` 内描边 `inset 0 0 0 1px var(--window-bevel)`（或 `outline`）；`overflow:hidden` 保留 |
| `ui/src/App.svelte:295-322` `.tabs` / `.tab` / `.tab.active` | 高 38、padding 0 8、gap 1、底 hairline；tab 12px、padding 4 10、radius 7，active 白底 + 蓝字 + 600 | 换成 `.tb/.seg/.seg-btn`（§5 表；高 46/36/30）；`.tab` 蓝图改 `:focus-visible` 与 `aria-selected`；hover 用 token 而非固定白；选中 icon 上 `--accent`、文字 `--ink` |
| `ui/src/App.svelte:324-336` `.content` / `.flush` | padding 10 14 12；`::-webkit-scrollbar {width:0}`（无滚动条） | padding 8 12 8、gap 6；6px 仅 hover 可见 thumb（§5）；`.flush` 保持 padding 0、overflow hidden；剪贴板页内 `.cliplist` 自滚 |
| `ui/src/App.svelte:340-351` `.band` | 高 36、padding 0 14、底 `rgba(255,255,255,.5)`、font-size 11、`--ink-2` | 高 28、padding 0 12、`--chrome` 底 + 上 hairline、11px `--ink-3`；数字 `b` 600 `--ink-2`；`.meter` 22×4 + `.dot` 6px 绿；`justify-content:space-between` |
| `ui/src/lib/settings/SettingsWindow.svelte:312-387` | `.settings > Sidebar + .main > .toolbar(面包屑 + SearchBox) + .scroll + toast` | 结构：`.window.settings-win > .window-inner > .s-side + .s-main`；`.toolbar`/`.crumb` 删除（SearchBox 移入侧栏 `.s-search`）；`.s-main` 内由各页 `<PageHeader>` → `.s-head`（大标题 22 + sub 11.5）+ `.s-scroll`（padding 0 24 22、gap 14） |
| `…SettingsWindow.svelte:390-425` `.settings` / `.main` / `.toolbar` / `.crumb` / `.scroll` | `.settings` 用 `--set-surface` 实底 100vh；toolbar 42px 底 border；scroll padding 16 18 22、滚动条 8px、thumb ink-3 32%、不透明 | `.settings` 透明继承 `.window`；`.s-main{background:var(--pane)}`；`.s-scroll` padding 0 24 22、gap14、6px 仅 hover thumb + 底部 18px mask；删除 `.toolbar`/`.crumb` 样式（或保留给其他）；`.toast` 用 ink 88% + `--on-accent` + `--shadow-pop` |
| `…SettingsWindow.svelte:427-458` | `.state-hint` 11.5、`.state-detail` 10.5、`.retry` 11px 4 14、toast 11px | 相应上调：hint 11.5–12、detail 11、retry 28 高 `.btn sm` 11.5、toast 11–11.5；空态样式按 §5 |
| `ui/src/lib/settings/Sidebar.svelte`（原 42–125） | 宽 190、`height:100%`、font 13、行 32、`--sidebar`（实现已开始改）；无交通灯区/搜索在 toolbar | 宽 **188**；顶部 `.s-lights` 40px + `.s-search`（28 高，从 toolbar 迁入）；`.side-item` 28 高、padding 0 8、gap 8、13→12.5px、icon 15；active 底色 `--accent-solid`、白字 600；focus-visible；`.s-foot` 11px；保留分组和路由 data 属性 |
| `ui/src/lib/settings/Card.svelte` | line34 `background: var(--card)`，含头/边框（旧 --set-card-border） | 底 `--card`、`border:1px solid var(--hairline)`、`border-radius:12px`、`box-shadow: inset 0 .5px 0 var(--card-highlight)`；标题 12/600；无外投影；删除 `--set-*` 引用 |
| `ui/src/lib/settings/PageHeader.svelte:29-30` | h1 20/700、p 12 `--ink-2` margin 4 | h1 **22/28 700**、`letter-spacing:-.014em`；p **11.5/16** `--ink-3`、margin 2 0 0；容器 padding 20 24 12 对应 `.s-head` |
| `ui/src/lib/settings/Row.svelte:46-63` | min-height 40、`--ink` 4% hover、name 12.5/500、hint 11 | min-height 38、padding 7 12、gap 14；hover `var(--fill)`；name 12.5/17 500；hint 11/15 `--ink-3` margin-top 1；`.row + .row { box-shadow: inset 0 1px 0 var(--hairline) }`；控制列 gap 6 |
| `ui/src/lib/settings/controls/Segmented.svelte:38-68` | 高 28、padding 2、圆角 8、`--fill` 底；button 12px、padding 0 10、active bg `--control` 圆角 6 | 外槽 **32** 高（padding 2 → 内 28）、圆角 8；button 高 28、padding 0 9、12/11.5；active 白片 `.95`（dark `.17`）+ `0 .5px 2px rgba(0,0,0,.16)` + 600；hover 只改字色 `--ink` |
| `ui/src/lib/settings/controls/Switch.svelte:29-48` | 高 22、padding 2、`--fill-2` 轨；on 用 `--success-fill`；钮 18 | 外层 button **38×28**（命中区）；::before 轨 34×20、on `--accent`（或 accent-solid）；钮 16；translateX 14；去掉 success 绿轨（macOS 控件用 accent 表示 on） |
| `ui/src/lib/settings/SearchBox.svelte` | toolbar 右侧输入框 | 放侧栏 `.s-search`（高 28、8 圆角、control 底、放大镜 13、⌘K kbd 18、placeholder 11.5–12 `--ink-3`）；搜索结果弹层可用 `--raised` + `--shadow-pop` + 12 圆角 |
| 其他 settings 控件（NumberInput/Popup 等） | 各自 7–8 圆角、font 10–11 | 对齐 §5：`.popup` 28、`.stepper` 32、`.input` 28、`.kbd` 20；字号 ≥11 |
| 页面组件（`NetworkPage.svelte`、`clipboard/ClipboardPage.svelte`、`snip/SnipPage.svelte`、`billing/BillingPage.svelte`+`MergedCard.svelte`、`token/TokenPage.svelte`+`OverviewScreen.svelte`、`system/SystemOverview.svelte` 及子组件） | 旧角色各自 scoped 样式：`--card` 实底、11–13px、图标圆点、22–26px 指标 | 参考 `.open-design/views/panel-*.html` 的 DOM 结构与 `src/app-pages.css` 的类/数值：Network → `.hero/.metric/.range/.today/.proc/.wifi`；Clipboard → `.clip/.search-row/.chips/.cliplist/.cliprow/.detail`；Snip → `.cfg/.sechead/.shotlist/.shot/.pin`；Billing → `.bill-chips/.prov/.qgrid/.qcell/.balances`；Token → `.herotok/.families/.cacherow/.blockcard/.chartcard/.tbars`；System → `.vitals/.grid2/.tile/.cores/.statusstrip`。旧角色组件只改颜色/字号/间距即可，不改数据/事件口径（区间、筛选、折叠逻辑保持） |
| `apps/yilan-desktop/src/panel.rs:54-56` | `.inner_size(520,620).decorations(false).transparent(true)` | 保持；在窗口内容视图最底层插入 NSVisualEffectView（`.popover`、`.behindWindow`、`.followsWindowActiveState`），WebView 设透明；确认 panel 的 window level、圆角 mask 与 NSVisualEffectView 的 `maskImage` |
| `apps/yilan-desktop/src/settings/window.rs:28-41` | `inner_size(760,540).min_inner_size(...).resizable(true).visible(false)`；macOS：`titleBarStyle Overlay` + `hiddenTitle(true)` + `transparent(true)`；已调用 `window_effects::apply_settings_material(&win)` | 保持 overlay 标题栏与红黄绿位置；`apply_settings_material` 内建侧栏 `.sidebar` + 主区 `.underWindowBackground` 两个 effect view（或 root 一个 + CSS 染色）；WebView 透明；resizable 保留；注意 `.s-side` 顶 40px 拖动区（`data-tauri-drag-region`）与 `titleBarStyle Overlay` 的原生按钮不重叠 |

### 8.1 改前 → 改后（验收要点）

| 项 | 改前（HEAD ac97469 / 现状） | 改后（M17 Vibrancy） |
|---|---|---|
| 面板底 | `--bg rgba(246,247,249,.975)` 近不透明白雾 + `backdrop-filter: blur(24px)` 叠在 WebView（双重模糊、效果弱） | 透明 WebView + 原生 `.popover` 材质 + `--window-veil` .56/.58 *（生产无 backdrop-filter）* |
| 顶部导航 | 38px 纯文字 tab，1px 间距，选中白底蓝字 | 46px 工具栏，36px 分段槽 / 30px 段，图标 + 文字，选中白 pill + accent icon |
| 底部状态带 | 36px，固定 `rgba(255,255,255,.5)`（深色仍是浅带） | 28px，`--chrome` token（深浅自适应），CPU/内存 meter + 绿点 |
| 面板字号 | 大量 11–12px，标题 16px，数字 22–26px | 正文 12–13，标题 18，Hero 数字 28–31；辅助下限 11；0 处 <11 |
| 内容 padding / 间距 | padding 10 14 12、`gap` 无（卡片 margin）；卡片 8px 间距 | padding 8 12 8、gap 6；卡片 padding 7–12 |
| 卡片 | 实底 #fff `--card`（深 #22252a） + 每张 `box-shadow` + 16px 圆角（旧） | 半透明 `--card` .58/.07 + 1px hairline + 12px 圆角 + 顶部高光，无外投影 |
| 页头 | 仅有 h1 16px + 小字 meta；无系统层级 | `.pagehead h1` 18/650 + meta 11.5；设置大标题 22/700 |
| 设置外壳 | 系统标题栏保留 + 自绘 42px toolbar 面包屑 + 搜索在右 + 侧栏 190 浅灰 | `titleBarStyle Overlay` + 侧栏顶部交通灯 40 + 搜索入侧栏 + 188 侧栏 + `.underWindowBackground` 主区；主区头 22px 标题/11.5 副标题 |
| 设置行 | min-height 40、hint 11、标题 12.5；控件 22–28 | min-height 38（有 hint ~47）、hint 11、标题 12.5；sseg 32/28、switch 38×28、stepper 32 |
| 侧栏选中 | `--set-selected` 浅蓝 | `--accent-solid` 实心蓝 + 白字 600（失焦转 fill-2） |
| 开关 on 色 | `--success-fill` 绿 | `--accent` 系统蓝（macOS 标准） |
| 剪贴板列表 | 每条独立白卡 + 边框 | 单卡 inset grouped，行 47、左 3px accent 选中条，详情 `--raised` 悬浮 |
| 截图行 | 行内旋转/缩放/继续/复制/Finder/删除 全部平铺 | 继续标注 + ⋯ 菜单（次级动作收齐）；行高 42，首屏 6 条 |
| 额度 | 逐窗口 4 指标堆叠（12px） | 1–3 列 `.qgrid` 5 窗口 2 行；% 15/600 + bar；余额 22px；首屏 5 个来源（余额两列） |
| Token | 13px 多张卡+小 spark；hero 小 | 2.47B @31px；families 4 列；block 3 列；7 柱图；cache row 整行可点 |
| 系统 | 11 张卡（780 设计） | 6 块：vitals 4 联 + 2×2 + CPU + 2×2 + 状态带，520 首屏齐 |
| 无数据/缺数据 | 有的卡用 "—"，有的隐藏 | 缺数据用 `—`，不伪造 0；图 null 柱保留 2px 基线；battery 等 mock 值为原值 |

## 9. 验收与覆盖度（本设计师自测）

- **overflow**：agent-browser 逐 view 量 `.content` / `.s-scroll` 的 clientHeight/scrollHeight（见 `.open-design/qa/metrics.txt`）：
  - 面板 520×620：网络 546/546、截图 546/546、Token 546/546、系统 546/546、网络深色 546/546；剪贴板 `.clip` 546（内部 `.cliplist` 282/350 自滚，detail 136 固定）；额度 546/727（整页滚动，design 允许；首屏 Claude/Codex/Cursor/余额）。
  - 设置 760×540：main 宽 572，`docW=760` 无横向溢出；s-scroll 可见高 462：外观 462/462（不滚）；通用 462/700、剪贴板 462/958、系统 462/738（可滚，卡在行内/卡片边界通过 18px mask 渐隐）。
- **字号扫描**：agent-browser 逐可见文本节点 `getComputedStyle().fontSize < 11` → 0（`.open-design/qa/metrics.txt` 后一次审计：全部 `small:[]`）。
- **截断扫描**：leaf text 节点 `scrollWidth > clientWidth+1` 且无 overflow auto → 0（剪贴板一条长摘要用 `.snip-line` ellipsis，属预期；截图页行删掉绝对时间后 meta/pin 不再溢出）。
- **点击区扫描**：`button,a,input,[tabindex]` <28px → 0（search 内层 input 高 19 但父 label `.search` 28 为命中区，已说明）。按钮 `.btn/.ibtn/.chip/.switch/.sseg button/.stepper button/.stack-btn/.shot-check` 都 ≥28（sseg 槽 32、stepper 32）。
- **odops lint**：`.open-design/qa/lint.json` → `ok:true, p0:0, p1:0, p2:0`（`odops lint .open-design/08-prototype.html --json` exit 0）。
- **未验证 / 风险**：① 本机未接入真实 NSVisualEffectView 截图验证（设计交付，需实现后真机 14/15 实拍；`.popover` 若过淡可降级 `.underWindowBackground` 并微调 veil）；② 未跑 `odops verify --browser`（模板/断点契约面向 web 页面，本项目是双固定尺寸原生窗，未套 `03-*` 模板）；③ 原型里额度页只 mock 了 Claude/Codex/Cursor/DeepSeek/Moonshot/Ollama/OpenRouter/Open Design 8 个来源（真实 16 家，按同模板补齐即可）；剪贴板 mock 7 条（真实 9 条中隐藏的「预览」项未画）；截图贴图只画 2 行（真实 3 张）；④ 滚动条/浮层 tooltip/空态未在 HTML 里逐态画出，只在 §5 给了规格与现有文案；⑤ 未验证 `titleBarStyle Overlay` 时交通灯与侧栏 `.s-lights` 的重叠像素，实现后用真机对照 `.s-lights` 位置微调。

## 10. 文件索引

- `.open-design/08-prototype.html` —— 交互评审原型（面板/设置、6+4 页、浅/深，每页内点页签/侧栏可切）。
- `.open-design/views/*.html` —— 12 个 1x 自包含静态视图（截图源）。
- `.open-design/src/{tokens,app,app-settings,app-pages}.css` + `src/{icons,charts}.mjs` + `src/partials/*.html` + `build.mjs` + `src/proto-client.js` —— 原型源。
- `.open-design/qa/{metrics.txt,lint.json}` —— 量测与 lint 证据。
- `../look-evidence/m17-design/screenshots/*.jpg`（1x）与 `screenshots/2x/*@2x.png`（2x）。
- `docs/m17-design/README.md` —— 设计决策与取舍（短）。