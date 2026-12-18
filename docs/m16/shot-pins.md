# M16.2 · 贴图内容类型（文本 / 文件 / 颜色）与剪贴板→贴图

> 分支 `m16/shot-pins`（基线 `614fd5a`）· 依赖 docs/research/04 §P0-2、docs/27 §4 `pinDisplayImageFiles`。
> write scope：`crates/yilan-core/src/snip/{pin.rs,pin_store.rs,pin_content.rs,mod.rs}`、`crates/yilan-platform/{Cargo.toml,src/snip/{mod.rs,pin_render*.rs}}`、`apps/yilan-desktop/src/snip/{pin_commands.rs,pin_input.rs,pin_window.rs,commands.rs,mod.rs}`、`apps/yilan-desktop/src/lib.rs`、`ui/src/lib/clipboard/{DetailStrip.svelte,ClipboardPage.svelte,api.ts,pin.ts,pin.test.ts}`、`ui/src/lib/snip/{api.ts,page.ts,page.test.ts,SnipPage.svelte}`、`ui/src/lib/settings/pages/CapturePage.svelte`、`docs/m16/shot-pins.md`。

## 1. 内容类型（yilan-core `snip::pin_content`）

```rust
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum PinContent { Image, Text { text: String }, File { path: String }, Color { hex: String } }
```

- `Default = Image`；`kind` = `image | text | file | color`；JSON 形如 `{"kind":"text","text":"…"}`。
- `PinState.content` / `ClosedPin.content` / `PinRecord.content` 均带该字段：`PinRecord` 上 `#[serde(default, skip_serializing_if = "PinContent::is_image")]`。
- 旧 `pins.json`（无 `content`）→ `Image`；`Image` 写回时省略字段，旧 JSON 形状不变。`PIN_MANIFEST_VERSION` 保持 1（纯增量可选字段，无需迁移；版本钉值测试不变）。
- 关闭进恢复池、`restore()`、`from_registry` / `to_state` 都原样传递 `content`；贴图位图仍统一存 `pins/pin-<id>.png`，重启按位图重建，`content` 仅作类型/元信息恢复。
- `PinDto` 增加 `content: PinContent`（旧前端缺省按 `image` 处理）。

### 纯函数（yilan-core）

- `normalize_pin_text(raw) -> Result<String, String>`：`\r\n`/`\r` → `\n`，去尾部空白；空或全空白 → Err；超过 `PIN_TEXT_MAX_CHARS = 4000` 字（Unicode scalar）→ Err。保留前导缩进。
- `is_image_file_path(path) -> bool`：按扩展名白名单（大小写不敏感）`png jpg jpeg gif webp bmp tif tiff heic heif ico`。
- `file_pin_shows_original(display_image_files, path) -> bool` = `display_image_files && is_image_file_path(path)`。
- `parse_hex_color(text) -> Option<[u8;3]>`：接受 `#RGB` / `#RRGGBB`（大小写均可、两侧空白忽略）；其余（含 `rgb()`、`#RGBA`）→ None。`normalize_hex_color` 输出小写 `#rrggbb`。
- `color_swatch(hex, size) -> Option<RgbaBuffer>`：`size` 夹到 8..=512；纯色方块，最外 2px 为 `#808080` 边框（保证深浅背景上都可见）；非法颜色 → None。贴图用 `PIN_COLOR_SWATCH_PX = 128`。

## 2. 平台渲染（`yilan-platform::snip::pin_render`，平台差异只在此处 cfg）

- `prefers_dark() -> bool`：macOS 读 `NSUserDefaults.standardUserDefaults` 的 `AppleInterfaceStyle == "Dark"`；无值 = 浅色。
- `render_text(text, dark, scale?) -> Result<RgbaBuffer, String>`（macOS 实际签名为 `render_text(text, dark)`，scale 取主屏）：
  - `NSAttributedString` + 系统字体 15pt（按屏 backing scale 放大像素，1x/2x 均按点显示）、行距 3pt、`NSLineBreakByCharWrapping`（中文/长 URL 均可断行）、最大文本宽 360pt、内边距 12pt。
  - 深色：背景 `#1E1E1E`、文字 `#F2F2F2`；浅色：背景 `#FFFFFF`、文字 `#1F2328`。背景不透明，渲染结果 alpha=255。是否深色按「创建贴图那一刻」决定，不随系统切换实时重绘。
  - 像素上限 6,000,000；超过 → Err（避免生成巨型位图）。空文本 → Err。
- `render_file_icon(path) -> Result<RgbaBuffer, String>`：`NSWorkspace.sharedWorkspace.iconForFile:` 取系统文件图标，按 128pt × backing scale 绘制；透明区域保留 alpha（绘制缓冲预乘 → 转直通 RGBA）；文件不存在 → Err。
- 非 macOS：三函数返回固定 Err「贴图窗仅支持 macOS」。

## 3. Tauri 命令（`snip::pin_commands`，注册进 `lib.rs::invoke_handler`）

| 命令 | 入参 | 行为 | 返回 |
|---|---|---|---|
| `snip_pin_create_text` | `text: String`, `x?: f64`, `y?: f64` | `normalize_pin_text` → 平台渲染文字位图 → 新建贴图；`content=Text{text}`；`source_text=Some(text)`（⌘⇧C 复制来源仍可用） | 贴图 id；空文本/过长/渲染失败 → Err 中文原因 |
| `snip_pin_create_file` | `path: String`, `x?: f64`, `y?: f64` | 路径去空白；非存在/非普通文件 → Err。读 `snip.pinDisplayImageFiles`（默认 true）：`file_pin_shows_original=true` 且能用 `image` crate 读出头（png/jpeg/gif/webp/bmp/tiff）→ 贴原图；否则（false、非图片、或 HEIC 等当前解码器不支持的图片）→ 贴 `NSWorkspace` 文件图标。`content=File{path}` | 贴图 id |
| `snip_pin_create_color` | `hex: String`, `x?: f64`, `y?: f64` | `normalize_hex_color`；非法 → Err。`color_swatch(hex,128)` → 贴色块；`content=Color{hex}`；`source_text=Some(hex)` | 贴图 id |

- `x`/`y` 为全局 CG 左上原点；缺省落在鼠标处（沿用 `pin_window::create` 既有逻辑）。
- 三个命令为 `async` + `spawn_blocking`：渲染/读盘不占主线程；建窗仍经 `SnipState::pin_create` 调度主线程。`SnipState::pin_create_content(bytes,x,y,source_text,content)` 为跨平台入口，非 macOS 返回 Err。
- 既有 `snip_pin_create`（bytes/path/base64）保持签名，`content=Image`；`snip_pin_from_selection` 仍 `Image`。
- `PinRequest` 增加 `content: PinContent`；`restore` / `restore_manifest` 从 `ClosedPin.content` / `PinRecord.content` 带回；`PinEntry.content` 随 `persist()` 写回清单。
- 新类型贴图在渲染后都是普通位图，移动 / 缩放 / 透明度 / 关闭 / 恢复池 / 穿透 / 再标注 / 重启恢复沿用既有路径，不做特殊分支；再标注压平后 `content` 不变。
- 纯逻辑（`snip::pin_input`，可单测）：`plan_text`、`plan_color`、`plan_file(path, display_image_files, exists)` → `FilePinMode::{Original, Icon}`。

## 4. 剪贴板 → 贴图（UI）

- `ui/src/lib/clipboard/DetailStrip.svelte`：操作行新增「贴到屏幕」按钮（文本 / 图片 / 文件条目都有；编辑态不显示；无可贴内容时 disabled）。回调 `onpin(item)` 由 ClipboardPage 传入。
- `ui/src/lib/clipboard/pin.ts`（纯逻辑，可单测）：`clipPinTargets(item)` →
  - 文本：`text_kind === "color"` → `{kind:"color", hex}`，否则 `{kind:"text", text}`（空文本 → 无目标）；
  - 图片：`image_path` 非空 → `{kind:"file", path: image_path}`（走 `snip_pin_create_file`，由 `pinDisplayImageFiles` 决定原图或图标）；
  - 文件：`text` 按行拆分、去空行 → 每行一个 `{kind:"file", path}`（多文件依次各贴一张）。
- `clipboardPin(target)`（`clipboard/api.ts`）：按 target 类型 invoke 对应命令；mock 模式不 invoke（页面提示「预览模式」）。ClipboardPage `pinItem` 逐个 invoke，成功 toast「已贴到屏幕（N 张）」，中途失败汇报已贴张数与原因。
- `snip.pinDisplayImageFiles`：既有键、默认 `true`、键表/行数/搜索索引不变。`CapturePage` 去掉 `disabled`，说明改：「开启：剪贴板里的图片文件贴到屏幕时显示原图；关闭：显示文件图标。非图片文件始终用文件图标。」
- `SnipPage` 贴图管理每行显示内容类型标签（图片 / 文本 / 文件 / 颜色），`PinView.content?` 缺省按图片；`page.ts::pinTypeLabel` 纯函数。

## 5. 异常 / 边界

- 空文本 / 纯空白、>4000 字：Err，不建窗。颜色非法：Err。文件不存在：Err。多文件部分失败：已成功的保留，toast 报剩余失败原因。
- `pinDisplayImageFiles=false` 时图片文件也贴文件图标；非图片文件恒贴图标。原图读取/头解析失败时回落图标（不静默失败）。
- 旧 `pins.json` 无 `content` → Image；损坏清单仍按既有口径报错不覆盖。

## 6. 测试与验收

- core：`PinContent` 序列化（各变体 + 旧 JSON 无 content → Image + Image 省略字段）、pin_store 旧清单读取 + 注册表 roundtrip 保留 content、文本规范化 / 颜色解析与色块 / 图片扩展名与 `file_pin_shows_original`。
- desktop：`pin_input` 纯逻辑（文本/颜色/文件原图 vs 图标分支、非法入参）。
- UI：`clipPinTargets`（文本/颜色/图片/多文件/空）、`pinTypeLabel`。
- 门禁：`cargo ck`、`cargo test -p yilan-core pin`、`cargo test -p yilan-desktop pin`（+ snip）、`cargo lint`、`cargo fmt --all -- --check`、`cd ui && pnpm check && pnpm test && pnpm build`；记录真实 exit code。
- **未验证（单列）**：真实 AppKit 文本/文件图标渲染效果与中文换行、深浅色实际观感、Retina 清晰度；真实 Tauri 窗口 / 剪贴板 → 贴图弹窗端到端（需真机桌面与权限，隔离 HOME 仅单测 + 编译级验证）；`NSWorkspace` 对具体文件类型的图标外观。

## 7. 未做 / 后置

- 文本贴图自定义字号 / 颜色选择器（当前固定系统字体 15pt、随系统深浅色）；颜色贴图不带十六进制文字标注；`rgb()` / HSL 解析后置。
- 剪贴板条目批量贴图 / 右键菜单入口（仅在详情条加入口）；`ocrPinResult` 已有「识别后贴图」路径保持原样（走 OCR 结果文本 → 本次未改该调用方）。
- 真机端到端弹窗取证。

## 8. 实现落点与验收证据（本分支）

- core：`snip/pin_content.rs`（PinContent / 文本规范化 / 颜色解析与色块 / 图片扩展名与显示策略）；`pin.rs` 的 PinState/ClosedPin 与 `pin_store.rs` 的 PinRecord 透传 content（旧清单兼容、Image 省略字段）。
- 平台：`crates/yilan-platform/src/snip/pin_render/{mod,macos,other}.rs`；`Cargo.toml` 增加 AppKit features（NSBitmapImageRep / NSFont / NSColor / NSGraphics / NSGraphicsContext / NSImage / NSImageRep / NSParagraphStyle / NSStringDrawing / objc2-core-foundation；objc2-foundation NSUserDefaults）。
- 桌面：`snip/pin_input.rs` 纯逻辑；`snip/pin_commands.rs` 新增 `snip_pin_create_text` / `snip_pin_create_file` / `snip_pin_create_color`（async + spawn_blocking）；`SnipState::pin_create_content` 跨平台入口；`pin_window.rs` 的 PinEntry / persist / restore* 带 content；`lib.rs` 注册三个命令。
- UI：`clipboard/pin.ts` + `pin.test.ts`、`DetailStrip.svelte`「贴到屏幕」、`ClipboardPage.svelte::pinItem`、`clipboard/api.ts::clipboardPin`；`CapturePage.svelte` 启用开关并改说明；`snip/api.ts` PinContent、`snip/page.ts::pinTypeLabel`、`SnipPage.svelte` 类型标签。
- 验收（实际 exit code）：`cargo ck` 0；`cargo lint` 0；`cargo fmt --all -- --check` 0；`cargo test -p yilan-core pin` 0（46 passed）；`cargo test -p yilan-platform pin` 0（1 passed）；`cargo test -p yilan-desktop pin` 0（7 passed）；`cargo test -p yilan-desktop snip` 0（34 passed）；`cd ui && pnpm --config.verify-deps-before-run=false check` 0（0 errors/0 warnings）、`test` 0（115 passed）、`build` 0。
- 说明：worktree 无 node_modules，按派发指引软链主仓依赖；pnpm 的依赖校验会因软链尝试重装而失败（NO_TTY），因此 UI 三条命令显式带 `--config.verify-deps-before-run=false`。
