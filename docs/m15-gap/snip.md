# GAP · snip（第四批未实现项对齐 · 任务 A/B）

- 任务树：tree-d32856759ad7c3c6 / tasks=gap-snip；基线 HEAD aad5ee2；未 commit / 未 push
- write scope：apps/yilan-desktop/src/snip/**、crates/yilan-core/src/snip/**、ui/src/lib/snip/**、ui/src/lib/settings/pages/CapturePage.svelte、docs/m15-gap/snip.md

## 1. 最终结论

- 任务 A（P0）完成：`snip_upload` 选区直传不再走旧 `save_png`，与 `snip_commit` 等全部保存出口共用 `export::save_selection_output`（输出预设 / 输出背景 / 保存格式 / JPEG 质量 / 命名模板 / 快速保存目录 / 可选剪贴板）。
- 任务 B（第三轮收尾）：除 `pinDisplayImageFiles`（底层无入口，未接）与 `autoSaveAfterCopy`（lead 决策维持现状）外，全部 snip 键已接真实消费：saveFormat、jpegQuality、quickSaveDirectoryPath、pinDefaultAlpha、pinRecoverableCount、annotation.color/lineWidth/dashed/fontSize/bold/fontFamily/mosaicBlock/blurRadius、scrollAdjustEnabled、ocrPinResult、toolbar.showHints/position/pinned/actions/order/hidden。
- 第三轮新增：覆盖层初始标注样式（color/lineWidth/fontSize/dashed/bold/blurRadius）从设置读，新开覆盖层生效；工具栏初始提示档（showHints）、位置（position：top/bottom/left/right 相对选区优先边 + 屏内回退）、常驻（pinned：无选区也显示）从设置读；CapturePage 用现有 `OrderedMetrics` 做出「工具条动作启用 + 排序」编辑器（写回 actions/order/hidden），并补 `blurRadius` Stepper。
- 另：`CapturePage.svelte` 的 `chooseDirectory()` 已加 try/catch + 失败 toast（真实目录对话框错误不再静默当作取消）。

## 2. 任务 A（已交付，第一轮）

旧链路（改前 `commands.rs` 881-882）：`snip_upload` → `flatten_region` → `export::quick_save_dir()`（硬编码 `~/Pictures/NetworkMonitor Snips`）+ `export::save_png`（固定 PNG、固定 `Snipaste_` 命名、无预设）。

`export.rs`：
- `quick_save_dir_for(configured)`：解析 `snip.quickSaveDirectoryPath`，支持 `~` / `~/...`；空串回落 settings2 默认 `~/Pictures/Yilan`；解析失败中文报错。
- `encode_format(png, format, quality)`：PNG 透传；JPEG 复用既有 `Bitmap::to_jpeg(clamp_jpeg_quality(q) as f32)`。
- `save_selection_output(png, scale, snip, preset_override, timestamp_ms, port: Option<&dyn ClipboardPort>)`：唯一选区出口（`apply_preset` → `write_saved`：port=Some 才写剪贴板 → `encode_format` → `save_png_with_template`）。
- `format_label`：历史 `format` 跟随产物扩展名；`publish_with_settings` 内部读设置；删除被取代的旧 `publish_png_with*` / `quick_save_dir` / `QUICK_SAVE_FOLDER`。

保存出口清单（`grep -rn 'save_png(\|quick_save_dir(\|save_selection_output\|publish_with_settings' apps/yilan-desktop/src --include=*.rs`）：
- `snip_commit` → `commands.rs::commit_blocking` → `save_selection_output(..., preset, Some(port))`（保留 preset 覆盖）。
- `snip_upload` 选区 → `commands.rs:885` → `save_selection_output(&flattened.png, flattened.scale, &snip, None, now_ms(), None)`；`FlattenedRegion` 新增 `scale`；不写剪贴板（与旧行为一致）。
- `snip_history_commit` → `history_commands.rs:351` → `save_selection_output(..., Some(port))`；`snip_history_copy` 按 format 选 UTI（已有，history_commands.rs:457）。
- 滚动 `scroll.rs:213`、全屏 `hotkey.rs:407` → `publish_with_settings`（内部 `save_selection_output` + 历史）。
- `SnipState::capture_region` → `mod.rs:571` → `save_selection_output(... None ...)`。
- 旧 `publish_png` 仅 `#[allow(dead_code)]` 单测保留，无生产调用方。

## 3. 任务 B 逐项状态（最终）

| 字段 | 状态 | 消费位置（文件:行号）与验证 |
|---|---|---|
| snip.saveFormat | 已接 | `export.rs::save_selection_output` → `SnipFormat::from_extension` → `encode_format`；Rust 测试 `upload_and_commit_share_preset_format_and_naming` 断言 jpg 扩展名/JPEG 魔数/字节等于 `encode_format(preset, Jpeg, 0.7)` |
| snip.jpegQuality | 已接 | 同上，`clamp_jpeg_quality` 0.3–1.0；同一 Rust 测试 |
| snip.quickSaveDirectoryPath | 已接 | `export.rs::quick_save_dir_for`，全部保存出口；Rust 测试 `quick_save_dir_for_expands_tilde_and_falls_back_to_default` |
| snip.pinDefaultAlpha | 已接 | `apps/yilan-desktop/src/snip/mod.rs:617+` `SnipState::pin_create`：`request.alpha` 为 None 时注入设置值；恢复池重建带原值不受影响；`pin_window.rs:342` `clamp_alpha` 钳制 |
| snip.pinRecoverableCount | 已接 | `mod.rs:177` `SnipState::new` 用设置初始化 `PinRegistry::new`；`pin_window.rs:421` `close` 入池前 `set_recover_limit`（1–10，core 再钳） |
| snip.annotation.color | 已接 | `prefs.ts:93 prefsFromSnip` 校验 `#RRGGBB(AA)`、非法回落 `#FF3B30`；`Overlay.svelte:230 loadSnipPrefs` → :236 `color = annotation.color`；`makeAnnotation` :590 用当前 `color`；测试 `prefsFromSnip: 标注初始样式默认值与钳制/回落` 断言非法色回落默认 |
| snip.annotation.lineWidth | 已接 | `prefsFromSnip` clamp 1–20 默认 3；`Overlay.svelte:237` 初始 `lineWidth`；`makeAnnotation` :589 写入 `style.lineWidth`；`annotations.ts:81` `ctx.lineWidth`；测试同上断言 `lineWidth:999 → 20` 与 `0 → 1` |
| snip.annotation.dashed | 已接 | `prefsFromSnip` 布尔；`Overlay.svelte:239` → `makeAnnotation` :590；`annotations.ts:83` `setLineDash(style.dashed ? ... : [])`；测试同上 `dashed:true` |
| snip.annotation.fontSize | 已接 | `prefsFromSnip` clamp 8–96 默认 14；`Overlay.svelte:238` 初始 `fontSize`；`makeAnnotation` :591；文字/序号/水印绘制用 `style.fontSize`（annotations.ts:196/216/332）；测试同上 `fontSize:2 → 8` |
| snip.annotation.bold | 已接 | `prefsFromSnip` 布尔；`Overlay.svelte:240` → `makeAnnotation` :592；`annotations.ts:198/333` `style.bold ? "600 " : ""`；测试同上 `bold:true` |
| snip.annotation.fontFamily | 已接 | 覆盖层 `Overlay.svelte:230` 启动 `settingsGet()` → `prefsFromSnip`；`makeAnnotation`（Overlay.svelte:593）写入 `style.fontFamily`；`annotations.ts:198/218/333` 用 `fontStack(style.fontFamily)`（文字/序号/水印）；`types.ts` `AnnotationStyle.fontFamily?: string`；UI 测试 `fontStack: system/空保持默认栈，自定义族加引号并追加兜底`；CapturePage 可编辑字体输入 |
| snip.annotation.mosaicBlock | 已接 | `prefsFromSnip` 钳制 2–64 默认 12；`Overlay.svelte:594` `makeAnnotation` 的 `block` = 设置值；`Overlay.svelte:886` OCR 隐私马赛克 `privacyMosaicAnnotations(..., snipPrefs.annotation.mosaicBlock)`；`annotations.ts:230` 用 `style.block`；测试同上 `mosaicBlock:999 → 64`；CapturePage「马赛克块大小」Stepper |
| snip.annotation.blurRadius | 已接 | `prefsFromSnip` clamp 0–64 默认 8；`Overlay.svelte:241` 初始 `blurRadius` → `makeAnnotation` :595；`annotations.ts:282` `ctx.filter = blur(style.blurRadius)`；测试同上 `blurRadius:999 → 64`；CapturePage:337 新增「模糊半径」Stepper（min 0 max 64） |
| snip.scrollAdjustEnabled | 已接（适配） | `Overlay.svelte:249` `onWheel`（`window.addEventListener("wheel", ..., { passive:false })`，onMount 注册/清理）；关闭时直接 return 不消费事件；开启时当前工具为 text/number 调 fontSize（8–96），其它标注工具调 lineWidth（1–20），pick/crop/watermark/spotlight 与无工具不调；纯逻辑 `prefs.ts:167/183` + 测试 `wheelAdjustField / wheelAdjustedStyle: 字号与线宽分路、方向、钳制`。**口径适配**：本仓覆盖层没有「选中已有标注」模型（无 hit-test/selectedId），所以按「当前激活的标注工具」调其线宽/字号；已有标注不可被滚轮改值，此差异已注明 |
| snip.ocrPinResult | 已接 | `Overlay.svelte:815`：`runOcr()` 在 `ocr.phase==="done"` 且 OCR 文本非空且 `snipPrefs.ocrPinResult` 为 true 时自动 `pinOcrResult()`（与 OcrPanel「贴图」按钮同一路径：按选区原位贴图，`sourceText`=OCR 全文）；默认 false → 行为不变。测试侧：`prefsFromSnip` 默认 false / 显式 true，Overlay grep 见上 |
| snip.toolbar.showHints | 已接 | `prefsFromSnip` 默认 true；`Overlay.svelte:242` 初始提示档：`showHints ? readHintTier() : 2`（false = 仅图标无标签/悬停提示）；工具栏仍可用 Aa 临时切档（设置只决定新开覆盖层初始档） |
| snip.toolbar.position | 已接 | `Overlay.svelte:197 toolbarStyle`：`placement = snipPrefs.toolbar.position`（:199）；top 优先选区上、bottom 优先下，放不下换边，均放不下屏内顶部居中；left/right 贴屏左右边、纵向跟随选区居中并夹回屏内；默认 top = 原行为（先上后下） |
| snip.toolbar.pinned | 已接 | `Overlay.svelte:1279` 渲染条件 `selection || (snipPrefs.toolbar.pinned && !pinEdit && !historyEdit)`；`:204` 无选区且 pinned 时按 position 放屏边缘（top 32 / bottom 16 / left/right 居中）；默认 false = 原行为（仅选区存在时显示） |
| snip.toolbar.actions / order / hidden | 已接 | 纯逻辑 `prefs.ts:138 resolveToolbarTools`：actions 非空=白名单，hidden 黑名单，order 置前其余保原序，未知忽略；`Overlay.svelte:1283` 传 `tools={resolveToolbarTools(snipPrefs.toolbar, TOOLS)}`；`Toolbar.svelte:54/99` `tools = TOOLS` prop 并 `{#each tools}`；测试 `resolveToolbarTools: ...`；CapturePage:420 新增「工具条动作与顺序」Card 复用 `OrderedMetrics`（勾选启用 + ↑↓ 排序），写回 `toolbarFromOrdered`（prefs.ts:161：actions=order=显式有序列表，hidden=[]），测试 `toolbarFromOrdered: 显式有序列表写回 actions/order，清空 hidden` |
| snip.pinDisplayImageFiles | **未接** | 全仓无「剪贴板图片文件 → 贴图」入口：`grep -rn 'fn .*pin' apps/yilan-desktop/src/clipboard apps/yilan-desktop/src/lib.rs ui/src/lib/clipboard` 只命中 `clipboard_set_pinned`（收藏，不是贴图窗）；`snip_pin_create` 只被注册、无 UI 调用方。hint 口径「剪贴板里的图片文件直接按图片贴出」需要新增剪贴板项→贴图动作（跨 clipboard UI/命令，非本 write scope）。落点建议：`ui/src/lib/clipboard/ClipCard.svelte` 增加贴图动作 → `snip_pin_create`（或新命令）→ `pin_window::create` 按 `snip.pin_display_image_files` 决定读图 vs 文件图标；本仓无文件图标渲染。**未接原因：底层能力不存在，不是单键读取缺失** |
| snip.autoSaveAfterCopy | 未接（lead 决策：维持现状） | 见 §5.1；本轮未改任何行为 |

## 4. 本轮（第二轮）改动文件

- 新增 `ui/src/lib/snip/prefs.ts`：`DEFAULT_SNIP_UI_PREFS` / `fontStack` / `prefsFromSnip` / `resolveToolbarTools` / `wheelAdjustField` / `wheelAdjustedStyle`（纯逻辑，无运行时依赖，可直接 node --test）。
- 新增 `ui/src/lib/snip/prefs.test.ts`：4 条单测（字族栈、设置提取/钳制/去重、工具栏解决、滚轮方向/钳制）。
- `ui/src/lib/snip/types.ts`：`AnnotationStyle.fontFamily?: string`（随标注一起存/压平；Rust `StyleDto` 忽略未知字段，不影响 IPC）。
- `ui/src/lib/snip/annotations.ts`：三处 canvas font 从硬编码改为 `fontStack(style.fontFamily)`（198/218/333）。
- `ui/src/lib/snip/Toolbar.svelte`：`tools?: ToolMeta[]` prop（默认 `TOOLS`），渲染色 `{#each tools}`。
- `ui/src/lib/snip/Overlay.svelte`：读 `settingsGet()` → `snipPrefs`（onMount）；`onWheel` + 注册/清理；`makeAnnotation` 写 `fontFamily`/`block`；OCR 隐私马赛克用 `mosaicBlock`；OCR 完成后按 `ocrPinResult` 自动贴图；`Toolbar` 传 `resolveToolbarTools(...)`。
- `ui/src/lib/settings/pages/CapturePage.svelte`：`chooseDirectory()` try/catch + `pickError` toast（5s 自动清、`role="alert"`，样式 `position: fixed` 同 SettingsWindow toast 口径）；新增「标注默认字体」文本输入与「马赛克块大小」Stepper（原仅展示/无控件）。
- 第一轮 Rust 改动文件（仍为本批最终状态）：`apps/yilan-desktop/src/snip/{export,commands,history_commands,scroll,hotkey,mod,pin_window}.rs`。

### 4.1 第三轮改动（本轮）—— 同一批文件上的追加

- `ui/src/lib/snip/prefs.ts`：`SnipUiPrefs` 改为 `{ annotation: {color,lineWidth,dashed,fontSize,bold,fontFamily,mosaicBlock,blurRadius}, scrollAdjustEnabled, ocrPinResult, toolbar: {showHints,position,pinned,actions,order,hidden} }`；`prefsFromSnip` 对颜色/线宽/字号/马赛克/模糊半径按 settings2 Normalize 口径钳制与回落；新增 `toolbarFromOrdered`；`fontStack`/`resolveToolbarTools`/`wheelAdjust*` 保留。
- `ui/src/lib/snip/prefs.test.ts`：5 条单测（新增 annotation 全字段默认/钳制/回落、`toolbar.showHints/position/pinned` 提取、`toolbarFromOrdered`）。
- `ui/src/lib/snip/Overlay.svelte`：初始 `color/lineWidth/fontSize` 改由 `DEFAULT_SNIP_UI_PREFS`，新增 `dashed/bold/blurRadius` state；`loadSnipPrefs` 应用全部 annotation 初值 + `hintTier = showHints ? readHintTier() : 2`；`makeAnnotation` 写入 dashed/bold/blurRadius；`toolbarStyle` 读 `position`；渲染条件读 `pinned`；保留上一轮 fontFamily/mosaicBlock/scrollAdjust/ocrPinResult/actions|order|hidden。
- `ui/src/lib/settings/pages/CapturePage.svelte`：新增 `模糊半径` Stepper（0–64）；新增「工具条动作与顺序」Card（`OrderedMetrics`，options=TOOLS，value=`resolveToolbarTools(...)`，onchange→`toolbarFromOrdered` 写回 `snip.toolbar.actions/order/hidden`）；其余已有控件（颜色/线宽/字号/虚线/加粗/字族/马赛克块）不变。

## 5. 未完成 / 风险 / 决策

### 5.1 `snip.autoSaveAfterCopy`（不改行为，冲突写清）

- 契约 docs/14-M6契约.md:90：「复制后自动落盘 | 偏好 `snip.autoSaveAfterCopy`，失败只记日志不打断复制」；settings2 默认 `false`（crates/yilan-core/src/settings2/features.rs:299）；CapturePage 文案「截图进剪贴板的同时落盘一份」。
- 现状：`snip_commit`（确认）总是「复制剪贴板 + 落盘 + 写历史 + 返回 path」；没有独立纯复制命令（`snip_history_copy` 只复制历史成品）。旧仓库 `SnipController+Export.swift:88-99` 是 ⌘C 复制动作的附加自动保存。
- 语义 A（真实开关）：false → 确认只复制不落盘，true → 复制并落盘。影响：默认 false 反转已验收 M11.5 行为（path/历史/覆盖层成功态/UI），需改 DTO/事件/历史/测试。语义 B（保留现状）：确认即落盘，本键只描述不存在的独立 Copy 动作 → 控件无差异。语义 C（推荐）：先拆出 copy-only 动作（⌘C），本键只控制它是否额外保存，确认仍总是保存。
- 本轮按 lead 指示维持现状，不改代码、不改 UI 文案；等 lead 拍板 A/B/C。

### 5.2 未接 / 口径差异

- `snip.pinDisplayImageFiles`：未接（原因见 §3，无剪贴板→贴图入口，跨 scope）。估计：新增剪贴板项贴图动作 + `snip_pin_create` 文件/图像分支 + 文件图标渲染 2–4h。
- `snip.scrollAdjustEnabled`：已接但为适配口径（当前激活工具的线宽/字号，而非选中已有标注，因本仓无标注选中模型）；若要严格对齐「选中已有标注后滚轮改值 + 撤销 1 步」，需新增标注 hit-test/选中态/`replaceGrouped` 等价撤销合并，估 4–6h。
- `snip.ocrPinResult`：已接「OCR 有文字 → 自动按选区贴图（带 OCR source_text）」，与 OcrPanel「贴图」一致；提示文案「文本贴图」若要求纯文字渲染贴图，本仓无该能力（贴图仅图像 + source_text），需另做文本贴图渲染。
- `snip.toolbar.actions/order/hidden`：消费已接；第三轮已用现有 `OrderedMetrics` 在 CapturePage 做出「启用勾选 + ↑↓ 排序」编辑器（actions=order=显式有序列表，写回时 hidden 清空）。无独立「隐藏但保留顺序」的三态 UI；hidden 键仍由后端语义支持（可手改 settings），编辑器覆盖 actions/order 的日常配置。
- `snip.annotation.*`：8 个字段全部已接 + CapturePage 控件齐全（含新增模糊半径与字体/马赛克块）；但 Rust 侧回退渲染（`compose_png`/`snip_compose_preview` 的 Rust 标注合成）不读 fontFamily（core `Style` 无该字段）；前端 canvas 压平路径已生效（正常 snip_commit 走前端 crop_png_base64）。若要求 Rust 回退也一致，需扩 `Style`/DTO/core render，估 2–3h。
- `snip.toolbar.pinned`：口径为「pinned=true 时无选区也常驻显示；false 时仅选区存在时显示（原行为）」。若产品预期是其它含义（如始终显示但可收起），需再对齐。
- `snip.toolbar.position`：top/bottom 相对选区优先边（放不下换边）；left/right 贴屏左右边（纵向跟随选区居中）——不是相对选区的左右侧，因工具条很宽、贴选区侧边容易溢出屏。

### 5.3 风险 / 注意

- 默认保存目录按 settings2 默认值 `~/Pictures/Yilan`（旧硬编码 `~/Pictures/NetworkMonitor Snips`），不自动迁移旧目录。
- 默认马赛克块从覆盖层原硬编码 14 变为 settings2 默认 12；线宽 4→3、字号 18→14、模糊半径 14→8、颜色/虚线/加粗按 settings2 默认（均为消费 annotation.* 的直接结果）；CapturePage 原字体展示行改为可编辑输入（默认 `system` 仍走原默认字体栈）。
- `Overlay.svelte` 通过 `settingsGet()` 读取设置（mock 模式回落 mock 设置，真实模式走 `settings_get`）；读失败时沿用 `DEFAULT_SNIP_UI_PREFS`，不阻塞截图。
- `settingsGet()` 的 `withMock` 在真实命令失败时也会回落 mock（既有 api 行为，未改 `settings/api.ts`）。
- 未跑全量 `cargo t` / `cargo lint` / `pnpm build`（时间盒，交 lead 收尾）。

## 6. 证据（final，2026-12-17 第三轮）

```
$ cargo ck > /tmp/gapsnip3-ck2.log 2>&1; echo exit=$?
exit=0
  # 期间曾两度被并行改动阻断：apps/yilan-desktop/src/lib.rs app_quit 重复定义（gap-billing-update 在途，lead 确认已收敛）；非我的文件
$ cargo test -p yilan-desktop --lib snip:: > /tmp/gapsnip3-rstest2.log 2>&1; echo exit=$?
exit=0
test result: ok. 26 passed; 0 failed; 0 ignored; 0 measured; 94 filtered out; finished in 0.15s
$ cd ui && pnpm check; echo exit=$?
exit=0   # svelte-check found 0 errors and 0 warnings
$ cd ui && pnpm test; echo exit=$?
exit=0   # ℹ tests 105 / ℹ pass 105 / ℹ fail 0（含本轮 prefs.test.ts 5 条；比上轮多的是并行子 agent 的测试）
```

第二轮历史证据（同文件）：`cargo ck` exit=0、`cargo test -p yilan-desktop --lib snip::` 26 passed、`pnpm check` 0 errors、`pnpm test` 当时 91 passed。

第一轮曾因并行改动被阻断（`crates/yilan-platform/src/dialog.rs` 的 `NSOpenPanel::url`、`yilan-token` 的 `TokenSourceSettings`），由 gap-syscmd / gap-token 修复后 `cargo ck` exit 0；本轮最终复跑仍 exit 0。
