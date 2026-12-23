# 一览 · 重设计原型底座（core）

> 面向 5 个域作者（home / sys / billing-token / clip / snip）。规则以 `CONTRACT.md` 为准；本文件只讲**怎么用底座**。
> 总索引：`index.html`（构建生成，单文件自包含）。

## 1. 命令

```bash
# 在仓库根目录执行；零依赖，node ≥ 18
node .open-design/redesign/build.mjs

# 打开总索引 / 任一视图（file://，无服务）
agent-browser --session rd-<domain> open "file://$PWD/.open-design/redesign/index.html"
agent-browser --session rd-<domain> open "file://$PWD/.open-design/redesign/views/panel--network.html"
agent-browser --session rd-<domain> open "file://$PWD/.open-design/redesign/views/panel--network.html?theme=dark"
```

构建器每次全量扫描 `src/views/<group>/*.html`，重写 `views/<group>--<id>.html` 与 `index.html`，并清理 `views/` 顶层不再对应任何源片段的旧生成物（仅删除匹配 `<group>--<id>.html` 命名模式的文件）。**任何片段解析失败都会整体失败（exit 1）并列出 `文件:1: 原因`，不会写入半成品**；修好后重跑即可。

## 2. 如何加一个视图片段

1. 在 `src/views/<group>/` 新建 `<NN>-<id>.html`（如 `src/views/system/01-cpu.html`）。
2. **第一行**必须是 JSON 注释（后面跟片段内容）：

```html
<!-- view {"group":"system","id":"cpu","title":"系统 · CPU","kind":"panel","tab":"system","canvas":"432x560","flush":false,"domain":"system"} -->
<div class="rd rd-system" data-view="system/cpu">…片段内容…</div>
```

3. 样式写到 `src/domains/<domain>.css`，选择器以 `.rd-<domain>` 作用域开头（不要写 `<style>` 在片段里；`kind=free` 视图如需独立 keyframes 例外）。片段里只写该视图内容，允许内联 `<script>`，不依赖其它片段 DOM。
4. 重跑 `node .open-design/redesign/build.mjs`，在 `views/<group>--<id>.html` 查看结果。

### 元数据字段

| 字段 | 必填 | 默认 | 说明 |
|---|---|---|---|
| `group` | 建议 | 目录名 | 必须与所在目录名一致，否则构建报错 |
| `id` | 建议 | 文件名去掉 `NN-` 前缀 | 输出文件名 `views/<group>--<id>.html`；匹配 `[a-z0-9][a-z0-9_-]*` |
| `title` | 是 | — | 索引卡片标题与 `<title>` |
| `kind` | 否 | `panel` | `panel` = 套面板外壳；`free` = 不套面板 chrome，按 canvas 独立呈现 |
| `tab` | 否 | 目录名（panel 为 `none`） | `network\|billing\|token\|system\|clipboard\|snip\|none`，决定高亮页签；二级页仍按所属主屏页签高亮；剪贴板弹出条与截图浮层用 `none`（不高亮任何页签） |
| `canvas` | 否 | panel `432x560` / free `1280x800` | `WxH`；panel 默认 `432x560`，剪贴板底部弹出条与截图浮层统一用 `1280x800`，free 组件框按需（如 `320x400`） |
| `flush` | 否 | `false` | `true` 时面板内容区去内边距并 `overflow:hidden`，片段自管滚动（面板内自管滚动的视图用；free 视图不适用） |
| `domain` | 否 | 目录名 | 约定对应 `src/domains/<domain>.css`（文件不存在不阻塞构建） |

字段缺失时用上表默认值；JSON 非法、首行不是 `<!-- view {...} -->`、`group` 与目录不符、`kind/tab/canvas/flush` 类型不合法、正文为空、或出现 `<!doctype>/<html>` 都会报错退出。

### 片段根元素与外壳的关系

- 根元素约定：`<div class="rd rd-<domain>" data-view="<group>/<id>">…</div>`。底座给它 `width:100%`，在 panel 内容区里 `min-height:100%`（`flush` 时 `height:100%`），free 里 `height:100%`。
- panel 片段只写内容：顶栏 4 页签与 24px 底带由外壳生成，不要重复画。内容区默认 `padding: 6px 10px 8px; overflow-y:auto`，内容超出自动滚动。
- 片段内可直接用 `<svg class="ic" viewBox="0 0 16 16" aria-hidden="true">…</svg>`（底座提供 `.ic` 基础样式：16px、currentColor、1.5 描边）。
- 颜色一律用 `src/tokens.css` 的 token（如 `var(--ink)`、`var(--card)`、`var(--accent)`）；深色由 `:root[data-theme="dark"]` 自动切换，不要硬编码颜色。

## 3. 外壳契约（build 生成）

```html
<div class="rd-stage" data-kind="panel" data-view="<group>/<id>" data-canvas="432x560">
  <div class="rd-win" role="application" aria-label="<title>" style="--rd-w:432px;--rd-h:560px">
    <header class="rd-tabs" role="toolbar">
      <div class="rd-seg" role="tablist">
        <!-- 4 个页签：网络 / 额度 / Token / 系统，带内联 SVG 图标，命中区 28px -->
      </div>
    </header>
    <main class="rd-content" id="rd-content" role="tabpanel">…片段…</main>   <!-- flush 时加 class="rd-content flush" -->
    <footer class="rd-band" aria-label="面板状态带">
      <!-- CPU 38% 微条、内存 82% 微条、v0.4.2 · 采样中、右侧 ? 按钮 -->
    </footer>
  </div>
  <div class="rd-dock" data-rd-chrome="demo-only">…右下角主题切换 + 返回索引…</div>
</div>
```

- **面板窗口**：`--rd-w` × `--rd-h`（来自 canvas），圆角 16，veil + chrome + card + raised 四级材质；仅窗口这一层用 `backdrop-filter` 模拟原生 NSVisualEffectView，卡片无外投影。
- **页签**：高 40px（其中分段控件命中区 28px）；只有 `views/panel--<tab>.html` 存在时页签才渲染为可点 `<a href="panel--<tab>.html">`，否则为无动作的 `<span aria-disabled="true">`。二级页点页签即回该主屏（重新 build 后自动生效）。`tab=clipboard/snip/none` 不高亮任何页签。
- **内容区**：`.rd-content`；`.flush` 时去内边距并隐藏溢出。片段根 `.rd` 是 `.rd-content` 的直接子元素。
- **底带**：高 24px，内含 `CPU 38%` 与 `内存 82%` 微条、`v0.4.2 · 采样中`、右侧 `?` 按钮（命中区 28px，视觉 18px 小方块）。仅当 `views/global--shortcuts-sheet.html` 存在时 `?` 渲染为链接 `<a class="rd-q" href="global--shortcuts-sheet.html">`，否则无动作。`?` 键（非输入焦点下）在存在链接时也跳转速查。
- **free 视图**：`<div class="rd-stage" data-kind="free"> <div class="rd-free" style="--rd-w:…px;--rd-h:…px"> 片段根元素 </div> …dock… </div>`；不渲染面板壳、页签、底带；stage 背景是桌面墙纸（浅/深色不同），片段根元素按 canvas 尺寸居中，超出视口时可滚动。剪贴板弹出条（group=clipboard，domain=clip，canvas=1280x800）按此呈现：1280×800 桌面画布内底部条贴底居中（宽 min(1100, 86vw)、底边距 16）；free 舞台 `padding: 20px 0 56px`，底部 56px 是 dock 带，dock 定位于画布下方的右下角，不遮挡弹出条或截图覆盖层工具条。
- **主题**：默认浅色；`?theme=dark` 由 `<head>` 内联脚本在首帧前设置 `<html data-theme="dark">`；每个视图右下角 dock（`position: absolute` 于 `.rd-stage`；窄视口 ≤520px 宽或 ≤660px 高时隐藏，避免压到窗口）有主题切换按钮与返回索引链接，页签 / `?` / 返回索引链接自动保留 `?theme=dark`。dock 属演示控件，标 `data-rd-chrome="demo-only"`，不进产品。free 视图下 dock 位于画布下方留白带（视口贴近 1280×800 时可能需向下滚动查看 dock，但不会盖住画布/弹出条）。
- **索引**：`index.html` 由 build 生成，按 `panel / system / billing / token / clipboard / snip / global / sample` 分组卡片，含每组数量、总页数、搜索框（标题/group/id/kind/canvas/tab/domain）、深浅色切换；卡片点击保留主题。
- **自包含**：单文件内联 tokens.css + shell.css + 所有 `src/domains/*.css` + 片段 + shell.js；无外链、无外部字体（系统字体栈）、无网络请求。

### 片段交互约定

- 分段切换：`<button aria-pressed="true|false">`；列表选中态、模态关闭 / 遮罩点击 / Esc、返回条、状态切换等由片段内联 `<script>` 自包含实现。
- 模态在 panel 内用内容区内的绝对/固定定位浮层实现，注意不要超出 `.rd-win` 的圆角裁剪；需要全窗口遮罩时可 `position:absolute; inset:0` 于片段或使用 `.rd-content` 内浮层。
- 演示类控件（主题、状态切换器、自检钩子）请标 `data-rd-chrome="demo-only"` 或 `data-od-id="demo-only:*"`，便于后续实现时隔离。

## 4. 目录速览

```
.open-design/redesign/
  CONTRACT.md          # leader 冻结契约（不改）
  00-brief.md          # 平台/画布/范围/清单（core）
  README.md            # 本文件（core）
  build.mjs            # 零依赖构建器（core）
  index.html           # 生成：总索引
  views/<group>--<id>.html  # 生成：单文件视图
  shots/               # 截图（core 只写 core-*）
  src/
    tokens.css         # core：真源 token 拷贝 + reset + 桌面墙纸模拟
    shell.css          # core：面板壳 / free 舞台 / dock / index / 壳示例样式
    shell.js           # core：主题切换、?theme=dark 保留、? 速查快捷键
    domains/*.css      # 各域作者写；以 .rd-<domain> 作用域
    views/<group>/<NN-id>.html  # 各域作者写片段
```

## 5. 已知限制

- 外壳底带为静态演示数据（CPU 38% / 内存 82% / v0.4.2 · 采样中），不随片段变化；真实采样数值由片段内容自行演示。
- 页签与 `?` 按钮的链接目标存在性在**构建时**判定：新建 `panel/<id>` 或 `global/shortcuts-sheet` 片段后必须重新 build 才会变成可点链接。
- `?theme=dark` 只在同目录相对链接（页签、`?`、dock 返回索引）间自动保留；片段内自己写的跨页链接若需保留主题，请读取 `location.search` 或加 `data-rd-keep-theme`。
- 未提供 `src/icons.mjs` / `src/charts.mjs` 共享脚本：片段均为纯 HTML + 内联 SVG / 内联脚本；确有需要时由 core 统一补充。
- dock 在窄视口（≤520px 宽或 ≤660px 高）隐藏，避免覆盖 432×560 主面板窗口；此时用 `?theme=dark` 切深色。free 视图的 dock 在画布下方 56px 留白带内（absolute 于 stage），不遮挡画布内容；在 1280×800 视口下需向下滚动 76px 才能看到 dock 带。
- 根元素使用 `body` 的桌面墙纸模拟背景（浅色为蓝紫暖色渐变，深色为深蓝紫渐变），不请求外部图片。
- `backdrop-filter` 仅在 `.rd-win` 与 dock 上使用（模拟原生毛玻璃）；其它表面均走 token，避免大面积模糊。
- 未实现跨视图状态共享（每个视图是独立单文件、独立 DOM）；同一片段内的交互自包含即可。
