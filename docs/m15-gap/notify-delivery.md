# gap-notify · 通知投递消费 presentation / sound / haptic 与 inAppVolume

> 子 agent：gap-notify · 2026-12-17 · 基线 HEAD aad5ee2（工作区含第四批在途改动，不回退、不整文件重写）
> 状态：完成（实现 + 单测 + 定向验证）；真机出声 / 触觉 / 系统通知观感未验。

## 1 任务与 write scope

- 范围：`apps/yilan-desktop/src/notify/**`（deliver.rs / sounds.rs）、`crates/yilan-core/src/settings2/notify/**`（纯逻辑计划 + 单测）、`crates/yilan-platform/src/**`（触觉反馈）、`ui/src/lib/settings/pages/NotificationsPage.svelte`（试听文案）、`docs/m15-gap/notify-delivery.md`。
- 不做：commit / push / 改 git 历史；不碰 `/Applications/一览.app`、真实 HOME；不跑全量 cargo t / cargo lint / pnpm build。实际未新增任何依赖 / Cargo feature。

## 2 已确认现状（开工审计，已复核）

- `apps/yilan-desktop/src/notify/deliver.rs:157-164`（旧）`resolved()` 只取 `(enabled, presentation)`，sound / haptic 未消费；`:220-236` 仅 enabled 且 presentation != none 时 post 系统通知，不区分四种方式、不播声音、不触觉。
- 真实类型：`crates/yilan-core/src/settings2/notify/mod.rs:18` `SOUNDS = ["builtin", "custom"]`；UI `ui/src/lib/settings/events.ts:62-65` 同样只有 内建 / 自定义 两项。**不存在「自定义文件 id」存储键**：`EventConfig.sound` 是二值枚举，合并层 `resolved()`（mod.rs:264-267）只产出 `builtin` / `custom`。
- `presentation ∈ banner|bannerSound|sound|none`（mod.rs:19）；`haptic ∈ off|standard`（mod.rs:20）；`notify.inAppVolume` 0–1（mod.rs:224，默认 1.0）此前只在 `sounds.rs:151` 的 `notify_sound_preview` 使用。
- `notify_preview`（settings/commands.rs:327）→ `deliver::deliver_preview`；UI 音量行「试听」→ `onPreview("billingAlert")` → `notifyPreview(event)` → invoke(`notify_preview`)。
- 系统内建音文件存在：`/System/Library/Sounds/Tink.aiff`（162516 字节）；`afplay -v 0.00` 播该文件 exit 0（静音验证解码）。

## 3 契约 / 语义（本轮确定）

- 纯计划：`yilan_core::settings2::notify::{delivery_plan, DeliveryPlan, SoundKind}`（`crates/yilan-core/src/settings2/notify/delivery.rs:12-57`）。输入 = `ResolvedEventConfig`（enabled / sound / presentation / haptic / system_notification，已做默认回落）+ 系统通知是否已授权。
  - `enabled=false` → 三通道全关（空计划）。
  - `presentation=banner` → 仅系统通知（且事件支持 `postsSystemNotification` + 已授权）；`bannerSound` → 系统通知 + 音效；`sound` → 仅音效；`none` → 不发通知、不播声音（若 haptic=standard 仍触觉）。
  - 音效来源：`sound=custom` → `SoundKind::Custom`，否则 `Builtin`；`haptic=standard` → 触觉。
  - 未授权只关系统通知；声音与触觉照常（sound 类 / bannerSound 在未授权时仍发声）。
- 实际执行（`apps/yilan-desktop/src/notify/deliver.rs:162-305`）：`plan_for()` 只在计划需要系统通知时才查询权限（仅声音配置不弹授权框）；`execute_plan()` 按计划执行：
  - 系统通知：仍走现有 `app.notification()` tauri 插件 `post`。
  - 音效：`sounds::play_event_sound(kind, volume)`（sounds.rs:145）；`volume = notify.inAppVolume`；`/usr/bin/afplay -v <volume>` 非阻塞 spawn，后台线程 `wait()` 回收子进程（sounds.rs:166-179）；失败只 eprintln，不 panic。
  - 内建音：`/System/Library/Sounds/Tink.aiff`（sounds.rs:114,118）；文件缺失返回 Err 只记日志。
  - 自定义音：取音效库 `<config_dir>/yilan/sounds` 里**排序后的第一个自定义音频文件**（sounds.rs:135 `first_custom_file`）；库不存在 / 为空 / 读失败 → 回落内建音并记日志（sounds.rs:154-162）。
  - 触觉：`yilan_platform::feedback::haptic_standard()`（`crates/yilan-platform/src/feedback.rs:7`），macOS `NSHapticFeedbackManager.defaultPerformer performFeedbackPattern:Generic performanceTime:Default`，objc2 动态消息，经 `app.run_on_main_thread` 派发；非 macOS / 类缺失返回 false 只记日志。
- 预览 `deliver_preview`（deliver.rs:216）：读取该事件合并后的配置并沿用同一 `plan_for` / `execute_plan`；**不写偏好、不记账**（契约 §7；节流只在 `deliver_keyed` 里）。返回值从「系统通知是否发出」改为「是否有任一通道成功执行」：如未授权 + bannerSound → 播声音并返回 true；未授权 + 纯 banner / presentation=none / enabled=false → 返回 false。未授权且 presentation=sound 时不调用 `permitted()`，不触发系统授权框。
- `deliver_keyed`（deliver.rs:269）：先按计划判空（三通道全空直接 false，不占节流额度），再走原节流，再执行计划；`deliver()` 返回值 = 有任一通道成功的事件条数。
- 默认配置行为变化（契约首次真正生效）：默认事件 presentation=bannerSound / sound=builtin / haptic=off（截图/剪贴板默认 haptic=standard 但默认 enabled=false）；已授权时过去「仅系统横幅」，现在「系统横幅 + 内建音 Tink」（音量 = inAppVolume 默认 1.0）；未授权时过去什么都不做，现在 bannerSound / sound 仍出声（enabled=true 的额度提醒等）。默认值本身未改。
- 预览按钮仍固定预览 `billingAlert`（NotificationsPage.svelte:97）；按该事件当前配置发声。

## 4 改动文件清单

| 文件 | 改动 |
|---|---|
| `crates/yilan-core/src/settings2/notify/delivery.rs`（新） | `SoundKind` / `DeliveryPlan`（含 `is_empty`）/ `delivery_plan()` |
| `crates/yilan-core/src/settings2/notify/mod.rs` | `mod delivery;` + `pub use delivery::{delivery_plan, DeliveryPlan, SoundKind};` |
| `crates/yilan-core/src/settings2/notify/tests.rs` | +5 单测：四种 presentation、enabled=false、未授权只关系统通知、sound/haptic 字段选择与异常 sound 回落、非系统通知事件不发横幅 |
| `crates/yilan-platform/src/feedback.rs`（新） | `haptic_standard()`：macOS NSHapticFeedbackManager（objc2 动态 msg_send），其它平台 false |
| `crates/yilan-platform/src/lib.rs` | +`pub mod feedback;` |
| `apps/yilan-desktop/src/notify/sounds.rs` | +`play_builtin` / `first_custom_file` / `play_event_sound`；`play_file` 改 spawn+后台 wait 且 `pub(crate)`；`preview_in` 行为不变；+1 单测（自定义文件选择 / 空库 / 缺目录） |
| `apps/yilan-desktop/src/notify/deliver.rs` | 消费完整 `ResolvedEventConfig` + `in_app_volume`；新增 `plan_for` / `execute_plan`；`deliver_preview` 与 `deliver_keyed` 共用计划；触觉走主线程 |
| `ui/src/lib/settings/pages/NotificationsPage.svelte` | 仅文案：音量行 hint 说明试听按事件配置、未授权仍可试听；页尾补充声音 / 方式 / 触觉生效与自定义音效回落说明 |

## 5 证据（均为本次改动后实跑）

- `cargo ck` → exit 0（`Finished dev profile`；日志 `/tmp/gap-notify-ck.log`）。
- `cargo test -p yilan-core notify` → exit 0，`test result: ok. 24 passed; 0 failed; 0 ignored; 619 filtered out`；含新增 5 条 `settings2::notify::tests::{delivery_plan_covers_four_presentations, disabled_event_has_empty_plan_even_when_authorized_and_haptic_on, unauthorized_drops_only_system_notification, sound_choice_and_haptic_follow_fields, non_system_event_never_posts_banner}` 全 ok。
- `cargo test -p yilan-desktop notify` → exit 0，`test result: ok. 13 passed; 0 failed; 0 ignored; 104 filtered out`（含 `notify::sounds::tests::first_custom_file_picks_sorted_first_or_none_when_empty ... ok`）；日志 `/tmp/gap-notify-desktop-test.log`。
- `cd ui && pnpm check` → exit 0，`svelte-check found 0 errors and 0 warnings`；`cd ui && pnpm test` → exit 0，`tests 100 / pass 100 / fail 0`。
- `/usr/bin/afplay -v 0.00 /System/Library/Sounds/Tink.aiff` → exit 0（仅证内建音文件可被 afplay 解码，未出声）。
- rustfmt：`rustfmt --edition 2021` 作用于上述新/改 Rust 文件 → exit 0；`rustfmt --check` 对两个仅加一行导出的 mod.rs / lib.rs → exit 0。

## 6 未完成 / 未验证 / 风险

- **未验（真机观感）**：实际听到 Tink / 自定义音、音量随 inAppVolume 变化、macOS 触觉反馈（需 Force Touch 触控板）、系统通知实际弹出（Tauri + 真实授权）；仅验证了编译、纯计划单测、afplay 解码与文件选择逻辑。
- `sound` 的实际取值只有 `builtin | custom`，没有「自定义文件 id」键：`custom` 取音效库排序后的第一个自定义文件（库空则内建并记日志）。若产品期望在若干自定义音效里挑选，需要新增存储键（契约变更，本轮未做，请 leader 决策）。
- `haptic_standard()` 用 objc2 运行时动态消息调用 AppKit（未加 objc2-app-kit 的 `NSHapticFeedback` feature，避免改 Cargo.toml 越界）：已通过 `cargo ck`，但未在真机触发确认选择器签名 / 线程行为。
- 预览的 UI 调用方 `SettingsWindow.svelte` 对 `notifyPreview` 的布尔返回值/异常仍静默吞掉（仅 `.then(() => {})`，不在本轮 write scope）；纯 banner 未授权等「无可执行通道」的预览在 UI 上没有错误提示。
- events.ts 的 SOUND_OPTIONS 仍只写「内建 / 自定义」，未标明「自定义=库内首个文件」；已在 NotificationsPage 页尾文案说明，未改 events.ts（不在 scope）。
- 未跑全量 cargo t / cargo lint / pnpm build（纪律要求）；未 commit。
