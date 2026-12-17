# gap-ui-align · clipboard.captureMode 按需生效 + 4 个未接键诚实化

> 子 agent：gap-ui-align · 基线 HEAD `7a244e8` · 日期 2026-12-17 · 只改本文件所在 write scope，不 commit/push。
> 背景：[27-M15未实现项对齐验收](../27-M15未实现项对齐验收.md) §4 列出的 5 个「未接」项：`clipboard.captureMode=on_demand`、`appearance.renderTier`、`clipboard.imageOCREnabled`、`snip.autoSaveAfterCopy`、`snip.pinDisplayImageFiles`。

## 任务契约

1. **A 实现**：`clipboard.captureMode == "on_demand"` 时，后台采集线程不再按 `change_count` 轮询采集（低频巡检暂停 / 设置切换后 sleep）；改为面板打开成功后（`panel::show` / `panel::show_from_hotkey` 的 `window.show().is_ok()` 分支）触发一次按需采集；`clipboard_capture_now` 手动命令仍可用；默认 `polling` 行为不变。
2. **B 诚实 UI**：4 个已确认无真实消费方的设置控件改为禁用并在 hint 明写「暂未接入（保留设置键）」/「待拍板」；保留设置键、行、锚点与 catalog 索引（不改默认值 / 键表 / catalog 计数）。

## Write scope

- Rust：`apps/yilan-desktop/src/clipboard/capture.rs`、`apps/yilan-desktop/src/panel.rs`（仅按需触发点）、`crates/yilan-core/src/clipboard/**`（纯调度口径）
- UI：`ui/src/lib/settings/pages/AppearancePage.svelte`、`CapturePage.svelte`、`ClipboardPage.svelte`、`ui/src/lib/clipboard/ClipboardPage.svelte`、`ui/src/lib/clipboard/api.ts`
- 文档：`docs/m15-gap/ui-align.md`
- 未改：`ui/src/lib/settings/api.ts`、`token/**`、`billing/**`、`snip/**`、`notify/**`、`docs/27`、catalog.ts、search.test.ts（保留行，无需改计数）。

## 已确认事实（基线 7a244e8）

- `capture.rs:22-64` `run()` 只按 `change_count` 轮询，从不读 `capture_mode`；`ClipSettings.capture_mode` 仅回显进 `ClipStatus`（`clipboard/mod.rs:173`）。
- `panel.rs:128-131`（show）与 `141-144`（show_from_hotkey）在 `window.show().is_ok()` 后聚焦 + `notify_visibility(app, true)`；`notify_visibility` 自带去重，按需触发挂在它之后不重复 `panelToggle`。
- `panel.rs` 由 gap-panel / gap-events 改过（当前含 `clipboard.panel*` 几何、`PANEL_VISIBLE`）；只加触发调用，不动几何 / 通知。
- `Switch.svelte` / `Select.svelte` 均支持 `disabled` 并已带禁用样式（`:disabled { opacity … cursor: default }`）。
- UI grep `capture_now|captureNow` 无命中：没有「立即采集」入口，本次新增。
- UI mock `ClipboardPort`（`ui/src/lib/clipboard/types.ts:185`）无 capture 方法；本次不加接口字段（types/mock 不在 write scope），DEV mock 下 `clipboardCaptureNow()` 返回 `null`。

## 实现决定

### A. 按需采集

1. **纯调度口径下沉 core**（`crates/yilan-core/src/clipboard/poll.rs`）：
   - `should_poll_capture(mode) -> bool`：`CaptureMode::parse` 后仅 `Polling` 为 true（未知 / 旧值仍按默认轮询，不改变现状）。
   - `capture_tick_ms(mode, idle_seconds, app_frontmost)`：polling 沿用既有 `poll_interval_ms(...).max(250)`；`on_demand` 固定 `ON_DEMAND_TICK_MS = 1_000`（只巡检暂停 / 设置，不读剪贴板）。
2. **`capture.rs::run`**：读 `settings.capture_mode` 分流。polling 分支保持原逻辑（含 `last_capacity` 60s 清理）；on_demand 分支不调用 `change_count`、`idle_seconds`、`is_app_frontmost`，只同步已见计数 → 低频容量清理 → sleep 1s。启动时：polling 记当前 `change_count` 为已见（原行为）；on_demand 置哨兵 `i64::MIN`，首次打开面板会采一次当前剪贴板（即使内容在启动前已存在）。
3. **面板打开触发**（`capture.rs::capture_on_panel_open`，`panel.rs` 两处各加一行调用）：仅 on_demand 且未暂停生效；用 `change_count` 与上次已见计数比较，**只在剪贴板变化时采集**，避免每次开面板把同一条 upsert（`copy_count + 1`）——这是「或等价」的落点；采集成功（含 Ok(None) 的忽略 / 内部写入）后记录已见计数，`Err` 不记录以便下次打开重试。采集到条目后 `prune_count`（与手动命令同口径）。
4. 轮询 / 按需共用模块级 `LAST_SEEN_COUNT`（进程内单采集线程 + 面板线程），切换模式不重复采集；轮询线程读 `change_count` 时同步该值。
5. **手动入口**：`clipboard_capture_now` 命令不动（无条件采集）；新增 `api.clipboardCaptureNow()` → 面板页头「立即采集」按钮（复用 `.text-btn`），空 / 被忽略 / 失败均有 toast，成功后 reload + refreshMeta。

### B. 诚实 UI（全部选方案 a：disabled + hint，保留行 / 设置键 / 锚点；catalog 与 search.test 88 条计数不变）

| 键 | 页面（基线行号） | 改法 |
|---|---|---|
| `appearance.renderTier` | `AppearancePage.svelte:54-62` | `Select disabled`；hint 改「暂未接入（保留设置键）：本仓暂无持续渲染帧率调度，切换不会影响界面」；`anchor=renderTier` 保留 |
| `clipboard.imageOCREnabled` | `settings/pages/ClipboardPage.svelte:154-160` | `Switch disabled`；hint 改「暂未接入（保留设置键）：本地 OCR 入库尚未实现，开关不会影响采集」 |
| `snip.autoSaveAfterCopy` | `CapturePage.svelte:220-226` | `Switch disabled`；hint 改「待拍板：与「确认即保存并复制」的现有流程冲突，暂未生效（保留设置键）」 |
| `snip.pinDisplayImageFiles` | `CapturePage.svelte:371-377` | `Switch disabled`；hint 改「暂未接入（保留设置键）：暂无剪贴板项 → 贴图窗入口，开关不会影响行为」 |

未改这 4 个键的 core 默认值 / `keys/table.rs` 键表 / `defaults.ts` / `types.ts`。

## 改动清单（最终行号）

| 文件 | 改动 |
|---|---|
| `crates/yilan-core/src/clipboard/poll.rs` | `ON_DEMAND_TICK_MS=1_000`、`should_poll_capture`（:26）、`capture_tick_ms`（:31）；新增 2 条单测（:61-80） |
| `crates/yilan-core/src/clipboard/mod.rs` | 导出 `capture_tick_ms` / `should_poll_capture` / `ON_DEMAND_TICK_MS` |
| `apps/yilan-desktop/src/clipboard/capture.rs` | `run()` 按模式分流（:27-87）；`should_capture_on_demand`（:92）+ `capture_on_panel_open`（:107）；测试 `on_demand_capture_only_runs_for_changed_clipboard`（:472） |
| `apps/yilan-desktop/src/panel.rs` | `show`（:132）与 `show_from_hotkey`（:146）`window.show().is_ok()` 后调用按需触发；未动 `notify_visibility` / 几何 |
| `ui/src/lib/clipboard/api.ts` | 新增 `clipboardCaptureNow()`（:115），mock 返回 null |
| `ui/src/lib/clipboard/ClipboardPage.svelte` | state `capturing`（:59）+ `captureNow()`（:353）+ 页头「立即采集」`.text-btn`（:726-734，`data-testid=capture-now`）+ `:disabled` 样式 |
| `ui/src/lib/settings/pages/AppearancePage.svelte` | `renderTier` Select `disabled={true}`（:60）+ hint |
| `ui/src/lib/settings/pages/ClipboardPage.svelte` | `imageOCREnabled` Switch `disabled={true}`（:158）+ hint |
| `ui/src/lib/settings/pages/CapturePage.svelte` | `autoSaveAfterCopy` Switch `disabled={true}`（:224）+ hint；`pinDisplayImageFiles` Switch `disabled={true}`（:376）+ hint |
| `docs/m15-gap/ui-align.md` | 本交接 |

未改 `catalog.ts` / `search.test.ts`（行全部保留，88 条计数不变）、未改 4 键的默认值与键表。

## 验证（最终树实测）

| 命令 | exit | 结果 |
|---|---|---|
| `cargo ck` | 0 | 0 warning（日志 `/tmp/gap-ui-align-final.log`，`grep -c warning` = 0） |
| `cargo test -p yilan-core clipboard::poll` | 0 | **4 passed / 0 failed**（原 2 + 新 2） |
| `cargo test -p yilan-desktop --lib clipboard::capture` | 0 | **6 passed / 0 failed**（原 5 + 新 1） |
| `cargo test -p yilan-desktop --lib panel::tests` | 0 | **4 passed / 0 failed** |
| `cd ui && pnpm check` | 0 | 0 errors / 0 warnings |
| `cd ui && pnpm test` | 0 | **109 passed / 0 failed**（未改 UI 测试计数） |
| `rustfmt --edition 2021 --check`（4 个改动的 Rust 文件） | 0 | 通过（只格式化了本次改动的文件） |
| `git diff --check` | 0 | 通过 |

日志：`/tmp/gap-ui-align-ck.log`（首次 ck）、`/tmp/gap-ui-align-final.log`（最终 ck + 三条定向测试）、`/tmp/gap-ui-align-check.log`、`/tmp/gap-ui-align-test.log`；均未进仓库。

## 未完成 / 风险

- **真机未验**：on_demand 下面板打开（托盘 / 热键）→ 采集 → 列表刷新、暂停中打开不采、模式热切换，均未在真实 Tauri 窗口点击；本轮证据只有编译 + 纯函数单测 + `pnpm check` / `pnpm test`，未做 UI 截图（未抢焦点）。
- **未跑全量**：按分工只跑 `cargo ck` + 3 条定向测试 + `pnpm check` / `pnpm test`；未跑 `cargo t` / `lint` / `pnpm build`（留给 lead 收口）。
- `clipboard_capture_now` 语义保持原样：无条件 `capture_once`，内容未变也会 upsert 使 `copy_count + 1`；按需面板触发则用 `change_count` 去重，不会每次开面板虚增。
- DEV mock：`clipboardCaptureNow()` 返回 null（`ClipboardPort` 无采集方法，types/mock 不在 write scope），只影响浏览器预览，不伪造条目。
- 按需模式下若采集失败（DB / 剪贴板读失败）不会消耗当前 `change_count`，下次打开面板重试。
- 并发窗口极窄：面板触发读到 on_demand 后设置恰被切到 polling 并同时采集，可能有一次重复 upsert；未加锁（单采集线程 + 主线程面板触发，未复现）。
