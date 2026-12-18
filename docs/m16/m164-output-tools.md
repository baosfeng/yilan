# M16.4 · 输出打磨：多图合并 / 旋转缩放（P1-6）

> 分支 `m164/output-tools`（基线 `main@455f451` 的 M16.4 汇合点 `15997a8`）· write scope：`crates/yilan-core/src/snip/{combine.rs,transform.rs,mod.rs}`、`apps/yilan-desktop/src/snip/{history_output.rs,lib.rs 注册}`、`ui/src/lib/snip/{SnipPage.svelte,api.ts,page_api.ts,page.ts,outputTools.ts,outputTools.test.ts,page.test.ts}`、`ui/src/lib/mock.ts`、`docs/m16/m164-output-tools.md`。
> 不新增设置键、不改 store schema、不改 settings 模型/keys 表/行数（背景预设本期不加键，见 §5）。

## 1. 语义定稿

- **多图合并**：输入为历史条目 id 列表（**至少 2 张、最多 12 张**，不能重复）。顺序即阅读顺序；合并读取每条历史的**原图**（`originals/<id>.png`，不叠已有标注/成品），按布局排版到一张新画布。任何一张缺失或损坏都在写盘前报中文错误，不产生成品/历史半成品。
  - 布局 `layout`：`vertical`（竖排，宽度取最宽图，逐张垂直堆叠，水平居中）/ `horizontal`（横排，高度取最高图，逐张水平排列，垂直居中）/ `grid2`（2 列网格，行数 = ceil(n/2)，每列宽取该列最宽图、每行高取该行最高图，单元格内左对齐/顶对齐）。
  - 间距 `gap`：仅图与图之间的间隔，单位像素；缺省 `16`，钳制 `0..=200`。
  - 背景 `background`：`#RRGGBB`（也接受 8 位 hex，但按不透明 `alpha=255` 填充）；缺省 / 空串沿用当前设置 `snip.outputBackground`；非法值报错。
  - 溢出保护（core 唯一口径）：输出单边 `MAX_CANVAS_SIDE = 32768` px、总像素 `MAX_CANVAS_PIXELS = 128_000_000`；超限报「合并后图像过大：W × H px…」；加法/乘法用 u64 计算。
  - 合成结果保存：走 `export::save_selection_output`（复用当前 `snip.outputPreset` / `saveFormat` / `jpegQuality` / `namingTemplate` / `quickSaveDirectoryPath`），**不写剪贴板**；随后写入一条**新历史条目**（新 id、新资产文件），旧条目与旧成品文件保持不变。
- **旋转 / 缩放**：对单条历史的原图先旋转再缩放，另存为**新历史条目**（不覆盖原图）。
  - `rotate`：仅支持 90° 的整数倍；`normalize_rotate(deg) = ((deg % 360) + 360) % 360` → `0/90/180/270`（非 90°倍数报「旋转角度仅支持 90° 的整数倍」）。90°/270° 交换宽高；顺时针为正。
  - `scalePercent`：整数百分比，钳制 `10..=400`（缺省 100）；输出尺寸 = 旋转后尺寸 × 百分比 / 100，四舍五入，至少 1px；同样受 `MAX_CANVAS_SIDE` / `MAX_CANVAS_PIXELS` 溢出保护。像素先按最近邻精确旋转，再用既有 `Bitmap::resized`（Triangle）缩放。
  - `rotate=0` 且 `scalePercent=100`（或未传）→ 报「未指定旋转或缩放」。
  - `rotate` 缺省 0，`scalePercent` 缺省 100；非法参数返回中文错误。
- **派生历史条目口径**：新条目 `id = HistoryFile::next_id(timestamp, &[])`；`mode = "combine" | "transform"`；`format` 为落盘格式（`png`/`jpeg`）；`preset` 为本次实际生效的 `snip.outputPreset` slug；`annotationCount = 0`；`displayId = 0`；`sidecar` 为空标注；`scale = 1.0`；`width/height = 变换/合并后（应用输出预设前）的像素尺寸`（`load_edit` 重开时 `原图像素 / scale` 一致）；`pixelWidth/pixelHeight = 落盘成品的像素尺寸`（`save_selection_output` 应用预设之后，可能与 width/height 不同，例如 `padding` 预设）；`original_path = originals/<new id>.png`（合并/变换后的未加预设 PNG）；`output_path` 为另存成品路径。
- **失败原子性**：先加载并解码全部输入并校验计划，再写成品与新历史；`save_selection_output` 失败直接返回中文错误（无历史）；历史写入失败时删除刚写的成品并返回错误。
- **背景预设**：本期**不新增设置键**；合并工具提供每次操作的背景色/间距输入，背景色缺省沿用现有 `snip.outputBackground`。可复用预设列表与持久化预设列为未做项（§5）。

## 2. 契约表

### 2.1 core（`yilan_core::snip::combine` / `transform`）

```rust
// combine
pub enum CombineLayout { Vertical, Horizontal, Grid2 }   // from_slug: vertical/horizontal/grid2；label: 竖排/横排/2 列
pub const DEFAULT_GAP: u32 = 16;
pub const MAX_GAP: u32 = 200;
pub const MAX_COMBINE_IMAGES: usize = 12;
pub const MAX_CANVAS_SIDE: u32 = 32_768;
pub const MAX_CANVAS_PIXELS: u64 = 128_000_000;
pub struct CombineOptions { layout: CombineLayout, gap: u32, background: Rgba }  // new() 钳 gap、背景 alpha=255
pub struct Placement { x: u32, y: u32, w: u32, h: u32 }
pub struct CombinePlan { output_w: u32, output_h: u32, placements: Vec<Placement> }
pub fn plan(sizes: &[(u32, u32)], options: CombineOptions) -> Result<CombinePlan, String>

// transform
pub const MIN_SCALE_PERCENT: u32 = 10;
pub const MAX_SCALE_PERCENT: u32 = 400;
pub const DEFAULT_SCALE_PERCENT: u32 = 100;
pub fn normalize_rotate(degrees: i32) -> Result<u32, String>
pub fn clamp_scale_percent(percent: i64) -> u32
pub struct TransformPlan { rotate: u32, scale_percent: u32, source_w, source_h, output_w, output_h }
pub fn plan_transform(width: u32, height: u32, rotate: i32, scale_percent: i64) -> Result<TransformPlan, String>
```

- `plan` 错误口径：`sizes.len() < 2` →「至少选择两张截图进行合并」；`> MAX_COMBINE_IMAGES` →「一次最多合并 12 张截图」；零尺寸 →「图像尺寸无效」；超出画布上限 →「合并后图像过大：…」。
- `plan_transform` 错误口径：零尺寸 / 非 90° 倍数 / 超出画布上限 →「变换后图像过大：…」。

### 2.2 desktop（`apps/yilan-desktop/src/snip/history_output.rs`，`lib.rs` 注册）

```rust
#[derive(Serialize)] #[serde(rename_all = "camelCase")]
pub struct HistoryOutputDto { history_id, path, pixel_w, pixel_h, bytes, scale, mode }

#[tauri::command]
pub fn snip_combine_history(ids: Vec<String>, layout: String, gap: Option<i64>, background: Option<String>) -> Result<HistoryOutputDto, String>;
#[tauri::command]
pub fn snip_transform_history(id: String, rotate: Option<i32>, scale_percent: Option<i64>) -> Result<HistoryOutputDto, String>;

// 单测入口（无 tauri）
pub fn combine_impl(store, snip, ids, layout: CombineLayout, gap: Option<i64>, background: Option<&str>, timestamp_ms: i64) -> Result<HistoryOutputDto, String>;
pub fn transform_impl(store, snip, id, rotate: Option<i32>, scale_percent: Option<i64>, timestamp_ms: i64) -> Result<HistoryOutputDto, String>;
```

- 命令入参：JS 侧 camelCase（`scalePercent`）；`layout` 未知 →「未知合并布局：…」；`ids` 重复 →「不能重复选择同一张截图」；历史不存在 →「历史条目不存在：<id>」；原图缺失 →「原图缺失，无法合并/变换：<id>」；原图损坏 →「原图损坏，无法合并/变换（<id>）：…」；背景非法 →「背景色格式无效：<text>（应为 #RRGGBB）」。
- 成功后会调用 `notify_snip_captured` 投递截图完成通知（与历史编辑提交一致）。

### 2.3 UI（`ui/src/lib/snip`）

- `api.ts`：`CombineLayout = "vertical" | "horizontal" | "grid2"`；`HistoryOutputResult { historyId, path, pixelW, pixelH, bytes, scale, mode }`；`combineSnipHistory(ids, layout, gap?, background?)` → `invoke("snip_combine_history", { ids, layout, gap: gap ?? null, background: background ?? null })`；`transformSnipHistory(id, rotate?, scalePercent?)` → `invoke("snip_transform_history", { id, rotate: rotate ?? null, scalePercent: scalePercent ?? null })`。
- `outputTools.ts` 纯逻辑（单测 `outputTools.test.ts`）：`COMBINE_LAYOUTS`、`COMBINE_GAP_DEFAULT=16`、`COMBINE_GAP_MAX=200`、`COMBINE_MAX_IMAGES=12`、`SCALE_PERCENT_MIN=10`、`SCALE_PERCENT_MAX=400`、`toggleSelection(orderedIds, selected, id)`（结果保持历史列表顺序）、`buildCombineRequest(selectedIds, layout, gapText, backgroundText)`、`buildRotateRequest(deg=90)`、`buildScaleRequest(text)`、`combinePlan(sizes, layout, gap)` / `transformPlan(w, h, rotate, scalePercent)`（与 core 同公式的预览/mock 尺寸）。
- `page_api.ts`：mock 模式走 `mockSnip.combine/transform`，真实模式走 `api.combineSnipHistory/transformSnipHistory`；`mockSnip.combine(ids, layout, gap, background)` / `transform(id, rotate, scalePercent)` 生成新的内存条目（新 id、尺寸按同公式、中文错误）。
- `SnipPage.svelte`：历史列表每行加 checkbox（原图缺失不可选）；「最近截图」卡片内合并条：已选计数、布局 Select（竖排/横排/2 列）、间距输入（0–200 px，默认 16）、背景色输入（`#RRGGBB`，留空沿用设置）、合并后尺寸预览、「合并为新条目」按钮（已选 <2 或 busy 时禁用）；每行加「旋转 90°」与缩放比例输入（10–400，默认 100）+「缩放另存」；新条目成功后刷新列表、清空选择（合并）并 toast；失败 toast 中文错误。空态保持原「还没有截图」。
- `page.ts` `modeLabel`：`combine` →「合并」；`transform` →「变换」。
- `mock.ts`：`MockHistoryEntry` 新增的 combine/transform 条目使用 `mode: "combine" | "transform"`、`preset: "none"`、`annotationCount: 0`、`exists/originalExists/sidecarExists: true`。

### 2.4 设置键 / schema

**无新增设置键、无 schema 变更**：`KEYS` / `CONTRACT_ROWS` / `LATEST_SCHEMA_VERSION=10` 均不动；背景色沿用 `snip.outputBackground`，间距由每次合并请求携带。

## 3. 实现落点

- **core combine** `crates/yilan-core/src/snip/combine.rs`：`CombineLayout` :9、`DEFAULT_GAP/MAX_GAP/MAX_COMBINE_IMAGES` :45-47、`MAX_CANVAS_SIDE/MAX_CANVAS_PIXELS` :49-50、`CombineOptions` :54（`new` :61 钳 gap + 背景 alpha=255）、`ensure_canvas` :87、`plan` :100、`vertical` :125、`horizontal` :148、`grid2` :171、单测 :225（7 条：slug、参数钳制、三布局落点、数量/尺寸/溢出）。
- **core transform** `crates/yilan-core/src/snip/transform.rs`：`MIN/MAX/DEFAULT_SCALE_PERCENT` :7-9、`normalize_rotate` :12、`clamp_scale_percent` :20、`TransformPlan` :25、`plan_transform` :35、单测 :64（4 条：角度归一、比例钳制、交换宽高/四舍五入、非法输入/溢出）。
- **core 导出** `crates/yilan-core/src/snip/mod.rs`：`pub mod combine` / `pub mod transform` 与 `pub use` 重导出（`CombineLayout, CombineOptions, CombinePlan, Placement, normalize_rotate, TransformPlan`）。
- **desktop** `apps/yilan-desktop/src/snip/history_output.rs`：`HistoryOutputDto` :27、`resolve_background` :37、`compose_canvas` :49、`rotate_bitmap` :68、`combine_impl` :81、`transform_impl` :129、`save_derived` :169（复用 `export::save_selection_output`）、IPC `snip_combine_history` :238、`snip_transform_history` :264、单测 :285（5 条：竖排像素/新条目/旧图不变、缺失/损坏/重复/非法背景不落盘、90° 旋转内容、缩放/钳制/身份/非法参数、padding 预设下原图尺寸与成品尺寸分离）。`snip/mod.rs` :11 声明模块；`apps/yilan-desktop/src/lib.rs` :154-155 注册两条命令。
- **UI API** `ui/src/lib/snip/api.ts`：`HistoryOutputResult` :146、`combineSnipHistory` :157、`transformSnipHistory` :172；`page_api.ts`：`combineHistory` :47、`transformHistory` :57（mock 走 `mockSnip.combine/transform`）。
- **UI 纯逻辑** `ui/src/lib/snip/outputTools.ts`：`COMBINE_LAYOUTS` :5、`toggleSelection` :35、`buildCombineRequest` :54、`buildRotateRequest` :95、`buildScaleRequest` :102、`combinePlan` :112、`transformPlan` :153；单测 `outputTools.test.ts`（5 条：多选顺序、合并参数、旋转缩放参数、合并/变换尺寸）。
- **UI 页面** `ui/src/lib/snip/SnipPage.svelte`：状态/预览 :51-82、`combineSelected` :224、`rotateEntry` :248、`scaleEntry` :270、合并条模板 :395-436、行内 checkbox :442、`meta-tools`（旋转 90° / 缩放输入 / 缩放另存）:475-507、样式 :644-676。`ui/src/lib/snip/page.ts` :48-51 增加 `combine`→「合并」、`transform`→「变换」；`page.test.ts` 同步断言；`mock.ts` `derivedEntry` :269、`combine` :322、`transform` :352（新内存条目、同公式尺寸、中文错误）。

## 4. 验收命令与真实输出

均在 worktree `/Users/bsfeng/IdeaProjects/look-wt-m164-output-tools` 执行；日志在 `/tmp/m164-output-tools-*.log`（`(cmd > log 2>&1; echo exit=$?)`，未接 tail）。

| 命令 | 真实结果 | 日志 |
|---|---|---|
| `cargo test -p yilan-core snip::` | **216 passed / 0 failed**（499 filtered out）· exit 0 | `/tmp/m164-output-tools-core-test.log` |
| `cargo test -p yilan-desktop snip::history_output` | **5 passed / 0 failed**（165 filtered out）· exit 0 | `/tmp/m164-output-tools-desktop-test.log` |
| `cargo ck` | exit 0 | `/tmp/m164-output-tools-ck.log` |
| `cargo lint` | exit 0（`-D warnings` 无告警） | `/tmp/m164-output-tools-lint.log` |
| `cargo fmt --all -- --check` | exit 0 | `/tmp/m164-output-tools-fmt.log` |
| `pnpm --dir ui check` | `svelte-check found 0 errors and 0 warnings` · exit 0 | `/tmp/m164-output-tools-ui-check.log` |
| `pnpm --dir ui test` | `tests 140 / pass 140 / fail 0` · exit 0 | `/tmp/m164-output-tools-ui-test.log` |
| `pnpm --dir ui build` | `✓ built in 7.03s` · exit 0 | `/tmp/m164-output-tools-ui-build.log` |
| `pnpm --dir ui install --frozen-lockfile --offline` | exit 0（worktree 缺 node_modules，离线安装） | `/tmp/m164-output-tools-pnpm-install.log` |

## 5. 未验证项 / 未做项

- **未验证**：真实 Tauri 应用内点击（多选 → 合并 / 旋转 / 缩放）未在桌面窗口实操；仅单测 + 静态检查 + UI 逻辑测试覆盖。
- **未做**：可复用的自定义背景预设列表（需要新设置键与 keys/rows/settings/UI 同步，本期按任务说明以「每次操作的背景色 + 间距输入」替代）；渐变/比例/Auto Balance 背景；翻转；任意角度旋转；多图拖拽定位；合并时叠加已有标注（本期读历史原图，不读成品标注）。