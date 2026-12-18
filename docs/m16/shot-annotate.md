# M16.3 · 截图标注打磨（选择编辑 / 放大镜标注 / 箭头样式与画笔平滑）

> 分支 `m16/shot-annotate`（基线 `c1753cd`）。契约先行：字段/行为/默认值先冻结在此，再落实现。

## 范围与优先级

- A（必做，P1-4a）：选择工具 — 点选已有标注、拖动移动、Delete/Backspace 删除、改颜色/线宽、undo/redo 还原；历史 sidecar 重开后仍可选中编辑。
- B（必做，P1-4b）：新标注类型 `Magnify`（slug `magnify`）— Canvas 与 Rust `compose` 双端渲染 2x 圆形放大镜气泡；旧 sidecar 向后兼容。
- C（部分完成，P1-4c）：箭头三式（经典 / 双向 / 实心）+ 画笔平滑开关；气泡未做（见文末）。
- 不做：贴纸/资源引用、智能擦除（P1-4d/e），缩放/复制/层级调整。

## A. 可选对象编辑

### 数据与状态（仅覆盖层 UI，不新增持久化字段）

- `ToolKind` 新增 `"select"`（工具条元数据 `TOOLS`：label 选择 / key `v`）。它是交互工具，不是可落盘的标注 kind。
- 选中状态 `selectedId: number | null` 只存在 Overlay 内存，不进 sidecar / DTO / snapshot；撤销/重做只回滚标注与选区，选中 id 若在新标注表中不存在则清空。
- 命中与移动纯逻辑放 `ui/src/lib/snip/editing.ts`。**理由**：选择是 Canvas 坐标系（屏本地点）与 UI 交互状态，不参与 Rust 合成 / IPC；与 `Annotation` TS 类型同源，避免跨语言重复实现命中口径；可用 `node --test` 直接单测。

### 几何口径（`editing.ts`）

- `HIT_TOLERANCE = 6`（点）：包围盒向四周外扩 6pt 后做点包含。
- 包围盒 `annotationBounds(annotation, area)`：
  - 区域型（rectangle / ellipse / mosaic / blur / spotlight / magnify）：`normRect(start, end)`。
  - line / arrow：`normRect(start, end)`。
  - polyline / freehand / highlight：`points` 的最小外接矩形。
  - text：左上为 start，宽 `max(fontSize, 文本长度 × fontSize × 0.6)`，高 `fontSize × 1.2`（按渲染字号近似，不测量真实字形）。
  - number：圆心 start，半径 `max(11, fontSize × 0.78)` 的正方形包围盒（与 Canvas/序号圆底一致）。
  - watermark：用 `watermarkOrigin(anchor ?? "bottomRight", area, 同上文本估算)` 定位；无 `area` 时不可命中。
- 命中顺序：按 `z` 降序（同 z 取数组中靠后者）；返回第一条包含该点的标注；没有返回 `null`。
- `translateAnnotation(annotation, dx, dy)`：克隆并同时平移 `start`、`end` 与全部 `points`，不改变尺寸/样式/文字。
- `clampMoveDelta(bounds, area, dx, dy)`：限制位移使包围盒留在 `selection` 内；包围盒本身大于选区时该轴位移归零。
- 删除：`deleteAnnotation(annotations, id)` 返回新数组，不重排其它 id/z。
- 样式：`updateAnnotationStyle(annotations, id, patch)` 返回新数组（仅改给定字段）。

### 交互行为（Overlay.svelte）

- 选择工具：`pointerdown`（选区内）→ 命中则设置 `selectedId` 并进入移动拖拽；未命中清空选中（不移动选区、不新建标注）。
- 拖动：首次产生非零位移时先 `pushHistory()`（记录拖动前快照），之后实时更新；`pointerup` 不重复入栈。纯点击（无位移）只选中，不改撤销栈。
- Delete / Backspace：有选中对象 → 删除它（先 `pushHistory()`，清空选中）；无选中 → 保持原行为「删最后一条」。
- 工具栏颜色 / 线宽：有选中对象时工具栏显示该对象的 `style.color` / `style.lineWidth`，点击把新值写入选中对象并 `pushHistory()`；无选中时仍改「新标注默认样式」。字号仍只改新标注默认字号。
- 选中轮廓：`renderScene` 在选区裁剪内绘制 1.5px 虚线 `#0A84FF` 包围盒 + 四角 5px 方块；仅覆盖层显示，不进 Canvas 压平 / Rust 落盘。
- Esc：有选中对象时先清空选中并拦截（不退出截图）；无选中保持 Esc 取消截图。
- 选区移动/缩放手柄在 `tool === "select"` 时停用（避免与对象拖拽混淆）；切回移动（tool=null）仍可移动选区。
- 历史重开（`historyEdit`）：sidecar 的 annotations 原样载入（补 `points: []`），`serial = max(id)+1`；tool 初始为 null，用户点选选择工具后即可点选、拖动、删除、改色、改线宽，保存走既有 `commitHistoryEdit`。
- 旧 sidecar 无新字段：`style` 缺失字段沿用既有默认/读取逻辑，选中逻辑对可选 `anchor` 兜底。

## B. 放大镜标注 `Magnify`

### 模型（`crates/yilan-core/src/snip/annotation.rs`）

- `AnnotationKind::Magnify`，slug `magnify`，label `放大`；`ALL` 从 12 → 13；`is_region()` 为 true；`is_degenerate()` 与其它区域型一致：`w < 2 || h < 2`。
- 几何：`start` / `end` 是气泡在屏本地点的矩形（可反向拖拽，按 `Rect::between` 归一）；不是源选区。
- 源区域：与气泡同中心，宽高各为气泡的 `1 / MAGNIFY_FACTOR`，`MAGNIFY_FACTOR = 2.0`（固定 2x，本轮无 zoom 字段）。
- 样式：`style.color` 为气泡描边色，`style.line_width` 为描边线宽；`filled` / `dashed` / 文字样式忽略。
- 形状：气泡内切椭圆裁剪（宽高相等时为正圆）。

### 渲染

- 前端 `annotations.ts::drawMagnify`：从**未加标注的底图** `options.backdrop` 取源区域（源坐标 × `imageScale`），画入气泡矩形并裁剪到椭圆；随后按 style 描边椭圆。底图缺失/未解码时以 35% 当前色填充占位（与马赛克降级一致）。
- Rust core `render::plan_one`：输出 `DrawCmd::Magnify { rect, source, border, width }`；`rect` 为气泡像素矩形（不预裁剪，越界由光栅化按位图边界裁），`source` 按未裁剪的气泡中心与 2x 计算；宽高 ≤0/退化/完全越界不出指令。`width = view.stroke_width(line_width)`。
- Rust platform `compose`：`Bitmap::apply_with_source(commands, background)` 使放大镜从**原始底图**（任何标注绘制前）最近邻采样；气泡内像素按 `source → rect` 线性映射，越界源坐标夹到图边；最后按 `ellipse_outline` 描边。公开 `Bitmap::apply` 保留（内部克隆自身作 source，兼容既有调用与测试）。
- 语义与几何双端一致；像素级抗锯齿/重采样不要求逐像素相同（Canvas 平滑采样 vs Rust 最近邻）。历史压平：覆盖层有 Canvas payload 时走 payload；无 payload 回退 `compose_png` 同样绘制 Magnify。
- DTO / sidecar：`AnnotationDto.kind = "magnify"` 经既有 `AnnotationKind::from_slug` 转 core，无新 DTO 字段；sidecar 仍是原 JSON 形状；重开 rebase 平移 `start`/`end`。
- 工具栏：`TOOLS` 新增 `{ kind: "magnify", label: "放大", key: "g" }`（`g` 未被占用）；选工具后按普通区域型拖拽创建（`makeAnnotation("magnify", point)` → pointermove 更新 `end` → pointerup 落表）。

### 默认值 / 兼容

- `MAGNIFY_FACTOR = 2.0`（core 常量与 UI 常量同名同值）。
- 旧 sidecar / DTO（无 magnify、无新字段）行为不变；`StyleDto` 新增字段为 `arrowStyle` / `smooth`，均走结构级 `#[serde(default)]` 兜底。
- `AnnotationKind::ALL.len()` 钉值测试 12 → 13；不触碰 settings keys / store schema（无新设置键）。

## C. 风格扩展（P1-4c 部分）

### 字段（`Style` / `StyleDto` / `AnnotationStyle`）

- `Style.arrow_style: ArrowStyle`（core 枚举 `Standard` / `Double` / `Filled`，slug `standard` / `double` / `filled`），默认 `Standard`。
- `Style.smooth: bool`，默认 `false`（保持既有 Rust 直线口径）；true = 画笔 / 折线按二次曲线平滑。
- `StyleDto.arrow_style: String` 默认 `"standard"`（camelCase `arrowStyle`，未知 slug 回退 `Standard`）；`StyleDto.smooth: bool` 默认 `false`。旧 JSON 缺字段由 `#[serde(default)]` 补默认。
- TS `AnnotationStyle` 新增可选 `arrowStyle?: "standard" | "double" | "filled"`（缺省 `standard`）与 `smooth?: boolean`（缺省 `false`）。旧 sidecar 无字段按缺省渲染。
- 无新设置键：`arrowStyle` / `smooth` 是标注级字段，工具条选项默认每会话 `standard` / 关。

### 渲染口径

- `standard`：单头开放 V 形描边（Canvas 从旧「实心三角」改为开放 V，与 Rust 既有 `arrow_head` 两翼描边对齐）。
- `double`：线身 + 两端各一个开放 V 形头（Rust 3 条 StrokePath；Canvas 同样）。
- `filled`：线身 + 实心三角头：Canvas `fill()`；Rust `DrawCmd::FillPolygon { points, color }`，platform 用奇偶规则 scanline 填充（像素中心判定）。
- `smooth=true`：Canvas `drawPath` 用既有二次曲线中点算法；Rust `smooth_path(points, SMOOTH_STEPS=8)` 按同一曲线采样成折线（每段 8 步），端点保持。点数 < 3 时两端实现都保持原样。
- 工具栏：选 `arrow` 时显示「经典 / 双向 / 实心」选项行；选 `freehand` 或 `highlight` 时显示「平滑 开/关」选项行。`makeAnnotation` 把当前 `arrowStyle` / `smooth` 写进新标注 `style`。

### 兼容 / 风险

- 旧 Canvas 箭头默认是实心三角、旧 Rust 默认是开放 V；本轮统一以 `standard` = 开放 V 为默认（Canvas 外观有轻微变化）。旧 sidecar 缺 `smooth` 时双端都按直线（Canvas 旧版默认平滑，故旧画笔在 Canvas 上有轻微外观变化）。
- 气泡标注（speech bubble）本轮未实现，仍待后续；贴纸 / 智能擦除不在范围。

## 测试与验收（2026-12-18 实测，command 不接 tail）

- 新增测试：core `magnify_plan_uses_bubble_rect_and_half_size_source`（rect/source/width/退化/越界/部分越界）、`arrow_double_and_filled_styles_emit_expected_commands`、`smooth_path_samples_curves_only_when_enabled`、`arrow_style_slugs_round_trip_and_defaults`；platform `magnify_blows_up_original_background_inside_ellipse`（椭圆内取原始底图红/蓝、绿覆盖不算、椭圆外不变、描边绿）与 `fill_polygon_fills_triangle_interior_only`；desktop `annotation_dto_maps_magnify_and_old_json_uses_defaults`（旧 JSON 默认值 + magnify 映射 + arrowStyle/smooth 字段）；UI `editing.test.ts`（z 序命中/容差/文字序号水印近似盒/平移夹取/删除改样式）与 `magnify.test.ts`（2x 源几何）。
- `cargo fmt --all -- --check` → exit 0；`cargo ck` → exit 0；`cargo lint` → exit 0。
- `cargo test -p yilan-core snip` → exit 0（test result: ok. 197 passed; 0 failed）。
- `cargo test -p yilan-platform snip` → exit 0（52 passed; 0 failed）；`cargo test -p yilan-desktop snip` → exit 0（35 passed; 0 failed + 0 doc）。
- `cd ui && pnpm --config.verify-deps-before-run=false check` → exit 0（svelte-check 0 errors / 0 warnings）；`test` → exit 0（tests 125, pass 125, fail 0）；`build` → exit 0（built in ~1s）。
- 环境备注：主仓 `ui/node_modules` 的包软链指向已删除的 `/private/tmp/m10-hotkey-ui`，按派发软链后二进制不可用；已在 worktree 内删除软链并 `pnpm install --frozen-lockfile --offline`（exit 0，不改 lockfile）。`node_modules` 被 gitignore。

## 未验证 / 未完成 / 风险

- 未做真机（Tauri 覆盖层）交互手测与截图验收：本 worktree 只跑单测/类型/构建；选中轮廓、工具栏实际观感、真机拖拽手感待 leader/真机验收。
- 自动化只覆盖纯逻辑与 Rust 像素；Overlay.svelte 的 pointerdown/move/up 交互接线没有 DOM 级测试（新增 4+1 条纯逻辑测试，125 条 UI 单测全绿不等于真机通过）。
- Canvas 与 Rust 的放大镜重采样算法不同（平滑 vs 最近邻），像素不逐点相等；几何、源区域、描边色一致。
- 选中对象只支持移动 / 删除 / 改色 / 改线宽；不做缩放、复制、层级调整；字号仍只改新标注默认值。
- C 部分完成：箭头三式 + 画笔平滑已双端实现并测试；气泡（speech bubble）未做。
- C 的视觉改动（standard 由实心三角改为开放 V；旧画笔默认由平滑改为直线）已按双端一致口径统一，但未在真机看实际观感；如果 leader 更希望保留旧 Canvas 外观，可把 `standard` 改回实心并同步 Rust。
- 贴纸/叠加图、智能擦除不在范围。
