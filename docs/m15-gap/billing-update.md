# M15 gap · billing-update 交接（gap-billing-update）

> 任务来源：lead 派发，第四批「未实现项对齐」。timeline tree=tree-d32856759ad7c3c6；tasks=gap-billing-update。
> 仓库 /Users/bsfeng/IdeaProjects/look，基线 HEAD aad5ee2（工作区有其他子 agent 在途改动，不回退、不整文件重写）。
> 开工：2026-12-17。不 commit/push，不碰 /Applications/一览.app 与真实 HOME。

## 任务契约（三项）

1. `app_quit` 未注册：`ui/src/lib/settings/api.ts:218-226` 调 `invoke("app_quit")`，`apps/yilan-desktop/src/lib.rs` generate_handler 没有它，失败后只关设置窗不退出应用。要求新增并注册 `app_quit`。
2. 「检查更新」假成功：无更新源/签名更新通道；不得伪造。改成诚实只读形态，移除假检查动作与「自动安装」假开关，不再写 `update.lastCheckAt`；键保留（契约冻结）并在 docs/16（M15 追加）注明未接；清不再用的包装；catalog/search 保持一致并更新计数。
3. `billing.enabled.<instance>` 双源漂移：以 SQLite/ProviderRow（`providerRows()`/`billing_snapshot`）为唯一真源，去掉设置页对 `settings.billing.enabled` 的读写/双写；确认禁用后 `BillingState` 不再刷新该实例；`billing.instances` 仅报告。

## 已确认事实（开工复核）

- `apps/yilan-desktop/src/lib.rs` generate_handler 原无 `app_quit`；`ui/src/lib/settings/api.ts:228-237` 的 `quitApp()` 失败 catch 只 `getCurrentWindow().close()`。
- `SettingsWindow.svelte:262-265` 原 `checkUpdate()` 只 `patch({ update: { lastCheckAt: Date.now() } })` 并恒返回「已是最新」；`AboutPage.svelte:57-69` 有检查更新按钮 + 自动安装 Switch；全仓 grep 无更新命令/更新源（`update.autoInstall`/`lastCheckAt` 只出现在 settings 类型/默认值/core）。
- `SettingsWindow.svelte:235-238` 原 `toggleInstance` 先 `billingSetEnabled` 再 `patch({ billing: { enabled } })` 双写；`BillingPage.svelte:31,36-37` 读 `settings.billing.enabled` 决定启用计数与开关；后端真源 `billing/instances.rs:27-34` 写 SQLite `billing_instance.enabled`。
- `billing/view.rs:19-25` `InstanceView` 已含 `enabled`；但 `ui/src/lib/settings/api.ts` 的 `providerRows()` 之前没映射它（`types.ts` 的 `ProviderRow` 无 enabled，types.ts 不在本任务 write scope）。
- 禁用行为证据：`apps/yilan-desktop/src/billing/mod.rs:343` `if !record.enabled || running.contains(&record.instance_id) { continue; }`，即禁用实例不发起刷新。
- 真源写入：`apps/yilan-desktop/src/billing/instances.rs:27-34` `set_enabled` 调 `store.set_instance_enabled`；`billing/commands.rs:28-35` `billing_set_enabled` 返回最新 `BillingSnapshot`。

## Write scope（仅这些文件）

- `apps/yilan-desktop/src/lib.rs`（仅 app_quit 命令与注册）
- `ui/src/lib/settings/SettingsWindow.svelte`
- `ui/src/lib/settings/pages/AboutPage.svelte`
- `ui/src/lib/settings/pages/BillingPage.svelte`
- `ui/src/lib/billing/**`（仅必要；本次未改）
- `ui/src/lib/settings/api.ts`（仅 update/billing/app_quit 相关）
- `ui/src/lib/settings/catalog.ts`、`ui/src/lib/settings/search.test.ts`（仅必要计数/条目）
- `docs/16-M8契约.md`（仅追加 M15 说明，不动别人已写段落）
- `docs/m15-gap/billing-update.md`（本文件）

## 实现决定

1. `app_quit`：`lib.rs` 末尾新增 `#[tauri::command] pub fn app_quit(app: tauri::AppHandle) { app.exit(0); }`，在 generate_handler 末尾（system_info::system_disk_smart 之后）注册 `app_quit`。
2. 更新：`AboutPage.svelte` 更新卡片改为只读一行「检查更新 / 未接入」+ hint「当前构建未接入更新源，请手动安装新版本」；删除检查按钮、自动安装 Switch、`updateState`/`lastCheck`/`check()`；`SettingsWindow.svelte` 删除 `checkUpdate` 与 `onCheckUpdate` 传参；`AboutPage` 不再需要 `patch` prop。`update.autoInstall` / `update.lastCheckAt` 键保留在 core/types/defaults（契约冻结），但 UI 不读不写。
3. catalog：`["about", "检查更新 / 自动安装"]` → `["about", "检查更新（未接入更新源）"]`（不指向已删除的假动作，搜索仍能命中诚实说明）。
4. 额度启用位：`api.ts` 新增 `ProviderRowState extends ProviderRow { enabled: boolean }`；`providerRows()` 从 `billing_snapshot` 的 `InstanceView.enabled` 映射（`row.enabled ?? true`）。mock 预览路径在 api.ts 内做兼容包装：从 mock settings 的 `billing.enabled` 生成 `enabled` 展示，`billingSetEnabled` mock 分支仍写 mock 内存后重新包装（mock.ts 不在 write scope，未改；仅 DEV 内存 mock 保留假运行态）。`SettingsWindow.toggleInstance` 只调 `billingSetEnabled` 不再 patch settings；`BillingPage` 改从 `providerRows` 的 `enabled` 读，不再读 `settings.billing.enabled`；`types.ts`/`defaults.ts` 未改（scope 外），键与默认值保留。
5. 后端未改（除 app_quit）：`billing/mod.rs:343` 已按 `record.enabled` 跳过刷新，`billing_snapshot` 已返回 `enabled`；不改 `tray.rs`/`panel.rs`/`App.svelte` 等他人文件。

## 改动清单（随进度更新）

- [x] docs/m15-gap/billing-update.md（本文件，开工先落盘）
- [x] apps/yilan-desktop/src/lib.rs：app_quit + 注册（独立内联模块 `app_commands`，避免 `#[tauri::command]` 在 crate 根宏重导出冲突；注册 `app_commands::app_quit`）
- [x] 更新 fake 清理（AboutPage/SettingsWindow/catalog/search.test）
- [x] billing 单真源（api.ts/SettingsWindow/BillingPage）
- [x] docs/16-M8契约.md 追加 M15 说明（追加在文末，401 行起；未动已有段落）
- [x] 验证证据（见下）

## 最终改动落点

- `apps/yilan-desktop/src/lib.rs:150`：generate_handler 注册 `app_commands::app_quit`；`:191-197` 内联模块 `app_commands`：`#[tauri::command] pub fn app_quit(app: tauri::AppHandle) { app.exit(0); }`（放 crate 根会报 E0255 宏重复，已在模块内）。
- `ui/src/lib/settings/pages/AboutPage.svelte:40-42`：更新卡片只剩只读行「检查更新」+「未接入」+ hint「当前构建未接入更新源，请手动安装新版本」；删除 Switch/检查按钮/onCheckUpdate/patch prop。
- `ui/src/lib/settings/SettingsWindow.svelte:235-237`：`toggleInstance` 仅 `providers = await billingSetEnabled(id, enabled)`，不再 patch settings；删除 `checkUpdate` 与 `onCheckUpdate`；AboutPage 不再传 `patch`。
- `ui/src/lib/settings/catalog.ts:150`：`["about", "检查更新（未接入更新源）"]`（条目重命名，ITEMS 仍 88 条，search.test 计数未变）。
- `ui/src/lib/settings/search.test.ts`：新增 1 条测试「关于页更新项诚实标注未接入更新源，不再出现自动安装」。
- `ui/src/lib/settings/api.ts:158-232`：新增 `ProviderRowState extends ProviderRow { enabled }`；`providerRows()` 从 `billing_snapshot` 的 `row.enabled` 映射；`billingSetEnabled/SaveCredential/ClearCredential` 返回 `ProviderRowState[]`；mock 预览启用位改用 api.ts 内 `mockProviderEnabled` Map（不再读 settings.billing.enabled）。
- `ui/src/lib/settings/pages/BillingPage.svelte:37-39,58`：启用计数与开关改读 `providers[].enabled`，不再读 `settings.billing.enabled`。
- `docs/16-M8契约.md:402`：追加「M15 gap 修正（2026-12-17）：更新检查诚实态与额度启用位单真源」，写明两对键保留但未接/不再作为真源，`billing.instances` 仅报告，app_quit 已注册。

## 验证证据

- `cargo ck`（仓库根）：**exit 0**，`Finished dev profile ... in 9.58s`（0 error）。
- `cargo test -p yilan-desktop billing`：**exit 0**，`test result: ok. 17 passed; 0 failed; 2 ignored; ... 101 filtered out`（2 ignored = 需联网/真实凭据的既有测试）；main.rs 0 tests。
- `pnpm check`（ui/）：**exit 0**，`svelte-check found 0 errors and 0 warnings`。
- `pnpm test`（ui/）：**exit 0**，`tests 109 / pass 109 / fail 0`（含新增 1 条；ITEMS 仍 88 条）；此前一次 106 pass 是其他 agent 尚未加完测试时的中间态。
- 禁用行为复核（未改后端）：`apps/yilan-desktop/src/billing/mod.rs:343` `if !record.enabled || running.contains(&record.instance_id) { continue; }`；启用位写入 `billing/instances.rs:27-34` → `store.set_instance_enabled`；快照字段 `billing/view.rs:24` `pub enabled: bool`；命令 `billing/commands.rs:28-35` 返回最新 `BillingSnapshot`。
- 残留检索：`grep -rn 'billing.enabled' ui/src --include='*.ts' --include='*.svelte' | grep -v mock.ts` 只剩 api.ts/types.ts/BillingPage.svelte 的说明性注释（无读写）；AboutPage/SettingsWindow 无 `update.autoInstall`/`lastCheckAt` 读取（catalog 仅诚实文案）。

## 未完成 / 风险 / 需决策

- `ui/src/lib/settings/mock.ts` 不在 write scope：它内部仍保留旧 `billing.enabled` 假镜像（`mock.ts:25,157`）及旧 `billingSetEnabled`；真实 UI 已不读它，当前 mock 预览改用 api.ts 的 `mockProviderEnabled` Map（初始全 true、刷新不持久；不再从 mock settings 取初值）。若要求连 mock 也彻底删镜像，需放开 mock.ts 或在后续清理。
- `withMock` 在真实命令异常时仍回落 mock（docs/26 §2.1 已登记的既有风险，如 billing_snapshot 失败会显示 mock 数据）；非本轮范围，未改。
- `update.autoInstall` / `update.lastCheckAt` 键仍在 core/types/defaults（契约冻结、默认与归一化不变），但无消费方；旧 settings.json 中残留的 `lastCheckAt` 原样保留、UI 不展示。若未来接入更新源，可复用这两键。
- `billing.instances` 未消费键仅报告（实例真源 SQLite `billing_instance`），未接。`types.ts` / `defaults.ts` 未改（scope 外）。
- 未启动真实 Tauri app 做点击验收、未跑全量 `cargo t`/`cargo lint`/`pnpm build`（按任务纪律）；`app_quit` 为编译验证，实际退出由 Tauri 事件循环标准行为保证。
- `pnpm check` 首轮曾因其他 agent 在途修改（`settings/defaults.ts`、`ClipboardPage.svelte` 的 7 个 TS 错误）失败；随后对方修好后复跑 0 error 0 warning。该失败与本任务改动无关。
