# M16.4 · 标注气泡 / 贴纸 / 智能擦除 / 选择编辑补强（P1-4 剩余）

> 分支 `m164/annot-bubble`（基线 `455f451`）。契约先行：字段 / 行为 / 默认值先冻结在此，再落实现。
> 调研依据：[04-M16-截图贴图深挖](../research/04-M16-截图贴图深挖.md) P1-4 剩余（ShareX Smart Eraser / 语音气泡 / 标注对象编辑；kImageAnnotator Sticker；CleanShot / iShot 选中对象样式）。

## 范围与优先级

- A（必做）：气泡标注 `SpeechBubble`（slug `bubble`）— 圆角矩形 + 左下尾巴 + 文字；Canvas 与 Rust 压平双端实现；拖拽创建后输入文字；双击选中对象改字；旧 sidecar 兼容。
- B（必做）：贴纸 / 叠加图 `Sticker`（slug `sticker`）— 工具条「贴纸」按钮从文件选择器选 PNG/JPEG；sidecar 内嵌 data URL（base64）；Canvas 与 Rust 合成双端实现；重启 / 历史重开可渲染；体积与尺寸限制给中文提示。
- C（必做）：智能擦除 `Eraser`（slug `eraser`）— 新工具（键 `e`）；落笔（pointerdown）取起点底图像素色写入该标注 `style.color`，之后用圆头笔刷沿轨迹覆盖；Canvas 与 Rust 双端实现；不做 AI 修复。
- D（必做，选择编辑补强）：选中对象缩放（四角手柄）、复制（⌘D / 选择选项行按钮）、层级上移 / 下移（⌘] / ⌘[ 与按钮）、选中对象改字号（颜色 / 线宽沿用 M16.3）；undo/redo 可还原；历史 sidecar 重开后可编辑。
- E（必做）：core 新 kind 序列化 / 渲染单测、旧 JSON 兼容；UI `editing.ts` / `bubble.ts` / `sticker.ts` 纯逻辑单测；现有测试不回归。
- 不做：AI 修复 / 对象移除、贴纸旋转 / 透明度 / 多图层、气泡尾巴方向可调、贴纸裁剪、放大镜 zoom、自由套索。

## 1. 语义定稿

### 1.1 气泡 `bubble`
- 几何：`start` / `end` 归一为气泡**主体**矩形（`Rect::between` / `normRect`）；尾巴由主体矩形纯函数推导，不单独存字段（缩放 / 移动时随主体联动）。
- 主体：圆角矩形，圆角半径 `BUBBLE_CORNER_RADIUS = 10`（pt，按 scale 缩放，不超过主体短边一半）。填充固定纯白 `#FFFFFF`（`BUBBLE_FILL`），描边用 `style.color` / `style.lineWidth`，实线（忽略 `dashed` / `filled`）。
- 尾巴：左下角朝左下的小三角，`bubble_tail(rect)` 与 UI `bubbleTail(rect)` 同一公式：
  - `half = clamp(rect.w * 0.08, 4, 10)`、`baseX = rect.x + rect.w * 0.22`、`drop = clamp(rect.h * 0.22, 6, 18)`；
  - `baseLeft = (baseX - half, rect.max_y)`、`tip = (baseX - half * 2.2, rect.max_y + drop)`、`baseRight = (baseX + half, rect.max_y)`。
  - 画序：主体填充 → 主体描边 → 尾巴填充（盖住尾巴根部的主体描边）→ 尾巴两腰描边（`baseLeft → tip → baseRight`，不闭合）。
- 文字：`annotation.text`，字号 `style.text.size`（DPI 缩放同既有文字），颜色 `style.color`，粗体 `style.text.bold`；气泡内边距 `BUBBLE_PADDING = 10`（pt）；按宽度自动换行（逐字符测量 / 逐字符 wrap，`\n` 硬换行），每行居中、整块在主体内垂直居中；行高 `1.25 × fontSize`。
- 退化：`text.trim()` 为空，或主体矩形宽 / 高 < 2pt → 不落指令 / 不落表（新建气泡在拖拽结束后先弹出文字输入，提交文字时才落表）。
- Rust 文字仍是内置 5×7 点阵（非 ASCII 画占位框，既有取舍）：中文气泡的 Canvas 压平正确，Rust 回退路径下文字为占位框（见「未验证 / 已知限制」）。

### 1.2 贴纸 `sticker`
- 几何：`start` / `end` 归一为贴纸目标矩形（保持图片来源宽高比，由插入时计算；用户可再拖四角缩放）。
- 资源引用：`Annotation.image`（JSON 字段 `image`）= 原始图片的 data URL 字符串（`data:image/png;base64,...` 或 `data:image/jpeg;base64,...`），随 sidecar / 历史重开 / DTO 一起持久化——不依赖外部路径，跨重启可渲染。非贴纸标注该字段省略（sidecar 不写空串）。
- 限制（UI 入口校验 + Rust 兜底）：格式仅 PNG / JPEG（按 MIME 或扩展名 `.png/.jpg/.jpeg`）；文件 ≤ `MAX_STICKER_BYTES = 2 MiB`；解码后单边 ≤ `MAX_STICKER_SIDE = 4096` px；不满足给中文 toast（「贴纸仅支持 PNG / JPEG 图片」「贴纸图片不能超过 2 MB」「贴纸图片尺寸不能超过 4096 px」）。Rust 合成遇到超限 / 解码失败 / 空数据：不绘制（不崩、不改其它图元）。
- 插入：工具条「贴纸」按钮 → 隐藏 `<input type=file accept="image/png,image/jpeg">`；需已有选区（无选区 toast「请先框选区域再添加贴纸」）；按选区 60% 内等比适配居中，最小边不小于 24pt；新建后切到选择工具并选中该贴纸。
- Canvas 绘制：`drawImage` 等比铺满目标矩形（`imageSmoothingEnabled = true`）；图片未解码完成时画 25% 灰占位，解码完成后自动重绘（模块级缓存 + 重绘回调）。
- Rust 绘制：`DrawCmd::Sticker { rect, data }`（data 为解码后的原始 bytes，由 desktop DTO 层 base64 解码）；`yilan-platform` 用 `image::load_from_memory` 解码 RGBA，按目标矩形逐像素最近邻采样并 source-over 混合；`DrawCmd` 在 `render::plan` 里从 core `Annotation.image: Vec<u8>` 克隆。

### 1.3 智能擦除 `eraser`
- 新工具 `eraser`（label 擦除，键 `e`），几何走 `points`（与 freehand 同：`uses_points()`，少于 2 点退化）；`start` / `end` 同 freehand 取首尾点。
- 落笔时（Overlay `makeAnnotation("eraser", point)`）从底图取起点像素色（`sampleBackdropColor(backdrop, point, scale)`），写成该标注的 `style.color`（不透明 `#RRGGBB`）；取色失败沿用当前默认色。之后该轨迹用此颜色覆盖，不再随底图变化——历史重开 / Rust 重渲染仍得到同一颜色。
- 笔刷宽度：`max(style.lineWidth × 4, 12)` pt（core `ERASER_WIDTH_FACTOR = 4.0`、`ERASER_MIN_WIDTH = 12.0`；UI 同值），圆头圆角（`lineCap/lineJoin = round`）；实线（忽略 `dashed`），不做平滑（忽略 `smooth`）。
- Rust：仍复用 `DrawCmd::StrokePath`（颜色 = style.color，width = `max(stroke_width(line_width × 4), 12 × scale)`，`dashed: false`）。

### 1.4 选择编辑补强
- 选中对象四角手柄：沿用 `renderScene` 已画的四角 5pt 方块（bbox 外扩 2pt 的虚线框）；`hitAnnotationHandle` 只命中四角（容差 8pt）。拖动按 `resizedAnnotation(annotation, handle, point, area)` 更新：
  - 区域型（rectangle / ellipse / mosaic / blur / spotlight / magnify / bubble / sticker）：`resizeRect` 改 bbox，`start = (x,y)`、`end = (x+w,y+h)`；
  - 轨迹型（line / arrow / freehand / highlight / eraser）：`start` / `end` / 全部 `points` 按新旧 bbox 线性映射（线宽 / 字号不变）；
  - text：以高度比缩放 `style.fontSize`（8..200 取整），`start` 移到新 bbox 左上；number：以宽度比缩放字号，`start` 移到新 bbox 中心；watermark 不参与缩放（返回原标注）。
  - 最小边长 `MIN_ANNOTATION_SIDE = 8` pt；目标点先夹到选区 `area` 内；纯逻辑在 `editing.ts`。
- 复制：`⌘D` 或选择选项行「复制」按钮；`duplicateAnnotation(annotations, id, newId, dx=12, dy=12, area)` 克隆（含 text / points / image / style / kind），新 `id`、`z = max(z)+1`、平移 (12,12) 并夹在选区内（`clampMoveDelta`），选中新副本；先入撤销栈。
- 层级：`⌘]` 上移 / `⌘[` 下移，或选项行「上移」「下移」按钮；`raiseAnnotation` / `lowerAnnotation` 与相邻更高 / 更低 z 互换（无相邻则不变），保持渲染按 z 升序；先入撤销栈。
- 样式：选中对象后工具条颜色 / 线宽（M16.3）与**字号**（本轮补齐）都改该对象并 `pushHistory()`；无选中时改新标注默认值。工具条显示选中对象的当前颜色 / 线宽 / 字号。
- 文字编辑：`select` 工具下双击 `text` 或 `bubble` 对象 → 复用覆盖层文字输入框，预填现有文字；提交时 `pushHistory()` 后更新该对象 `text`（空串不提交）。气泡新建：拖拽结束后弹出输入框，提交才落表。
- 删除与 Esc 保持 M16.3 口径；undo/redo 快照仍只含 `selection + annotations`（选中 id 不在快照内，撤销后若不存在则清空）。
- 历史重开：`historyEdit` 的 sidecar 标注原样载入（含 `image`、`bubble`、`eraser`），`serial = max(id)+1`；选择工具即可点选 / 拖 / 缩放 / 复制 / 层级 / 改字 / 删除；保存走既有 `snip_history_commit`（annotations 为原始 JSON，新字段自动保留）。

### 1.5 兼容 / 无设置键 / 无 schema 变更
- 旧 sidecar / DTO（无 `image`、无新 kind）行为不变：`AnnotationDto.image` 走 `#[serde(default)]`，core `Annotation::image` 默认空 `Vec`，`StyleDto` 字段不变。
- 新 sidecar JSON 字段：仅 sticker 写 `"image":"data:image/...;base64,..."`；其它标注不写 `image`。`id` / `z` / `style` / `text` / `start` / `end` / `points` 不变。
- 不新增设置键（KEYS 不变）、不新增命令、不改 store schema（`LATEST_SCHEMA_VERSION` 保持 10）、不改 `rows.rs` / `table.rs` / `defaults.ts` / `types.ts`(settings) / `catalog.ts` / `mock.ts`。
- core `AnnotationKind::ALL` 13 → 16：`Rectangle, Ellipse, Line, Polyline, Arrow, Freehand, Mosaic, Blur, Text, Number, Spotlight, Watermark, Magnify, SpeechBubble, Sticker, Eraser`；slug 依次 `…, magnify, bubble, sticker, eraser`；label `气泡 / 贴纸 / 擦除`。

## 2. 契约表

| 层 | 字段 / 符号 | 类型 | 默认 | 说明 |
|---|---|---|---|---|
| core `AnnotationKind` | `SpeechBubble` | enum | — | slug `bubble`，label `气泡`，is_region=true |
| core `AnnotationKind` | `Sticker` | enum | — | slug `sticker`，label `贴纸`，is_region=true |
| core `AnnotationKind` | `Eraser` | enum | — | slug `eraser`，label `擦除`，uses_points=true |
| core `Annotation` | `image: Vec<u8>` | 原始 bytes | `Vec::new()` | 仅 Sticker 使用；由 DTO `image`（data URL）base64 解码得到 |
| core `render` 常量 | `BUBBLE_CORNER_RADIUS=10` / `BUBBLE_PADDING=10` / `BUBBLE_FILL=#FFFFFF` / `BUBBLE_LINE_HEIGHT=1.25` | f64 / Rgba | — | Canvas 同名同值 |
| core `render` 常量 | `ERASER_WIDTH_FACTOR=4.0` / `ERASER_MIN_WIDTH=12.0` | f64 | — | 擦除笔宽 = max(lineWidth×4, 12) pt |
| core `render` 常量 | `MAX_STICKER_BYTES=2 MiB` / `MAX_STICKER_SIDE=4096` | usize / u32 | — | UI 校验同值 |
| core `DrawCmd` | `SpeechBubble { rect, tail:[Point;3], radius, padding, fill, border, width, text, text_size, bold }` | enum variant | — | 像素坐标；`fill` 固定白，`border`=style.color |
| core `DrawCmd` | `Sticker { rect, data: Vec<u8> }` | enum variant | — | data = 原始图片字节（PNG/JPEG） |
| core 纯函数 | `bubble_tail(Rect) -> [Point;3]` / `rounded_rect_points(Rect, f64) -> Vec<Point>` | fn | — | 平台描边 / 填充复用 |
| desktop `AnnotationDto` | `image: String` | camelCase JSON `image` | `""`（serde default） | data URL；sidecar 空时省略 |
| desktop `StyleDto` | （不变） | — | — | 颜色 / 线宽 / 字号沿用既有字段 |
| sidecar JSON | `image`（可选） | string | 缺省 = 无 | 仅 Sticker 写入；`rebased` 只平移 start/end/points，不动 image |
| UI `ToolKind` | `"bubble" \| "sticker" \| "eraser"` | union | — | 同时是 Annotation.kind |
| UI `Annotation` | `image?: string` | data URL | 缺省无 | 与 DTO / sidecar 同名字段 |
| UI `TOOLS` | `bubble`（键 `p`，label 气泡）、`eraser`（键 `e`，label 擦除） | ToolMeta | — | 共 18 项（`TOOLS.length`） |
| UI `Toolbar` | 「贴纸」按钮 + `onSticker` | prop | — | 触发隐藏 file input（accept PNG/JPEG） |
| UI `Toolbar` | `selected?: boolean`、`onDuplicate` / `onRaise` / `onLower` / `onDelete` | props | false / 可选 | `tool === "select"` 时显示选项行按钮 |
| UI 键位 | `⌘D` duplicate、`⌘]` raiseZ、`⌘[` lowerZ | KeyAction | — | 有选中对象时生效 |
| 设置键 | 无新增 | — | — | KEYS 不变 |
| 命令 | 无新增 | — | — | 既有 `snip_commit` / `snip_compose_preview` / `snip_history_commit` 的 DTO 自带 `image` |
| store schema | 不变（10） | — | — | 不触 store |

## 3. 实现落点（file:line）

- **core 模型** `crates/yilan-core/src/snip/annotation.rs`：新 kind :29-33、`ALL` :37-57、label :71-73、slug :93-95、`uses_points` :105、`is_region` :118-119、`Annotation.image` :345、默认初始化 :364、`is_degenerate` :416-430（气泡 / 贴纸 / 擦除）；单测 :636（`bubble_sticker_and_eraser_degeneracy`）、:474（16 kind slug/label）。
- **core 渲染** `crates/yilan-core/src/snip/render.rs`：常量 :35-49（`BUBBLE_*` / `ERASER_*` / `MAX_STICKER_*`）、`DrawCmd::SpeechBubble` / `Sticker` :211-227、`plan_one` 的 SpeechBubble :459、Sticker、Eraser :487（复用 `StrokePath`，笔宽 `max(lineWidth×4, 12)×scale`）、`bubble_tail` :556、`rounded_rect_points` :571；单测 `tests/render.rs` :515 / :567 / :590 / :624。
- **platform 光栅化** `crates/yilan-platform/src/snip/compose/raster.rs`：`apply` 分支 :112-135、`speech_bubble` :502（圆角主体 + 尾巴 + 居中折行文字）、`sticker` :528（`image::load_from_memory` 解码 + 最近邻缩放 + source-over，超限/坏图跳过）；`compose/text.rs:23` `wrap_lines`；单测 `tests/compose.rs` :374（气泡填充/描边/尾巴像素）、:394（2×2 贴纸放大四象限像素）、:420（坏数据不崩不变）、:432（擦除覆盖采样色）。
- **desktop DTO** `apps/yilan-desktop/src/snip/commands.rs`：`AnnotationDto.image` :170、`to_core_annotations` base64 解码 :652、单测 :1025；`apps/yilan-desktop/src/snip/commit_flow.rs`：空 image 不写 sidecar :101、单测 :514。既有 `snip_history_backdrop/commit` 以 `serde_json::Value` 透传 annotations，新字段自动保留 / 重开。
- **UI 纯逻辑** `ui/src/lib/snip/bubble.ts`：`bubbleTail` :15、`wrapBubbleLines` :31、常量 :6-13；`sticker.ts`：`stickerFileError` :21、`stickerSizeError` :33、`fitStickerRect` :44；`editing.ts`：`hitAnnotationHandle` :138、`resizedAnnotation` :172、`duplicateAnnotation` :213、`raiseAnnotation` :230、`lowerAnnotation` :248、eraser bbox :59-74、常量 :11-15；`keys.ts` :46-49（⌘D / ⌘] / ⌘[）与 :14-16；`tools.ts` :29-30（bubble/eraser）；`prefs.ts:177`（气泡滚轮调字号）。
- **UI Canvas** `ui/src/lib/snip/annotations.ts`：退化判定 :39-47、绘制分支 :146-152（bubble/sticker/eraser）、`drawSpeechBubble` :188、`preloadSticker` :240、`drawSticker` :265；`ui/src/lib/snip/types.ts` `ToolKind` + `Annotation.image`。
- **UI 交互** `ui/src/lib/snip/Overlay.svelte`：导入 :26-39、`setStickerRedraw` :363、选择工具手柄命中 :551、`resizeAnnotation` 拖拽 :680、气泡新建（pointerup → 输入） :717、`makeAnnotation` 擦除落笔采样 :728、`openBubbleText` :768、`onStickerFile` :822、`ensureStickersLoaded` :876、`applyFontSize` :959、`duplicateSelected` :969、`raiseSelected` :981、`lowerSelected` :991、`onDoubleClick` :1002、压平前 ensureStickersLoaded :1128/1189/1267/1618、键位 switch :1408-1414、canvas `ondblclick` :1704、Toolbar props :1771-1792、隐藏 file input :1827。
- **Toolbar** `ui/src/lib/snip/Toolbar.svelte`：`onSticker` / `selected` / `onDuplicate` / `onRaise` / `onLower` / `onDelete` props、贴纸按钮（actions 行）、`tool === "select"` 选项行（复制 / 上移 / 下移 / 删除）。

## 4. 验收命令与真实输出

均在 worktree `/Users/bsfeng/IdeaProjects/look-wt-m164-annot-bubble` 执行；日志在 `/tmp/m164-annot-*.log`，命令以 `(cmd > log 2>&1; echo exit=$?)` 取真实退出码（未接 `tail`）：

| 命令 | 真实结果 | 日志 |
|---|---|---|
| `cargo test -p yilan-core snip::` | **211 passed / 0 failed**（含本轮新增 5 条：新 kind 退化 / 气泡计划 / 贴纸计划 / 擦除计划 / 圆角与尾巴），`core_exit=0` | `/tmp/m164-annot-core.log` |
| `cargo test -p yilan-platform snip::` | **58 passed / 0 failed**（含本轮新增 4 条像素用例：气泡 / 贴纸 / 坏贴纸 / 擦除），`platform_exit=0` | `/tmp/m164-annot-platform.log` |
| `cargo test -p yilan-desktop snip::` | **50 passed / 0 failed** + 0 doc（含本轮新增 2 条：DTO 映射 / sidecar image），`desktop_exit=0` | `/tmp/m164-annot-desktop.log` |
| `cargo ck` | **exit 0**（0 error / 0 warning，`Finished dev profile`） | `/tmp/m164-annot-ck.log` |
| `cargo lint` | **exit 0**（`Finished dev profile in 12.87s` 末次复跑，clippy -D warnings） | `/tmp/m164-annot-lint.log` |
| `cargo fmt --all -- --check` | 首次 **exit 1**（新测试格式），`cargo fmt --all` 后复跑 **exit 0** | `/tmp/m164-annot-fmt.log` |
| `pnpm --dir ui check` | **0 errors / 0 warnings**，`check_exit=0` | `/tmp/m164-annot-ui-check.log` |
| `pnpm --dir ui test` | **tests 151 / pass 151 / fail 0**（含新增 editing 5 + bubble 3 + sticker 3 + keys 1），`test_exit=0` | `/tmp/m164-annot-ui-test.log` |
| `pnpm --dir ui build` | **exit 0**（✓ built in 1.18s，末次复跑） | `/tmp/m164-annot-ui-build.log` |
| `git diff --check` | **exit 0** | 终端输出 |
- 首次 UI 校验：`svelte-check` 1 error（`Overlay.svelte:679` `drag` 可能为 null），捕获 `handle` 常量后复跑 0/0；UI 单测首轮 2 处断言失败（复制标注的 style 需独立对象；Retina 贴纸居中 y 期望算错），修复后 151/151。
- UI 依赖：`ui/node_modules` 初始缺失，`pnpm install --frozen-lockfile --offline` 已跑（exit 0，594ms，`/tmp/m164-annot-pnpm-install.log`），未改 lockfile。

## 5. 未验证项

- **真机 Tauri 覆盖层未手测**：气泡拖拽 → 输入法输入 → 落表、双击改字、四角手柄拖缩、⌘D / ⌘] / ⌘[ 按键在 macOS webview 的传递、文件选择器弹出与贴纸真机解码、历史重开编辑后再次保存。本 worktree 只跑纯逻辑 / svelte-check / build / Rust 单测；Overlay pointer / key 接线无 DOM 级自动化。
- **Canvas ↔ Rust 像素逐点对照未自动化**：气泡文字字体不同（Canvas 系统字体 / `measureText` vs Rust 5×7 点阵，中文在 Rust 回退路径为占位框）；贴纸 Rust 最近邻 vs Canvas 平滑缩放；气泡圆角 / 尾巴 / 描边 / 填充和贴纸四象限 / 擦除覆盖各有独立像素断言，未做同图逐像素 diff。
- **历史重开新 kind 的端到端未真机验证**：`snip_history_backdrop/commit` 原样透传 JSON（`image` 字段随 sidecar 保留），逻辑链路已读码确认 + DTO/sidecar 单测覆盖，缺真机证据。
- **大贴纸开销**：2 MiB data URL 经 IPC / sidecar 的体积与性能未测；只验证上限校验与 Rust 跳过坏数据。

## 6. 未做项 / 已知限制

- 贴纸旋转 / 透明度 / 裁剪 / 多图层 / 资源去重未做；仅 PNG / JPEG 以 data URL 内嵌 sidecar（同一贴纸每个 sidecar 各存一份）；无「编辑已插入贴纸」入口（重选文件重新添加）。
- 智能擦除是「取起点单色圆头笔刷」的简化：不做邻近色平均 / 多点采样 / AI 修复 / 羽化 / 透明度渐变；颜色在落笔时冻结（历史重开即该冻结色）。
- 气泡尾巴固定左下方向不可调；文字超宽逐字符折行但不自动缩小 / 截断，行数过多可能超出主体矩形；Rust 回退压平的中文文字为占位框（沿用既有文字限制）。
- 对象缩放只有四角手柄（无八向边手柄）；bbox 宽或高为 0 的直线 / 轨迹不可缩放（`hitAnnotationHandle` 要求宽高 > 0）；文字水平缩放不跟随（只按高度比改字号）；水印不支持缩放；贴纸缩放不锁定宽高比（可自由拉伸）。
- 层级只有上移 / 下移（与相邻 z 互换），无置顶 / 置底 / 多选；复制偏移固定 (12,12) 并夹在选区内。
- 不新增设置键 / 命令 / store schema（store 仍 10）；`snip.toolbar.actions` 已有白名单的用户需在设置页手动勾入新工具 `bubble` / `eraser`（默认空 = 全部显示）；「贴纸」为固定按钮，不在 `TOOLS` 列表。
- 共享文件风险：本任务未改 `settings2/keys/{table,rows,tests}.rs`、`ui/src/lib/settings/{defaults,types,catalog,mock}.ts`、`apps/yilan-desktop/src/lib.rs`；改动集中在 `crates/yilan-core/src/snip/{annotation,render}.rs`、`crates/yilan-platform/src/snip/compose/{raster,text}.rs`、`apps/yilan-desktop/src/snip/{commands,commit_flow}.rs`、`ui/src/lib/snip/{types,tools,keys,prefs,editing,annotations,Overlay,Toolbar}.ts/svelte` 与新增 `bubble.ts` / `sticker.ts` / 测试。与并行任务可能重叠的只有 core `annotation.rs` / `render.rs`（若别的标注任务也动）及 `commands.rs`。
