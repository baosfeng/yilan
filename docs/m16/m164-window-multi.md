# M16.4 · 控件级窗口识别 + 多窗口捕获（P1-2）

> 分支 `m164/window-multi`（worktree `/Users/bsfeng/IdeaProjects/look-wt-m164-window-multi`，起点 `9c27a6a`，任务书基线 `main@455f451`）· 调研依据：[04-M16-截图贴图深挖](../research/04-M16-截图贴图深挖.md) P1-2。
> 本文档先冻结契约再实现；实现落点、验收输出在完成后回填。

## 1. 语义定稿

### 1.1 层级与命中

- `Target = window | control`（core `window_hit`；UI `targets.ts` 同名）。默认 `window`，旧悬停/单击窗口行为逐字节口径不变。
- **Tab**：切换当前层（`control ⇄ window`），提示文案与状态条同步；**Shift+Tab** 保留旧「窗口间循环」行为（仅窗口层）。旧 `windowCycle` 不再由裸 Tab 触发。
- **窗口层**：沿用 `pick_local`（前后序第一个命中；Dock 整屏容器只在 96pt 贴边带内命中）。
- **控件层**：控件优先；以下任一情况回退到窗口层并标记 `target=window`：无辅助功能权限、AX 超时/失败、角色不在白名单、控件框不含当前点、裁剪后不足 1pt、无窗口候选。
- **控件框裁剪**：先裁到屏幕；若与命中的窗口 frame 相交则再裁到窗口内（AX 框偶尔比窗口大）；若与窗口完全不相交（菜单/弹出控件所在窗口不在窗口列表口径内）保留屏幕内裁剪。裁剪后不足 1pt 视为无效并回退窗口。
- **AX 探测口径**：只对命中的窗口候选所属 PID 调 `AXUIElementCreateApplication(pid) + AXUIElementCopyElementAtPosition`（不是 system-wide：覆盖层自己的置顶窗口会挡住系统级命中）；`AXUIElementSetMessagingTimeout` 设 0.15s；只读 `AXRole/AXTitle/AXDescription/AXPosition/AXSize`（文本输入框 `AXValue` 可作 title 回退）；每次探测释放 CF 对象。
- **角色白名单**（显式列举，其余一律回窗口）：`AXButton`、`AXLink`、`AXTextField`、`AXTextArea`、`AXSearchField`、`AXCheckBox`、`AXRadioButton`、`AXPopUpButton`、`AXComboBox`、`AXMenuButton`、`AXMenuItem`、`AXMenuBarItem`、`AXRow`、`AXCell`、`AXOutlineRow`、`AXTab`、`AXSlider`。
- **节流/超时**：UI 悬停时每 ≥100ms 最多发起一次 AX 探测（`CONTROL_PROBE_INTERVAL_MS = 100`），同一时刻只允许一个在途请求；结果只保留给最近探测点；游标离开控件框后不再展示旧控件。探测在 `spawn_blocking` 线程执行，不阻塞主线程 / 覆盖层帧。
- **悬停视觉**：窗口层沿用蓝色 `#0A84FF` 2px 描边 + 尺寸/归属标签；控件层用绿色 `#30D158` 1.5px 细描边 + `角色 · 标题` 标签（尺寸照旧）。

### 1.2 多选（Shift+click）

- Shift+click 将当前层命中的矩形加入多选；若已有单选 `selection` 则先以它作第一个区域再 toggle。
- **toggle 语义**：与已选区域相同（四边差 < 0.5pt）则移除；否则追加。结果 0 个 → 清空；1 个 → 变回普通单选 `selection`（不进入多选态）；≥2 个 → 进入多选态（`selection = null`，仅 `regions` 生效）。
- 多选区域逐一裁到覆盖层视口，宽/高 < 1pt 丢弃；去重；最多 20 个（命令侧同样校验）。
- 多选态：画布画多个框 + 编号（从 1 递增）；底部多选条显示 `已选 N 个`、主按钮「拼合截图」、「清空」、提示「Shift 再点添加 / 已选再点移除 · Enter 拼合 · Esc 清空」。
- 普通单击（无 Shift）时先清空多选，再按既有单选流程处理。
- **Enter**：多选态（≥2）→ 调 `snip_capture_regions`；否则仍走既有单选 commit（行为不变）。
- **Esc 优先级**（从高到低）：快速动作条（已有）→ 滚动截图（已有，运行中停止/完成态关闭）→ OCR 面板（已有）→ 选中标注取消（已有）→ 多选清空（保留覆盖层，回到无选区态）→ 取消截图（已有）。

### 1.3 竖向拼合

- 抓取顺序 = `regions` 数组顺序（UI 为编号顺序）；全部成功才落盘，任一区域抓屏/解码失败返回 `Err`，不写文件、不写历史。
- 输出像素画布：宽 = 各区域抓屏实际像素宽的最大值；每张图**水平居中**（左右填背景）；高 = 各图高之和 + `8 * (n - 1)`；**间隔 8px、不透明纯白 `#FFFFFF`**（RGBA 255,255,255,255）；不做缩放。
- 抓屏前先 `close_overlays_blocking()` 并等 60ms（与既有 `snip_capture_region` 一致）；随后逐区域调既有 `capture_region(display_id, global_rect)`。

### 1.4 保存 / 剪贴板 / 历史（复用现有出口）

- 拼合 PNG 交给既有 `commit_flow::finalize_commit`（与默认确认同一计划）：`snip.afterCapture.action` = `saveAndCopy`（默认）/ `saveOnly` / `copyOnly`，`copyOnly` 时由 `snip.autoSaveAfterCopy` 决定是否落盘；落盘走 `save_selection_output`（输出预设 / 格式 / JPEG 质量 / 命名模板 / 快速保存目录）；按计划写剪贴板；落盘时写一条历史（原图 = 拼合 PNG、无标注、`mode = region`、sidecar selection = `{x:0, y:0, w: max区域点宽, h: 合计点高 + 间隔点高}`）。
- 若计划为仅复制且未开启 autoSave：返回 `saved=false`、`path=""`，只写剪贴板，不落盘不写历史（与 M16.1 同口径）。
- 成功且有落盘路径时发 `snipCaptured` 通知并 `finish_commit`（关覆盖层、结束会话、广播 done）；失败 `fail_session` 并返回错误。多选不接快速动作条（见未做项）。
- 不改既有 `snip_commit` / `snip_capture_region`。

## 2. 契约表

### 2.1 设置键 / schema

| 项 | 变化 |
|---|---|
| 设置键 KEYS / CONTRACT_ROWS | **不变**（不新增设置键；复用 `snip.afterCapture.*`、`snip.autoSaveAfterCopy`、`snip.output*`、`snip.saveFormat` 等既有键） |
| store schema | **不变**（当前 `LATEST_SCHEMA_VERSION = 10`；本任务不触 store / 历史表结构） |
| 覆盖层 UI 键位 | Tab = 切层；Shift+Tab = 旧窗口循环；Shift+click = 多选；Enter 多选时拼合；Esc 先清多选 |

### 2.2 core（`yilan_core::snip::window_hit` + mod 导出）

```rust
pub enum Target { Window, Control }                  // as_str: "window" / "control"
pub fn toggle_layer(layer: Target) -> Target         // Tab：Window ⇄ Control
pub struct ControlCandidate { role: String, title: String, frame: Rect }
pub struct TargetHit { target: Target, rect: Rect, window_index: Option<usize>, window_rect: Option<Rect>, control: Option<ControlCandidate> }
pub fn clip_control(frame: Rect, window: Option<Rect>, display: Rect) -> Option<Rect>
pub fn hit_target(candidates: &[WindowCandidate], point: Point, screen: Rect, control: Option<&ControlCandidate>, layer: Target) -> Option<TargetHit>
pub fn normalize_region(rect: Rect, bounds: Rect) -> Option<Rect>
pub fn same_region(a: Rect, b: Rect) -> bool
pub fn add_region(regions: &[Rect], rect: Rect, bounds: Rect) -> Vec<Rect>
pub fn toggle_region(regions: &[Rect], rect: Rect, bounds: Rect) -> Vec<Rect>
pub fn remove_region_at(regions: &[Rect], index: usize) -> Vec<Rect>
pub fn clamp_regions(regions: &[Rect], bounds: Rect) -> Vec<Rect>
```

- `hit_target` 坐标空间与传入的 `candidates`/`screen` 一致（既有 `pick_local` 口径；桌面侧传本地点、screen = `{0,0,display.w,display.h}`）。
- `hit_target`：layer=Window 时忽略 control；layer=Control 时仅当 control.frame 含点且 `clip_control` 成功时返回 `Target::Control`，否则回退 `Target::Window`（dock 贴边带一并保留）。
- `TargetHit.window_index` 为传入 candidates 下标；`control` 仅在控件命中时 Some。

### 2.3 platform（`yilan_platform::snip::ax` + `snip::permission`）

```rust
pub const AX_TIMEOUT_SECONDS: f32 = 0.15;
pub const CONTROL_ROLES: [&str; 17] = [ ...白名单... ];
pub struct ControlInfo { pub role: String, pub title: String, pub frame: SnipRect } // frame = 全局 CG 点
pub fn role_allowed(role: &str) -> bool
pub fn validate_control(granted: bool, role: &str, title: String, frame: Option<SnipRect>) -> Option<ControlInfo>
pub fn accessibility_granted() -> bool
pub fn control_at_point(point: (f64, f64), pid: i32) -> Option<ControlInfo> // 非 macOS 恒 None
```

- `snip::permission::accessibility_granted() -> bool`（macOS `AXIsProcessTrusted() != 0`；非 macOS false）。
- `snip::permission::open_accessibility_settings()` 复用 `crate::permission::open_settings("accessibility")`（不新增 UI 入口）。

### 2.4 desktop 命令 / DTO（`apps/yilan-desktop`）

```rust
// 新增命令: snip_control_at(sessionId, displayId, point) -> Option<ControlHitDto>
#[derive(Serialize)] #[serde(rename_all = "camelCase")]
pub struct ControlHitDto { pub role: String, pub title: String, pub x: f64, pub y: f64, pub w: f64, pub h: f64 } // 屏本地点，已裁到屏/窗口
// 新增命令: snip_capture_regions(sessionId: Option<String>, displayId: u32, regions: Vec<RectDto>) -> MultiCaptureDto
#[derive(Serialize)] #[serde(rename_all = "camelCase")]
pub struct MultiCaptureDto { pub path: String, pub pixel_w: u32, pub pixel_h: u32, pub scale: f64, pub bytes: usize, pub regions: usize, pub gap_px: u32, pub saved: bool }
// 既有命令 snip_permission_status 的 DTO 追加字段（向后兼容）
pub struct SnipPermissionDto { pub screen_recording: bool, pub accessibility: bool }
// multi.rs（独立 helper，不碰 output-tools 的 combine/transform 文件）
pub const MULTI_GAP_PX: u32 = 8;
pub const MAX_MULTI_REGIONS: usize = 20;
pub fn stitch_vertical(images: &[Bitmap], gap: u32) -> Result<Bitmap, String>
pub fn capture_and_commit(display, regions, capture, snip, preset, timestamp, port, history) -> Result<MultiOutcome, String>
```

- `ControlHitDto` 坐标 = 屏本地点（左上原点）；`snip_control_at` 在无辅助功能权限 / 无窗口 / AX None / 回退窗口层时返回 `null`（不报错）；会话失效返回 `Err(String)`。
- `snip_capture_regions`：`regions` 为屏本地点，`sessionId` 可缺省取当前会话；`regions` 先 clip 到屏内并去重/丢 <1pt，少 2 个或多于 20 个返回 `Err`（不落盘）；成功后覆盖层已关闭、会话结束。
- 新命令在 `apps/yilan-desktop/src/lib.rs` `invoke_handler` 注册；`snip_permission_status` 在原 DTO 上追加 `accessibility`（原 `screen_recording` 字段名不变，序列化保持 snake_case）。

### 2.5 UI（`ui/src/lib/snip`）

- 新 `targets.ts`（纯函数 + 单测）：`toggleLayer`、`resolveTarget(windows, control, point, viewport, layer)`、`controlLabel`/`controlRoleLabel`、`clampRegion`、`sameRegion`、`addRegion`、`toggleRegion`、`removeRegionAt`、`clampRegions`、`toggleMultiSelection`、`escapeAction`。
- `types.ts` 增 `TargetLayer = "window" | "control"`、`ControlView = { role, title, x, y, w, h }`。
- `api.ts` 增 `fetchControlAt({ sessionId, displayId, point }) -> Promise<ControlView | null>`、`captureRegions({ sessionId, displayId, regions }) -> Promise<MultiCaptureResult>`、`fetchSnipPermission() -> Promise<{ screen_recording, accessibility }>`；`MultiCaptureResult` 字段与 DTO 同构。
- `render.ts`：`SceneOptions` 增 `hoverKind?: "window" | "control"`、`multi?: { rect, kind }[]`；控件悬停绿色细线；多选框带编号。
- `Overlay.svelte`：`targetLayer` 默认 `window`；悬停节流探测 AX 并缓存；Tab 切层并 toast；Shift+click 多选；多选条；Enter 多选拼合；Esc 优先级按 §1.2；提示行显示当前层与 Shift 多选。
- `keys.ts`：`Tab` → `{ type: "layerToggle" }`；`Shift+Tab` → `{ type: "windowCycle" }`。
- 不改 `ui/src/lib/settings/*`（无新设置键）。

## 3. 实现落点

- **core** `crates/yilan-core/src/snip/window_hit.rs`：`Target` :207、`toggle_layer` :222、`ControlCandidate` :231、`TargetHit` :239、`clip_control` :250、`hit_target` :270、`normalize_region` :307、`same_region` :316、`add_region` :324、`toggle_region` :337、`remove_region_at` :352、`clamp_regions` :362；单测 :577-700（新增 5 条：切层、控件优先 + 裁窗、裁屏/菜单不相交、无控件回退窗口、多选累积/去重/toggle/移除/裁剪）。导出在 `crates/yilan-core/src/snip/mod.rs:68-73`。
- **platform** `crates/yilan-platform/src/snip/ax.rs`：`AX_TIMEOUT_SECONDS` :11、`CONTROL_ROLES` :13、`ControlInfo` :35、`role_allowed` :41、`validate_control` :46、`accessibility_granted` :73、macOS `control_at_point` :173（`AXUIElementCreateApplication(pid)` → `AXUIElementSetMessagingTimeout(0.15)` → `AXUIElementCopyElementAtPosition` → 白名单角色才读 title/frame）、非 macOS :226、公开入口 :232；单测 :245-308（白名单、无权限/非法 frame 拒绝、接受、无权限探测不 panic）。`snip::permission::accessibility_granted` / `open_accessibility_settings`：`crates/yilan-platform/src/snip/permission.rs:90-97`（macOS :29 / :45）。`snip/mod.rs` 导出 :7 / :20。
- **desktop 命令 / DTO** `apps/yilan-desktop/src/snip/commands.rs`：`ControlHitDto` :81、`MultiCaptureDto` :93、`SnipPermissionDto.accessibility` :105、`snip_control_at` :269、`snip_capture_regions` :358、`snip_permission_status` :569；`apps/yilan-desktop/src/lib.rs:114-115` 注册。
- **desktop 多选 helper（独立，不改 output-tools 的 combine/transform）** `apps/yilan-desktop/src/snip/multi.rs`：`MULTI_GAP_PX = 8` :21、`MAX_MULTI_REGIONS = 20` :23、`MULTI_BACKGROUND = #FFFFFF` :25、`MultiOutcome` :29、`stitch_vertical` :41、`capture_and_commit` :98（顺序抓屏 → 解码 → 竖拼 → 既有 `commit_flow::finalize_commit`）；单测 :271（间隔/居中/背景）、:293（保存+复制+历史 + 像素正确）、:367（抓屏失败整体失败不落盘、<2 个拒绝）。`session_display` 在 `apps/yilan-desktop/src/snip/mod.rs:408`，模块声明 :13。
- **UI 纯逻辑** `ui/src/lib/snip/targets.ts`：切层 :10、角色标签 :34/:38、缓存控件 :56、裁剪 :63、多选 :86/:94/:102/:106、按层命中 :125、Shift 多选状态 :146、Esc :166；单测 `targets.test.ts`（6 条：切层/标签、窗口层忽略控件+控件回退+视口裁剪、离开控件失效、多选累积/去重/切换/移除、Shift 三态、Esc 优先级）。`keys.ts:50-51`（Tab → layerToggle；Shift+Tab → windowCycle）、`keys.test.ts` 增 2 条断言。
- **UI 渲染 / 接线** `ui/src/lib/snip/Overlay.svelte`：状态 :200-208、`layerStatus` :263、节流探测 :585 / :597、`updateHover` :626、`toggleTargetLayer` :1003、`shiftSelectAt` :1024、`captureMulti` :1059、`onKeyDown`（Esc 优先级 / Enter 多选 / Tab） :1362、提示行 :1741、多选条 :1769；`render.ts`：`hoverKind` / `multi` :24-26、`drawHover` :150（控件绿 #30D158 1.5px / 窗口蓝 #0A84FF 2px）、`drawMulti` :188（多框 + 编号）；`overlay.css` `.multi-bar` :158 起；`types.ts` :107-115 `TargetLayer`/`ControlView`；`api.ts` :35-72 权限 / 控件 / 多选区调用。

## 4. 验收命令与真实输出

均在 worktree `/Users/bsfeng/IdeaProjects/look-wt-m164-window-multi` 执行；日志在 `/tmp/m164-window-*.log`；每条命令用 `(cmd > log 2>&1; echo exit=$?)` 记录真实退出码（未接 `tail`）。

| 命令 | 真实结果 | 日志 |
|---|---|---|
| `cargo test -p yilan-core window_hit` | **18 passed / 0 failed**（含新增 5 条） | `/tmp/m164-window-core-test.log` |
| `cargo test -p yilan-core snip::` | **211 passed / 0 failed**，`core_snip_exit=0` | `/tmp/m164-window-core-snip.log` |
| `cargo test -p yilan-platform snip::ax` | **4 passed / 0 failed** | `/tmp/m164-window-platform-test.log` |
| `cargo test -p yilan-platform snip::` | **58 passed / 0 failed**，`platform_snip_exit=0` | `/tmp/m164-window-platform-snip.log` |
| `cargo test -p yilan-desktop snip::multi` | **3 passed / 0 failed** | `/tmp/m164-window-desktop-test.log` |
| `cargo test -p yilan-desktop snip::` | **51 passed / 0 failed**（另 0 tests 的 bin 目标），`desktop_snip_exit=0` | `/tmp/m164-window-desktop-snip.log` |
| `cargo ck` | **exit 0**（Finished dev profile in 3.57s） | `/tmp/m164-window-ck.log` |
| `cargo lint` | **exit 0**（Finished in 11.18s） | `/tmp/m164-window-lint.log` |
| `cargo fmt --all -- --check` | **exit 0** | `/tmp/m164-window-fmt.log` |
| `cd ui && pnpm check` | **exit 0**，svelte-check **0 errors / 0 warnings** | `/tmp/m164-window-ui-check.log` |
| `cd ui && pnpm test` | **exit 0**，**141 passed / 0 failed**（新增 `targets.test.ts` 与 keys 断言） | `/tmp/m164-window-ui-test.log` |
| `cd ui && pnpm build` | **exit 0**（built in 1.31s） | `/tmp/m164-window-ui-build.log` |
| `pnpm install --frozen-lockfile --offline` | `install_exit=0`（初始 `ui/node_modules` 缺失，离线补装） | `/tmp/m164-window-pnpm-install.log` |
| `git diff --check` | **exit 0**（提交前检查） | 终端输出 |

过程记录：首次 `cargo ck` 失败 2 次（platform ax `point` 局部变量遮蔽 helper；desktop `pub mod multi` 未声明），均已修复；首次 desktop 单测 1 失败（间隔行 y 期望错位到第二张图），修正断言后 3/3 通过。

## 5. 未验证项

- 真实辅助功能授权下的 AX 命中（Safari / 系统设置 / VS Code 悬停、200ms 内、框误差 ≤2pt）——本机是否已授权未保证；无权限降级路径由纯函数 + 条件测试覆盖（`probe_degrades_without_permission_and_never_panics` 在未授权时断言 None）。
- 真实桌面 Shift 多选 → 拼合 → 落盘/剪贴板的 Tauri 真机端到端：只做 core/desktop 纯逻辑 + 合成 `CapturedImage` + 临时目录 + 注入 ClipboardPort/HistoryStore 单测；没有真实 `screencapture` 两次抓屏与真实 Tauri 命令装配。
- 真机 Tauri webview 的 Tab/Shift+click/Esc 键鼠交互路径（UI 纯函数 / svelte-check / build 覆盖；无 DOM 自动化 / 无真机截图）。
- 多屏 / 负坐标副屏的 AX 全局点与裁屏真机行为（core 裁剪与平台坐标换算有单测；`snip_control_at` 的全局→本地点真机未跑）。
- 真实 AX 角色白名单覆盖（Electron / WebView 的 AX 树差异、菜单 / Dock 的 AX 元素、标题回退到 AXValue 的实际表现）未真机采样。
- 多选抓屏失败后的 UI 提示：命令在关闭覆盖层后抓屏，失败时覆盖层已关闭，错误仅返回调用方；未验证用户可见的失败提示（不会落盘/写历史由单测覆盖）。
- 多选结果走输出预设 / JPEG / 快速动作条：`finalize_commit` 的预设/格式路径由既有单测覆盖，多选 + 非 `none` 预设未单独真机验证；多选不显示快速动作条。
- UI 离屏视觉验收：未做截图级验收（控件绿色描边、编号多选框、多选条）；仅 svelte-check / 单测 / build。

## 6. 未做项

- 多选后的快速动作条（`showQuickActions`）未接：多选命令成功后直接关闭覆盖层；快速动作条仅单选 `snip_commit` 已有行为。
- 多选区域不在同一屏：入口只在当前覆盖层屏（`displayId` 单屏）；跨屏多窗口未做。
- 多选没有单独的标注/编辑阶段：拼合结果直接走保存/复制/历史。
- 控件层不做整棵 AX 树遍历 / 控件循环；只做指针点元素探测 + 白名单过滤。
- 多选拼合后历史重开：按现有 `finalize_commit` 写入 `mode=region`、selection 为输出点尺寸，重开会进入既有历史再标注窗（未专门验证重开后的坐标）。
