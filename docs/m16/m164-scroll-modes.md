# M16.4 · 长截图边界与手动模式（P1-3）

> 提交：`9287704`（feat：core/desktop/settings/UI 实现与单测 + 本文档）；后续文档回填见 `git log`。
> 分支 `m164/scroll-modes`（基线 `455f451`）· write scope：`crates/yilan-core/src/snip/{scroll.rs,tests/scroll.rs}`、`crates/yilan-core/src/settings2/{features.rs,keys/{table.rs,rows.rs,tests.rs}}`、`apps/yilan-desktop/src/snip/{scroll.rs,commands.rs}`、`apps/yilan-desktop/src/lib.rs`（注册命令）、`ui/src/lib/snip/{api.ts,prefs.ts,prefs.test.ts,Overlay.svelte}`、`ui/src/lib/settings/{defaults.ts,types.ts,catalog.ts,mock.ts,pages/CapturePage.svelte}`、`docs/m16/m164-scroll-modes.md`。

## 1. 语义定稿

- **模式** `snip.scrollMode` = `auto | manual | up`，默认 `auto`：
  - `auto`（原行为）：选区中心自动发滚轮，向下滚；首段无变化时允许翻转方向重试一次；连续 3 帧无变化停止；最多 40 段。
  - `manual`：**不发滚轮**；driver 每 250ms 抓一帧交给 `Stitcher` 匹配合并，用户自己滚页面。`Enter`（`snip_scroll_finish`）→ 收尾、保存、status=`success`；`Esc`（`snip_scroll_stop`）→ 停止并保存已拼段，status=`partial`（与既有 Esc 口径一致，**不丢弃**已拼段）。
  - `up`：自动向上滚（负方向），**不**在首段无变化时翻转方向；到顶无变化（已有 ≥2 段）→ status=`success`。
- **最大高度** `snip.scrollMaxHeight`：单位像素，默认 `32768`，clamp 到 `32768..=400000`（低于下限按 32768、高于上限按 400000，不报错）；core 的 `clamp_max_height` 是唯一口径，keys 表 min/max 与设置页归一一致。
- **三态退出** `ScrollStop::Success | Partial | Failed`（纯函数 `classify_stop(reason, segments)`）：

| status | 含义 | 触发 reason（segments 为已拼段数） |
|---|---|---|
| `success` | 滚到内容尽头或用户完成 | `no_change` 且 segments ≥ 2；`complete`（manual 按 Enter） |
| `partial` | 中途停下但已有可保存前段 | `jump` / `too_small` / `full` / `cancelled`（segments ≥ 1）；`no_scroll` 且 segments ≥ 2 |
| `failed` | 首段失败或无有效内容 | segments = 0；`no_scroll`（首段无法滚动，只拿到首屏）；segments = 1 的 `no_change` |

- **首段抓取失败**（`capture_frame` 第一帧 Err）保持返回 `Err`，UI 侧映射为 `status=failed`（不落盘、不伪造路径）；`path` 为空。
- **内存护栏**：`Stitcher` 在段数（40）、`maxHeight`、总字节（`MAX_STITCH_BYTES = 512 MiB`）与宽度（`MAX_WIDTH = 16384`）任一超限时返回 `StitchOutcome::Full`（停止但保留已拼段 → `partial`）；加法用 `checked_mul` 防溢出。`Stitcher::new` 仍为 32768 默认上限（旧单测/旧调用不退化），新 driver 用 `Stitcher::with_limit(first, maxHeight)`。

## 2. 契约表

### 2.1 设置键（KEYS 173 → 175，CONTRACT_ROWS 80 → 81）

| 键 | 类型 | 默认 | 范围 / 枚举 | 段 | 行 |
|---|---|---|---|---|---|
| `snip.scrollMode` | Enum | `auto` | `auto` / `manual` / `up` | Snip | 45 |
| `snip.scrollMaxHeight` | Int | `32768` | 32768..=400000（px） | Snip | 45 |

`rows.rs` 新增第 81 行（Section::Snip）「长截图模式与最大高度（M16.4）」。store schema 不变（`LATEST_SCHEMA_VERSION=10`，本任务不触 store）。

### 2.2 core（`yilan_core::snip::scroll`）

```rust
pub const MIN_MAX_HEIGHT: u32 = 32_768;
pub const MAX_MAX_HEIGHT: u32 = 400_000;
pub const MAX_STITCH_BYTES: usize = 512 * 1024 * 1024;
pub enum ScrollMode { Auto, Manual, Up }          // parse / as_str / label
pub struct ScrollPlan { mode, max_height: u32, direction: i32, auto_scroll: bool, flip_on_first_no_change: bool }
pub fn plan(mode: ScrollMode, max_height: i64) -> ScrollPlan
pub fn clamp_max_height(value: i64) -> u32
pub enum ScrollStop { Success, Partial, Failed }  // as_str: success/partial/failed; label 中文
pub fn classify_stop(reason: &str, segments: usize) -> ScrollStop
impl Stitcher { pub fn with_limit(first: Frame, max_height: u32) -> Self; pub fn max_height(&self) -> u32 }
```

- `ScrollPlan.auto_scroll = mode != Manual`；`direction = Up ? -1 : 1`；`flip_on_first_no_change = mode == Auto`。
- `ScrollStop::as_str` 稳定码：`success` / `partial` / `failed`，供 DTO `status` 使用。

### 2.3 desktop（`apps/yilan-desktop`）

```rust
pub struct ScrollOptions { pub mode: ScrollMode, pub max_height: u32 }  // Default: Auto / 32768
pub fn capture(app, display, rect, port, options: &ScrollOptions) -> Result<ScrollOutcome, String>
pub fn request_finish()
pub const REASON_COMPLETE: &str = "complete";
```

- `ScrollOutcome` 新增 `status: ScrollStop`；`pixel_h` 即拼接像素高（DTO 的 `stitchedHeight`）。
- `snip_scroll_capture` 读 `SettingsStore::new().current().snip` 的 `scroll_mode` / `scroll_max_height` 组成 `ScrollOptions`；DTO 新增 `status` / `stitchedHeight` / `mode` / `maxHeight`，旧字段保留。
- 新增命令 `snip_scroll_finish`（manual 的 Enter）→ `scroll::request_finish()`；`snip_scroll_stop`（Esc）语义不变。
- 纯逻辑 `step_after_push(outcome, mode, segments, streak, direction_tried) -> DriverStep` 供单测覆盖 auto 翻转/连续无变化、manual 不自动停、up 不翻转、jump/too_small/full 停止。

### 2.4 UI（`ui/src/lib/snip`）

- `ScrollCaptureResult` 增 `status: "success"|"partial"|"failed"`、`stitchedHeight: number`、`mode: ScrollMode`、`maxHeight: number`；新增 `scrollFinish(): Promise<boolean>`。
- `SnipUiPrefs` 增 `scrollMode` / `scrollMaxHeight`（`prefsFromSnip` 与 Rust 同口径 clamp：未知 → auto，数值 clamp 32768..400000）。
- Overlay `ScrollCard` 增 `status` / `mode` / `stitchedHeight`：完成态顶部状态条三色（success 绿 / partial 黄 / failed 红）+ 状态文案 + 已拼高度 + 当前模式 + 提示；manual 运行态显示「手动滚动中 · 滚动页面后按 Enter 完成 · Esc 停止」，Enter 触发 `scrollFinish`，Esc 仍 `scrollStop`。
- Overlay `ScrollCard` 增 `status` / `mode` / `stitchedHeight`（running / failed 未知时为 `null`，界面显示「—」不伪造 0）：完成态顶部状态条三色（success 绿 / partial 黄 / failed 红）+ 状态文案 + 已拼高度 + 当前模式；manual 运行态显示「请滚动页面，定时抓帧并拼接」+「Enter 完成 · Esc 停止（保留已拼段）」，Enter 触发 `scrollFinish`，Esc 仍 `scrollStop`；自动/向上运行态显示当前模式与「正在逐段抓取并拼接 · Esc 停止并保留已抓段」。
- CapturePage：截图卡片加「长截图模式」Select（自动滚动 / 手动滚动 / 向上滚动）与「长截图最大高度」Stepper（32768–400000 px, step 4096, suffix px）。

### 2.5 设置页同步文件

`ui/src/lib/settings/{defaults.ts,types.ts,catalog.ts,mock.ts,pages/CapturePage.svelte}`；`catalog.ts` 的 CapturePage 行标签同步提到长截图模式/最大高度。
- `ui/src/lib/settings/{defaults.ts,types.ts,catalog.ts,pages/CapturePage.svelte}` 已同步；`catalog.ts` 的 CapturePage 行标签新增「长截图模式与最大高度」，`ui/src/lib/settings/search.test.ts` 的 ITEMS 计数 88 → 89。
- `ui/src/lib/settings/mock.ts` 无显式 snip 字段（由 `defaultSettings()` 派生 + localStorage 深合并），新增键自动生效，无需改动。

## 3. 实现落点

- **core** `crates/yilan-core/src/snip/scroll.rs`：`ScrollMode` :32、`ScrollPlan` :72、`clamp_max_height` :83、`plan` :88、`ScrollStop` :100、`classify_stop` :129；`Stitcher{max_height,max_bytes}` :332、`with_limit` :343、`with_budget` :348、`max_height` :373；`push` :382（`:399` 段数/高度、`:421` 高度上限、`:422-427` `checked_mul` 字节预算、`:383-388` 宽度护栏、`Frame::new` `checked_mul` 防溢出）。
- **core 单测** `crates/yilan-core/src/snip/tests/scroll.rs`：模式与计划 :250、maxHeight clamp :269、三态分类 :286、跨 32768 拼接 :304、内存预算/宽度护栏 :338；原 13 条自动拼接单测未改断言。
- **设置模型** `crates/yilan-core/src/settings2/features.rs`：字段 :399-401、默认 :427-428、归一 :449-450；`keys/table.rs` :197-198；`keys/rows.rs` :395-401（第 81 行）；`keys/tests.rs` :20-21（175 键）、:98（81 行）。
- **desktop driver** `apps/yilan-desktop/src/snip/scroll.rs`：`MANUAL_POLL_MS` :33、`REASON_COMPLETE` :43、`FINISH`/`request_finish` :48-58、`ScrollOptions` :78、`DriverStep` :94、`step_after_push` :105、`capture` :185（手动分支 :275-286、finish 出口 :243-247、maxHeight 提前出口 :253-257、`with_limit` :231、`classify_stop` :327 附近）；desktop 单测 `mod tests` :464（4 条）。
- **命令/DTO** `apps/yilan-desktop/src/snip/commands.rs`：`ScrollCaptureDto.status/stitched_height/mode/max_height` :248-253、`snip_scroll_capture` :262（读设置 :278-284、status :302）、`snip_scroll_stop` :315、`snip_scroll_finish` :321-324；`apps/yilan-desktop/src/lib.rs` :137 注册。
- **UI api** `ui/src/lib/snip/api.ts`：`ScrollCaptureResult` :204-223（`status`/`stitchedHeight`/`mode`/`maxHeight`）、`scrollCapture` :229、`scrollFinish` :242。
- **UI prefs** `ui/src/lib/snip/{types.ts:38-39,prefs.ts:30-31,53-54,100-101,121-122,prefs.test.ts}`：`ScrollMode` 类型、默认 auto/32768、clamp 32768..400000。
- **UI Overlay** `ui/src/lib/snip/Overlay.svelte`：`ScrollCard` :123-134（status/mode/stitchedHeight :129-131）、`scrollModeLabel` :140、键位 :1090-1103（manual 运行态 Enter → finishScroll）、运行态初始化 :1200-1206、结果映射 :1214-1226、catch failed :1232-1241、`finishScroll` :1254、状态条模板 :1522-1545；样式 `ui/src/lib/snip/overlay.css` :179-204（success/partial/failed/running 三色）。
- **UI 设置页** `ui/src/lib/settings/pages/CapturePage.svelte`：`SCROLL_MODES` :35、模式 Select :397-404、最大高度 Stepper :406-417；`defaults.ts` :141-142、`types.ts` :135/146-148、`catalog.ts` 的 capture 行、`search.test.ts` :42-43。

## 4. 验收命令与真实输出
均在 worktree `/Users/bsfeng/IdeaProjects/look-wt-m164-scroll-modes` 执行；日志在 `/tmp/m164-scroll-modes-*.log`（未接 `tail`，直接记录真实 exit code）。

| 命令 | 真实结果 | 日志 |
|---|---|---|
| `cargo test -p yilan-core snip::` | **199 passed / 0 failed**（含全部 snip 单测）；`core_snip_exit=0` | `/tmp/m164-scroll-modes-core-snip.log` |
| `cargo test -p yilan-core scroll`（scroll 模块） | **18 passed / 0 failed**（旧 13 + 新 5） | `/tmp/m164-scroll-core-test.log` |
| `cargo test -p yilan-desktop snip::scroll` | **4 passed / 0 failed**（auto 翻转/3 帧、manual 不停、up 不翻转、jump/too_small/full） | `/tmp/m164-desktop-scroll-test.log` |
| `cargo test -p yilan-desktop snip::` | **39 passed / 0 failed**，`desktop_snip_exit=0` | `/tmp/m164-scroll-modes-desktop-snip.log` |
| `cargo test -p yilan-core settings2::` | **109 passed / 0 failed**（含 175 键 default 对照、81 行契约、`snip.scrollMode/scrollMaxHeight` 默认值与模型一致） | `/tmp/m164-scroll-modes-settings2.log` |
| `cargo ck` | **exit 0**（0 error / 0 warning） | `/tmp/m164-scroll-modes-ck.log` |
| `cargo lint`（clippy workspace all-targets -D warnings） | **exit 0** | `/tmp/m164-scroll-modes-lint.log` |
| `cargo fmt --all -- --check` | **exit 0** | `/tmp/m164-scroll-modes-fmt.log` |
| `cd ui && pnpm check` | **0 errors / 0 warnings**，`check_exit=0` | `/tmp/m164-scroll-modes-ui-check.log` |
| `cd ui && pnpm test` | **125 passed / 125**，`test_exit=0` | `/tmp/m164-scroll-modes-ui-test.log` |
| `cd ui && pnpm build` | **exit 0**（built in 898ms） | `/tmp/m164-scroll-modes-ui-build.log` |
| `git diff --check` | **exit 0** | 终端输出 |
- 首次 UI 门禁失败：`ui/src/lib/settings/search.test.ts:43` 期望 88 实际 89（新增 catalog 行），已把计数更新为 89；复跑 125/125 通过。
- `ui/node_modules` 初始缺失，已 `pnpm install --frozen-lockfile --offline`（exit 0，538ms，`/tmp/m164-pnpm-install.log`）。

## 5. 未验证项
- 真实屏幕上的 manual 手动滚动 / Enter 完成 / Esc 停止 / up 向上滚动 E2E（需屏幕录制权限 + 真实桌面窗口，本环境只做纯逻辑与合成帧单测）。
- 400000px 大图的真实内存占用与导出耗时（只验证了 `MAX_STITCH_BYTES` 上限与 `maxHeight` 逻辑）。
- 真机 Tauri webview 的 Overlay 状态条渲染 / Enter 键路径（只做 svelte-check / build）。

## 6. 未做项
- 滚动速度设置（Scroll Speed）未加：调研列为可选，本轮只做 mode / maxHeight。
- 惯性滚动 / 懒加载的专门误判处理未做（沿用行指纹匹配与 3 帧确认）。
- manual 的 Esc 未做「丢弃全部已拼段」：沿用既有「停止并保留已拼段」口径（见 §1）。
