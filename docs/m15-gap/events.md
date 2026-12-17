# gap-events：snipCaptured / clipboardAction / panelToggle 事件源接线

> tree=tree-d32856759ad7c3c6 · tasks=gap-events · 基线 HEAD aad5ee2（工作区含第四批并行在途改动，不回退、不整文件重写）
> 状态：实现 + 定向单测完成，待 lead 验收（未 commit / 未 push）

## 1 任务契约

- 为契约宣称的 8 类通知事件中此前只有设置行、无投递调用的 3 类补真实事件源：`snipCaptured`（截图完成）、`clipboardAction`（剪贴板动作）、`panelToggle`（面板展开收起）。`transferFinished` 随 M7 取消，不作。
- 在 `notify/deliver.rs` 暴露复用入口 `deliver_event(app, event, throttle_key, title, body)`，内部复用 `deliver_keyed`（偏好合并 / 计划 / 节流 / 投递），不复制逻辑；预览 `deliver_preview` 未动。
- 三类事件默认 `enabled=false` 不改；默认不产生任何通知 / 声音 / 触觉。开启后 `notify.<event>.{enabled,sound,presentation,haptic}` 四列经 gap-notify 的 `delivery_plan` 真实生效。

## 2 已确认现状（开工审计）

- `apps/yilan-desktop/src/notify/deliver.rs:269`（改前）`deliver_keyed` 为私有：SettingsStore → resolved → enabled 门控 → plan_for（仅需系统通知才查权限）→ Notifier 节流 → execute_plan；`deliver_preview` 不写偏好、不记账。
- 改前全仓 grep `PanelToggle|SnipCaptured|ClipboardAction`（apps/yilan-desktop/src）只命中 deliver.rs 的节流单测，无任何投递调用。
- `crates/yilan-core/src/settings2/notify/mod.rs:91-109` `default_config`：三类 `enabled=false`；其中 snip / clipboard 默认 `haptic=standard`。`:79-88` 三者 `posts_system_notification()==false`，只走应用内音效 / 触觉，不弹系统横幅（未授权也不会触发授权框）。
- 节流（core `mod.rs:119-122`）：SnipCaptured 60/h、ClipboardAction 60/h、PanelToggle 120/h，min_interval 均为 0；本节流键格式 `事件:子键`，不同事件 / 不同动作点各自记账。
- 截图落盘出口（gap-snip 已统一到 `export::save_selection_output`）：`snip_commit → commands.rs::commit_blocking`（主路径）、`snip_scroll_capture`（滚动）、`snip_capture_region → SnipState::capture_region`、`snip/hotkey.rs::capture_full_screen`（全屏）、`snip/history_commands.rs::snip_history_commit`（历史重开提交）、`snip_upload` 选区。
- 剪贴板动作：`clipboard_paste`（:350）与 `clipboard_snippet_paste`（:855）返回 `ClipPasteResult{outcome: Pasted|CopiedOnly|Failed}`；采集入库不调用，不会每次采集弹。
- 面板 show 入口都在 `panel.rs`（`show` :89 托盘 / `show_from_hotkey` :120 热键）；hide 散在 `lib.rs:182`（Focused(false) 失焦隐藏）、`tray.rs:129`、`clipboard/hotkey.rs:165`、`clipboard/paste.rs:68` 以及前端 `getCurrentWindow().hide()`（ui/src/lib/clipboard/api.ts:281 等）。`lib.rs` 不在本任务 write scope。

## 3 语义与投递点（最终）

- 复用入口：`notify/deliver.rs:255` `event_throttle_key(event, part)`；`:264` `deliver_event` 拼 `事件:子键` 后直接调 `deliver_keyed`，未复制任何偏好 / 计划 / 节流逻辑。`notify/mod.rs` 无改动（调用方直接走 `crate::notify::deliver::deliver_event`）。
- `snipCaptured`：仅在保存成功后投递，失败（`?` 早退）不调用。title「截图完成」，body「已保存 <文件名>」（无文件名回落「截图」），节流子键 `done`。
  - `snip/commands.rs:493` `commit_blocking` 成功路径（`snip_commit`）；`:212` `snip_capture_region` 成功路径；`:265` `snip_scroll_capture` 成功路径；助手 `:505` `snip_captured_notice` / `:515` `notify_snip_captured`。
  - `snip/hotkey.rs:429` 全屏热键保存成功；`snip/history_commands.rs:412` 历史重开提交成功（均调同一助手，按 task「若走别的函数也一并接」）。
  - `snip_upload` 选区未额外投递（上传是另一动作，非截图完成；避免语义混淆）。
- `clipboardAction`：在 `clipboard_paste`（`clipboard/commands.rs:358`）与 `clipboard_snippet_paste`（`:879`）返回后投递；`clipboard_action_notice`（`:884`）对 `Failed` 返回 None 不投递，成功时 title「剪贴板动作」、body 取现有中文成功消息（已粘贴 / 已粘贴为纯文本 / 已复制 等）。节流子键 `paste`（两类动作合计 60/h）。
- `panelToggle`：`panel.rs:158` `toggle_copy` 做可见性切换决策；`:170` `notify_visibility` 用进程内 `PANEL_VISIBLE` 原子态去重（重复 show / blur 重入不重复投递），投递 title「面板展开」/「面板收起」，body「已展开面板」/「已收起面板」，节流子键 `show` / `hide`。
  - show：`panel.rs:130`（`show` 成功）/ `:143`（`show_from_hotkey` 成功）。
  - hide：新增 `panel.rs:148` `pub fn hide(app)`，替换 `clipboard/hotkey.rs:165`、`tray.rs:129`、`clipboard/paste.rs:67` 的直接 `window.hide()`；`panel.rs:62-68` 在 `create` 给面板窗口注册 `on_window_event`，`Focused(false)` 时同步投递——覆盖 `lib.rs:182` 的失焦隐藏与前端 `getCurrentWindow().hide()`（lib.rs / ui 不在 write scope，未改）。显式 hide 与失焦事件同时到来时由原子态去重。
- 默认值未改：`crates/yilan-core/src/settings2/notify/mod.rs` 未动；`deliver.rs` 新增单测锁住三类默认 `enabled=false` 且 `delivery_plan(&resolved, true).is_empty()`。

## 4 改动文件

| 文件 | 改动 |
|---|---|
| `apps/yilan-desktop/src/notify/deliver.rs` | 新增 `event_throttle_key` / `deliver_event`（`:255`,`:264`）；新增 3 条单测（默认关闭、开启后四列进计划、节流键按事件/子键隔离） |
| `apps/yilan-desktop/src/snip/commands.rs` | 新增 `snip_captured_notice` / `notify_snip_captured`；在 `snip_capture_region`、`snip_scroll_capture`、`commit_blocking` 成功路径投递；+1 单测（文案 / 文件名回落） |
| `apps/yilan-desktop/src/snip/hotkey.rs` | 全屏热键保存成功路径调 `notify_snip_captured`（:429，仅投递点） |
| `apps/yilan-desktop/src/snip/history_commands.rs` | 历史重开提交成功路径调 `notify_snip_captured`（:412，仅投递点） |
| `apps/yilan-desktop/src/clipboard/commands.rs` | `clipboard_paste` / `clipboard_snippet_paste` 成功后调 `deliver_clipboard_action`（:358,:879）；新增 `clipboard_action_notice` / `deliver_clipboard_action`；+1 单测（Failed 不投递） |
| `apps/yilan-desktop/src/panel.rs` | 新增 `PANEL_VISIBLE` 原子态、`Focused(false)` 窗口事件监听、`hide`、`toggle_copy`、`notify_visibility`；`show` / `show_from_hotkey` 成功后投递；+1 单测（仅真实切换映射文案）；gap-panel 几何逻辑保持原样 |
| `apps/yilan-desktop/src/clipboard/hotkey.rs` / `tray.rs` / `clipboard/paste.rs` | 仅隐藏动作改走 `crate::panel::hide(app)`（:165 / :129 / :67），使外部 hide 路径统一投递；无其它改动 |
| `docs/16-M8契约.md` | §5 事件表 3 行事件源状态 + 表下 M15 接线说明（其余段落未动） |
| `docs/m15-gap/events.md` | 本交接文档 |

未改：`notify/mod.rs`、`notify/sounds.rs`、`ui/**`、`settings/**`、`lib.rs`、`token/**`、`snip/export.rs`、core 默认值；`deliver_preview` 未动。

## 5 证据（命令 + exit code）

```
$ (cargo ck > /tmp/gap-events-ck2.log 2>&1); echo exit=$?
exit=0  # Checking yilan-desktop ... Finished `dev` profile [unoptimized + debuginfo] target(s) in 2.07s
$ cargo test -p yilan-desktop notify
test result: ok. 16 passed; 0 failed; 0 ignored; 0 measured; 114 filtered out
$ cargo test -p yilan-desktop panel::tests
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 126 filtered out
$ cargo test -p yilan-desktop snip::commands::tests
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 129 filtered out
$ cargo test -p yilan-desktop clipboard::commands::tests
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 129 filtered out
$ rustfmt --edition 2021 --check <9 个改动 rust 文件>
exit=0
```

新增单测名：`notify::deliver::tests::{new_event_sources_are_off_by_default, enabled_event_source_consumes_all_four_columns, event_source_throttle_keys_are_scoped_and_independent}`；`panel::tests::toggle_copy_maps_only_real_visibility_changes`；`snip::commands::tests::snip_captured_notice_uses_file_name_and_falls_back`；`clipboard::commands::tests::clipboard_action_notice_skips_failed_and_uses_success_message`。

## 6 未完成 / 未验证 / 风险

- **真机未验**：面板 `show` / `hide` 的真实 Tauri 窗口行为、`WindowEvent::Focused(false)` 在 `lib.rs` 失焦隐藏与前端 `getCurrentWindow().hide()` 两条路径上是否必达，未在真机验证（不抢用户界面）；仅编译 + 纯函数单测。若某平台 hide 不触发 Focused(false)，外部显式路径（托盘 / 热键 / 粘贴后）已直接走 `panel::hide` 投递，仍覆盖；仅 lib.rs 失焦 / 前端 hide 依赖该事件（lib.rs / ui 不在 scope）。
- **真机听感 / 触觉未验**：三类默认关，开启后 `SnipCaptured` / `ClipboardAction` / `PanelToggle` 实际出声（含 custom 音效回落）与触觉需真机验证；单测只证明配置→计划与节流键。
- `deliver_event` 采用 `事件:子键` 键（与既有 deliver / deliver_alert 的键格式一致），新事件不占旧事件额度；`PanelToggle` show/hide 各自 120/h 槽（同一事件两子键分开计数），实际通过原子去重后每条切换最多 1 次。
- 未跑全量 `cargo t` / `cargo lint` / `pnpm build`（纪律）；未 commit / push。
