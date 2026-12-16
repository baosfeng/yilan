# M10 · 10.5 面板/托盘入口 + 10.6 剪贴板 ⌘1–9 快速粘贴 · 验收记录

> 实现：m10-entry · 契约：[20-对标差距与新里程碑](../20-对标差距与新里程碑.md) §3 M10 第 10.5 / 10.6 行
> 截图均为真机（`screencapture`），设备 1512×982pt / 2x。

## 1 改动文件

| 文件 | 改动 |
|---|---|
| `ui/src/App.svelte` | 删 `transfer` 页签、删占位 `{:else}` 分支与 `.placeholder` 样式（引用计数清零）；`INITIAL_TABS` 改由 `TABS` 推导，消除两份重复清单 |
| `apps/yilan-desktop/src/panel.rs` | 新增 `pub fn show(app, rect, tab)`：记目标 App → 摆到托盘图标下方 → show/focus；页签写进 URL query（`navigate`）而不是 IPC 事件（面板窗口启动即建好，事件会撞前端未挂载）；已在该页则跳过重启 webview |
| `apps/yilan-desktop/src/tray.rs` | 右键菜单四项：截图… / 剪贴板… / 设置… / 退出；`TrayAction::parse` 纯映射 + 2 条单测；截图项复用 `crate::snip::hotkey::start`（未授权时由它开系统设置深链，现状行为不改）；剪贴板项 `panel::show(.., Some("clipboard"))` |
| `ui/src/lib/clipboard/api.ts` | 新增 `quickPasteEnabled()`：只读调用已有 `settings_get`，取 `clipboard.quickPasteEnabled`（不新增后端命令，因此不需要改 `lib.rs`） |
| `ui/src/lib/clipboard/ClipboardPage.svelte` | ⌘1–9 由「只选中」改为「第 N 条直接粘贴」，复用已有 `clipboard_paste` / `pasteItem`（含隐藏面板 → 激活目标 App → 合成 ⌘V → 无辅助功能权限时降级仅复制）；开关 500ms 内存缓存，关闭时直接 `return`（不选中、不提示、不粘贴） |

## 2 截图索引

| 文件 | 内容 |
|---|---|
| [`01-tabs.png`](01-tabs.png) | 面板页签：网络 / 剪贴板 / 额度 / Token / 系统 —— **无「传送」** |
| [`02-tray-menu.png`](02-tray-menu.png) | 托盘右键菜单四项：截图… / 剪贴板… / 设置… / 退出（图标 + 菜单栏指标一并入镜） |
| [`03-quick-paste.png`](03-quick-paste.png) | ⌘2 后 TextEdit 输入框内容 = `二号：BRAVO-222`（列表第 2 条） |
| [`04-quick-paste-off.png`](04-quick-paste-off.png) | `quickPasteEnabled=false` 时按 ⌘1：面板仍开着、剪贴板列表不动、TextEdit 仍为空（无响应） |
| [`05-quick-paste-off-control.png`](05-quick-paste-off-control.png) | 同一状态下的对照：⌘V（不受开关管）成功粘贴出 `三号：CHARLIE-333`，证明上一条「没反应」不是键盘焦点丢了 |
| [`06-tray-clipboard-entry.png`](06-tray-clipboard-entry.png) | 托盘「剪贴板…」→ 面板打开且直接落在剪贴板页（URL query 生效） |

## 3 ⌘1–9 真机验证（剪贴板顺序 → 落到内容）

复制顺序（每条间隔 6.5s，等采集轮询）：`一号：ALPHA-111` → `二号：BRAVO-222` → `三号：CHARLIE-333`。
列表口径 `ORDER BY is_pinned DESC, created_at DESC`，故面板第 1/2/3 条 = `CHARLIE / BRAVO / ALPHA`（sqlite 实测，见下）。

| 按键 | 期望（第 N 条） | 实际落到 TextEdit | 证据 |
|---|---|---|---|
| ⌘2 | `二号：BRAVO-222` | `二号：BRAVO-222` | `03-quick-paste.png` + AppleScript 读取正文 |
| ⌘3 | `一号：ALPHA-111` | `一号：ALPHA-111` | AppleScript 读取正文（截图未落在激活态，见 §5 未验证第 2 条） |

```
sqlite> select preview from clipboard_items order by is_pinned desc, created_at desc limit 3;
三号：CHARLIE-333
二号：BRAVO-222
一号：ALPHA-111
```

粘贴后剪贴板变成被粘贴条目的内容，但主程序会把它标记为「内部写入」不再采集（日志 `yilan: clipboard 忽略采集（internal）`），所以列表顺序不会因粘贴而漂移。

## 4 关键命令与 exit code

| 命令 | exit | 说明 |
|---|---|---|
| `cargo ck` | 0 | 改动后全仓类型检查通过（`/tmp/m10-ck-final.log`） |
| `cargo t -p yilan-desktop --lib tray::` | 0 | `2 passed`（新增两条菜单映射单测） |
| `cd ui && pnpm check` | 0 | `svelte-check found 0 errors and 0 warnings` |
| `rustfmt --check apps/yilan-desktop/src/{tray,panel}.rs` | 0 | 只格式化了本任务两个文件，未跑全仓 fmt（避免动别人在改的文件） |
| `pnpm --dir ui build` | 0 | 真机用的前端产物 |
| `cargo build -p yilan-desktop` | 0 | 真机用的 debug 二进制 |

改动前基线：`cargo t` exit 0，**686 passed**；改动后（`/tmp/m10-t3-tests.log`）**688 passed** = +2（本次新增的托盘菜单映射单测）。

## 5 未验证 / 已知限制

1. **全量 `cargo t` 当前红**：与本任务无关，是并行的 M11 OCR 任务未收尾 —— `crates/yilan-core/src/ocr/tests.rs` 的 6 条 `ocr::tests::*` 失败（另有一轮 `crates/yilan-platform/src/ocr/mod.rs:19 mod tests;` 缺文件）。本任务改动落盘时（21:50 之前的 `/tmp/m10-t3-tests.log`）全仓 688 passed 全绿；当前红需要 OCR 任务收尾后再跑一次全量确认。
2. **⌘3 没有干净截图**：内容已用 `osascript get text of document 1` 读到 `一号：ALPHA-111`，但当时截到的那张图里 TextEdit 窗口未处于激活态（截图为空），故只用文字证据；⌘2 有截图。
3. **托盘右键菜单偶发不弹**：同一 debug 实例「左键开合面板」稳定可用，但重启实例后多次右键（坐标点位与尺寸均已按 AX 实测校正）不再弹出；期间本机还有其它任务在起停同一 app、抢同一套托盘项，未定位是本机并发干扰还是 macOS 菜单行为。菜单内容本身由 `02-tray-menu.png` 证明，菜单项点击由 `06-tray-clipboard-entry.png` 证明（两次端到端成功）。
4. **托盘「截图…」项未做端到端点击验证**：它会拉起全屏覆盖层，而覆盖层正被并行任务（10.2/10.3）改动，避免互相干扰。它调用的是 ⌃⇧S 同一条 `snip::hotkey::start`，该入口在 M6 已验。
5. **⌘1–9 只在面板「剪贴板」页挂载时生效**：快捷键监听在 `ClipboardPage`（该页 `svelte:window`），面板切到其它页时按 ⌘N 不响应；任务书要求的是「剪贴板页聚焦时」，未扩到跨页。
6. **多屏未验**：本机单屏，`panel::show` 的托盘矩形换算（物理/逻辑）只在单屏 2x 下验过。

## 6 真机操作路径（可复现）

```bash
pnpm --dir ui build && cargo build -p yilan-desktop
./target/debug/yilan-desktop            # 面板默认隐藏，左键点托盘图标开合
# 托盘右键 → 剪贴板…  → 面板落在剪贴板页
# 列表内 ⌘1–9 → 直接粘贴第 N 条到唤起前的目标 App
```

采集轮询在空闲时最长约 5s 才落一条，做手工验收时两次复制之间留 ≥6s，否则列表顺序会和预期对不上。
