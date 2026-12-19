# M17 前端页面重排 · 实现契约（lead 定，2026-12-19）

> 目标：功能已齐的一览，重设计页面与布局 —— macOS 原生毛玻璃材质、克制的层级、高信息密度、可读字号；性能与内存不升高。
> 壳层（`ui/src/app.css`、`ui/src/App.svelte`、`ui/src/main.ts`、`ui/src/lib/settings/{SettingsWindow,Sidebar,PageHeader}.svelte`）由 lead 负责；本契约约束各页模块。

## 1. 材质（已由 lead 落在 `ui/src/app.css`）

| token | 用途 |
|---|---|
| `--window-veil` | 面板整窗薄 veil（原生 Popover 毛玻璃之上） |
| `--pane` / `--sidebar` | 设置主区 / 侧栏薄罩 |
| `--chrome` | 工具栏/状态带的极薄层（可选） |
| `--card` | 标准卡片底（0.58 白 / 深色 0.07 白） |
| `--raised` | 浮层、下拉、吸底详情条、强调面板 |
| `--control` | 按钮/输入/popup 控件底 |
| `--fill` / `--fill-2` | 分段槽、搜索框、hover、嵌套 well |
| `--track` | 进度条轨道 / 图表网格 |
| `--hairline` / `--hairline-strong` | 1px（或 0.5px）分隔线、卡片描边 |
| `--selected` / `--selected-ink` / `--accent-tint` | 选中态 |
| `--card-highlight` / `--control-highlight` / `--shadow-control` / `--shadow-pop` / `--shadow-window` | 高光与阴影 |
| `--ink` `--ink-2` `--ink-3` `--ink-disabled` | 文字：主 / 次 / 辅助 / 禁用 |
| `--accent` `--accent-ink` `--accent-hover` `--on-accent` | 系统蓝强调（文字用 `--accent-ink` 更稳） |
| `--success` `--warning` `--danger` `--purple` `--teal` | **文字安全**语义色（较深） |
| `--success-fill` `--warning-fill` `--danger-fill` `--purple-fill` `--teal-fill` | **图形/填充**语义色（鲜亮，作背景时配白字） |
| `--success-tint` `--warning-tint` `--danger-tint` | 语义色淡底 |
| `--series-down` `--series-up` | 下行 / 上行图表系列 |
| `--r-window` 16 · `--r-card` 12 · `--r-control` 7 · `--r-pill` 999 | 圆角 |
| `--sp-1..8` (2/4/6/8/12/16/20/24) | 间距刻度 |
| `--font-ui` `--font-num` `--font-mono` `--dur-fast` `--dur` `--ease` | 字体 / 状态过渡 |

- 旧 token 仍可用但已映射到新材质：`--bg→--window-veil`、`--card`（同名新值）、`--line→--hairline`、`--blue→--accent`、`--green→--success`、`--amber→--warning`、`--red→--danger`、`--violet→--purple`、`--cyan→--teal`、`--on-accent`、`--set-card→--card`、`--set-card-border→--hairline`、`--set-row-line→--hairline`、`--set-band→--fill`、`--set-selected→--selected`、`--set-raised→--raised`、`--set-control→--control`、`--set-fill→--fill`、`--set-track→--track`。**新写/改到的样式优先用新名**；需要填充色时用 `*-fill`。
- **不要**再给大面积元素加 `backdrop-filter`（原生 NSVisualEffectView 已做桌面模糊；WebKit 的 backdrop-filter 只模糊同层内容且吃 GPU）。可选：过渡层 small pomodoro 之类不加。已有小范围 `backdrop-filter` 可保留但建议去掉。
- 卡片：`background: var(--card)` + `border: 0.5px/1px solid var(--hairline)` + `border-radius: var(--r-card)`；不要重投影（最多 `inset 0 0.5px 0 var(--card-highlight)`）。
- 浮层/下拉/底部详情：`var(--raised)` + `var(--shadow-pop)` + hairline。
- 深浅色：所有颜色必须走 token 或 `color-mix(in srgb, var(--ink) …%, transparent)`；不允许新增硬编码 `#fff`/`#000`/`rgba(15,23,42,…)` 这类浅色专用值（除非是语义色填充上的白字）。

## 2. 字号（硬下限）

| 角色 | 字号 / 字重 |
|---|---|
| 面板页标题（如「网络」「Token」） | 17px / 700，letter-spacing -0.01em |
| 设置页标题（PageHeader） | 20px / 700（lead 已设） |
| 卡片标题 | 12.5–13px / 600 |
| 正文、列表主行（进程名、剪贴板文本、行标签） | 12–13px / 400–500 |
| 辅助信息、hint、坐标轴、单位 | **11px 起**（允许 11 / 11.5），不再出现 <11px |
| 关键数字（速率、总量、百分比、成本） | 19–28px / 650–700，`font-variant-numeric: tabular-nums`，用 `--font-num` |
| 小徽标 / chip / 按钮 | 11.5–12px（点击区高度 ≥24px；主按钮 26–28px） |
| 等宽数字 / 路径 | 11px，`--font-mono` |

- 全仓现有 `font-size` <11px 的声明要清到 0（在本次负责的文件内）；`npm` 不用管测试文件。
- 不靠缩小字号塞内容：先调间距/结构/列数（用户偏好）。正文字号提升后如出现溢出，改布局。

## 3. 布局与几何

- 面板内容区真实可用宽：520 − 2×12（App `.content` padding）≈ 496px；高约 620 − 44（页签栏）− 26（状态带）= 550px。**截图验收按 520×620**（不是只按 780×1000）。
- 卡片纵向节奏：gap 8px；卡片内边距 8–12px；移动端密度别松垮。
- 页面头部：标题 17px + 右侧 meta 11–11.5px（如「采样 1s · 486 进程」）；页面头部左右别超过一行。
- 浮层/按钮高度：标准按钮 26–28px，图标按钮 26–28px，输入框 28px，chips 24px；圆角 7px（pill 用 999px）。
- 选中态用 `--selected` 或 accent 描边；悬停用 `color-mix(in srgb, var(--ink) 6%, transparent)`。
- 收起不必要的外层描边/重复标题/重复圆点（视觉降噪），但保留信息。

## 4. 动效 / 性能

- 状态过渡 ≤180ms，`var(--ease)`；不加常驻/无限动画；不加新定时器/轮询。
- 不引入新依赖、不引入图片/大 SVG；图标用内联小 SVG。
- 不减少现有功能、不删除职责；不把真实数据换成假数据。

## 5. 保持不变

- 所有交互、按钮文案、aria-label、title、placeholder、data-* 钩子、role 与键盘行为。
- 现有测试（`pnpm --dir ui test`）与 svelte-check（`pnpm --dir ui check`）通过。
- 不要改 `ui/src/app.css`、`ui/src/App.svelte`、`ui/src/main.ts`、`ui/src/lib/settings/{SettingsWindow,Sidebar,PageHeader}.svelte`（lead 所有）；需要新 token/全局规则 → 写进回报由 lead 处理。

## 6. 自测（每个模块都要做）

```bash
# Vite dev（mock）已由别的 agent 起在 127.0.0.1:1497；不要杀它，也不要新起同端口
cd /Users/bsfeng/IdeaProjects/look
pnpm --dir ui check            # 0 errors
pnpm --dir ui test             # 全过
# 截图：独立 session；视口 520×620（面板）/ 760×540（设置）
export AGENT_BROWSER_SESSION=m17-<你的名字>
agent-browser set viewport 520 620
agent-browser open 'http://127.0.0.1:1497/?tab=network'
agent-browser wait 800
agent-browser screenshot ../look-evidence/m17-impl/<你的名字>/panel-network.png
# 量字号/溢出：agent-browser eval 一段 JS（见 ../look-evidence/m17-baseline/scripts/measure.js 可复用）
# 深色：localStorage['yilan.settings.mock'] 里改 appearance.theme='dark' 后 reload（见 ui/src/lib/settings/mock.ts:19）
```

- mock 壁纸：`html.is-mock` 已由 main.ts 挂上，`app.css` 给了模拟桌面壁纸，截图能看出半透明材质；真实 app 里是原生 NSVisualEffectView。
- 截图存 `../look-evidence/m17-impl/<module>/`（≤600KB/张，jpg 可压缩）。
- 完成后回报：改动文件列表、每页 before→after 最小字号 / <11px 数量 / 首屏可见卡片数 / 是否溢出、截图路径、遗留问题。有 `timeline_tasks` 工具就更新对应任务，没有就交给 lead。
