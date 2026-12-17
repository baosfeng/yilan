# gap-syscmd · 音效库与目录选择命令补齐

> 子 agent：gap-syscmd · 2026-12-17 · 基线 HEAD aad5ee2（工作区干净）
> 任务来源：lead 派发「未实现项对齐」第四批：settings_pick_directory 与 notify_sound_list / _upload / _delete 补齐真实后端，设置页真实可用、失败不静默伪装成功；顺带接上剪贴板导出目录选择。

## 1 任务与 write scope

- 范围：`apps/yilan-desktop/src/notify/**`、`apps/yilan-desktop/src/settings/**`、`apps/yilan-desktop/src/lib.rs`（仅命令注册行）、`apps/yilan-desktop/src/clipboard/**`（仅导出目录，如需）、`crates/yilan-core` 新建音效纯逻辑模块 + lib.rs 声明、`crates/yilan-platform` 原生对话框（如需）、`ui/src/lib/settings/{api.ts,SettingsWindow.svelte,pages/NotificationsPage.svelte,types.ts}`、`ui/src/lib/clipboard/**`（仅导出目录选择）、`docs/m15-gap/syscmd.md`。
- 不做：commit / push / 改 git 历史；不碰 `/Applications/一览.app`、真实 HOME；不跑全量 cargo t / cargo lint / pnpm build；不改 GeneralPage / SystemPage / TokenPage / CapturePage / token_api.ts。

## 2 已确认现状（开工复核）

- `ui/src/lib/settings/api.ts:235-263`：notifySoundList/Upload/Delete/pickDirectory 走 `withMock`，非 mock 的 invoke 失败会 console.warn 后回落 mock 数据。
- Rust 侧开工前 grep 无 `notify_sound_*` / `settings_pick_directory` 实现；`notify_preview` 只解析 `NotificationEvent`，自定义音效 id 传入解析为 None 返回 false。
- 设置页 `NotificationsPage.svelte` 用隐藏 `<input type=file>` 只传 `file.name`；真实 Tauri 下拿不到文件路径，无法复制后端文件。
- `clipboard_export(target_dir: Option<String>)` 已有命令层支持（`apps/yilan-desktop/src/clipboard/commands.rs:441`），UI 未传目录，固定 `~/Downloads/yilan-clipboard/`。
- 配置目录口径：`<config_dir>/yilan/settings.json`（`crates/yilan-platform/src/paths.rs`）；音效库用 `<config_dir>/yilan/sounds`。

## 3 实现（已落盘）

- core `crates/yilan-core/src/sound.rs`（新，5 单测）：`SoundEntry`（camelCase id/title/builtin）、内建条目 `builtin`/`内建（咔哒）`、扩展名白名单 wav/aiff/aif/mp3/m4a/caf、上传文件名清洗（单层文件名 + 非法字符替换 + 扩展名小写 + 64 字符上限）、冲突命名 `name-2.ext`、库内成员 id 校验（拒绝 builtin/路径分隔/`..`/隐藏文件/非音频）、目录文件名 → 条目列表（内建首位 + 自定义按标题不区分大小写排序）。
- platform `crates/yilan-platform/src/dialog.rs`（新）：macOS `NSOpenPanel`（目录 / 文件扩展名过滤 via `allowedFileTypes`，`#[allow(deprecated)]`），取消（非 `NSModalResponseOK`）返回 `Ok(None)`；`is_main_thread()` 暴露主线程判断；非 macOS 返回中文 `Err`（不伪装成功）。`paths.rs` 加 `SOUNDS_DIR` / `sounds_dir()` = `<config_dir>/yilan/sounds` 并加进 path 测试。`Cargo.toml` objc2-app-kit 加 `NSApplication/NSOpenPanel/NSPanel/NSResponder/NSSavePanel/NSWindow`（同版本 0.3.2 已有 crate，无新增依赖）。
- desktop `apps/yilan-desktop/src/notify/sounds.rs`（新，4 单测）：`notify_sound_list` 读真实目录（目录缺失只返回内建，读目录错误中文 Err）；`notify_sound_upload(path)` 校验源存在/是文件/非空/≤20MB/白名单扩展名 → 清洗 → 冲突命名 → `create_new` 复制（绝不覆盖），失败清理半成品；`notify_sound_delete(id)` 只删库内单层音频文件（拒绝 builtin/路径穿越/符号链接/目录/不存在）；`notify_sound_preview(id, settings)` 用 `/usr/bin/afplay -v <notify.inAppVolume>` 试听库内文件（非 macOS 明确 Err）。
- desktop `settings/commands.rs`（仅追加，不碰 token_source_dirs/token_settings_overview）：`PickKind` + `parse_pick_kind`（缺省 directory，未知中文报错）+ `settings_pick_directory(app, kind)`：主线程直调 `yilan_platform::dialog`，非主线程经 `app.run_on_main_thread` + mpsc channel 等结果（取消仍 `Ok(None)`）；`lib.rs` 仅注册 5 条命令（settings_pick_directory、notify_sound_list/upload/delete/preview）。
- UI `settings/api.ts`：notifySoundList/Upload(path)/Delete/Preview、pickDirectory、pickFile 共 6 个函数；非 mock 直接 invoke（失败抛出，不回落 mock），mock 模式保留。Upload 签名从 `name` 改为真实文件路径 `path`。
- UI `SettingsWindow.svelte`：bootstrap 不再把音效列表塞进 Promise.all（失败不拖垮设置页）；`loadSounds()` 失败清空并写入 `soundsError`；`chooseSound()` = pickFile() → notifySoundUpload(path)（取消无操作）；`previewSound` / `removeSound` 失败 toast 显式报错「试听/上传/删除音效失败：…」。
- UI `NotificationsPage.svelte`：去掉隐藏 `<input type=file>`（拿不到真实路径）；「选择文件…」→ onPickSound；自定义音效「试听」→ onPreviewSound（后端 afplay）；`soundsError` 显式红色错误行；meta 显示自定义数量。
- UI `clipboard/**`：`ClipboardPage.svelte` 菜单新增「导出备份到…」→ `pickDirectory()`（取消不导出）→ `clipboardExport(dir)`；`clipboard/api.ts` clipboardExport(targetDir?) → `invoke('clipboard_export', { targetDir })`；`types.ts` ClipboardPort.exportBackup(targetDir?)、`mock.ts` mock 导出支持 targetDir。

## 4 改动文件清单

| 文件 | 改动 |
|---|---|
| crates/yilan-core/src/sound.rs（新） | 音效库纯逻辑 + 5 单测 |
| crates/yilan-core/src/lib.rs | +`pub mod sound;` |
| crates/yilan-platform/src/dialog.rs（新） | NSOpenPanel 目录/文件选择 + is_main_thread |
| crates/yilan-platform/src/lib.rs | +`pub mod dialog;` |
| crates/yilan-platform/src/paths.rs | +SOUNDS_DIR/sounds_dir() + 测试断言 |
| crates/yilan-platform/Cargo.toml | objc2-app-kit 特性 6 个（NSApplication/NSOpenPanel/NSPanel/NSResponder/NSSavePanel/NSWindow） |
| apps/yilan-desktop/src/notify/sounds.rs（新） | 4 条真实命令 + 4 单测 |
| apps/yilan-desktop/src/notify/mod.rs | +`pub mod sounds;` |
| apps/yilan-desktop/src/settings/commands.rs | +PickKind/parse_pick_kind/settings_pick_directory + 1 单测（仅追加，未动 token 区域） |
| apps/yilan-desktop/src/lib.rs | +5 条命令注册（仅此） |
| ui/src/lib/settings/api.ts | 6 个函数改真实 invoke、不回落 mock |
| ui/src/lib/settings/SettingsWindow.svelte | 音效加载拆出 / 选文件上传 / 试听 / 删除 / 错误 toast |
| ui/src/lib/settings/pages/NotificationsPage.svelte | 音效库真实上传入口 / 错误行 / 试听接 onPreviewSound |
| ui/src/lib/clipboard/{ClipboardPage.svelte,api.ts,mock.ts,types.ts} | 导出备份到自选目录 |
| docs/m15-gap/syscmd.md | 本交接文档 |

## 5 证据

| 命令 | exit | 结果 |
|---|---|---|
| `cargo check -p yilan-platform -p yilan-core --all-targets` | 0 | Finished（`/tmp/gap-syscmd-ck3.log`） |
| `cargo test -p yilan-core sound` | 0 | 5 passed：builtin_entry_serializes_camel_case_shape / sanitize_keeps_single_name_and_whitelists_extension / unique_name_appends_suffix_on_conflict / validate_rejects_traversal_builtin_and_non_audio / entries_filter_sort_and_keep_builtin_first（`/tmp/gap-syscmd-core-test2.log`） |
| `cargo test -p yilan-platform paths` | 0 | 2 passed：paths_land_under_app_dir / clipboard_images_land_under_yilan_clipboard（`/tmp/gap-syscmd-platform-test.log`） |
| `cargo check -p yilan-desktop --lib` | 0 | lib_exit=0（`/tmp/gap-syscmd-desktop-lib.log`），含 5 条命令注册 |
| `cargo test -p yilan-desktop --lib sounds::` | 0 | 4 passed：list_missing_dir_returns_only_builtin / upload_copies_sanitizes_conflicts_and_delete_removes_only_library_file / upload_rejects_missing_empty_and_non_audio_sources / delete_rejects_traversal_builtin_and_outside_files（`/tmp/gap-syscmd-desktop-test2.log`） |
| `cargo test -p yilan-desktop --lib pick_kind` | 0 | 1 passed：pick_kind_defaults_to_directory_and_rejects_unknown（`/tmp/gap-syscmd-pick-test.log`） |
| `cargo ck`（全 workspace，gap-token 修复后复跑） | 0 | Finished，无 warning（`/tmp/gap-syscmd-ck-final2.log`） |
| `cd ui && pnpm check` | 0 | 0 errors / 0 warnings（`/tmp/gap-syscmd-ui-check4.log`） |
| `cd ui && pnpm test` | 0 | 87 passed / 0 failed（`/tmp/gap-syscmd-ui-test2.log`，其他 agent 同期加了 4 条前端用例） |
| `rustfmt --edition 2021 --check` 本任务 Rust 文件 | 0 | 无 diff（`/tmp/gap-syscmd-fmt.log`） |
| `git diff --check`（本任务文件） | 0 | 通过 |

## 6 未完成 / 风险 / 未真验

- **未真点原生对话框**：`NSOpenPanel` 的目录/文件选择、取消路径未在真实 Tauri 窗口点过（按纪律不弹用户界面）；只验证了编译、主线程判断、类型解析单测。
- **未通过真实 IPC 跑 notify_sound_* 命令**：文件层逻辑由 `notify/sounds.rs` 的 4 条单测在临时目录覆盖；命令层只是 `library_dir()` + 调这些函数，尚未在隔离 GUI 中 invoke。
- **音效试听**：`notify_sound_preview` 用 `afplay` spawn；未真实播放（无音频输出验证），返回 Ok 只代表进程 spawn 成功；事件投递（系统通知）仍不播放应用内音效，`notify.inAppVolume` 目前仅在试听生效（契约第 60 行既有缺口，不在本任务四条命令范围）。
- **CapturePage 调用 pickDirectory 没有 try/catch**（`ui/src/lib/settings/pages/CapturePage.svelte:143`）：真实模式若系统对话框报错（如非主线程/平台不支持）会成为未处理拒绝，页面无 toast；该文件不在我的 write scope（其他 agent 占用），请 lead 或 capture owner 补 `try/catch` 并 toast。
- ~~gap-token 编译阻断~~：已于 12-17 由 gap-token 修复（`token/index.rs:285` 改 `settings2::services::TokenSourceSettings`）；修复后 `cargo ck` exit 0、desktop 定向测试全绿。
- **未做自定义音效绑定到事件声音**：核心 `SOUNDS = ["builtin", "custom"]` 仍是粗粒度；事件声音未能选到具体自定义音效（契约 §2 第 62 行只要求库上传/试听/删除）。
