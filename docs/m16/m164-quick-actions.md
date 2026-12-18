# M16.4 · 截图 after-capture 快速动作闭环

> 分支 `m164/quick-actions`（基线 `main@455f451`）· 依赖 `docs/research/04-M16-截图贴图深挖.md` §P0-1、`docs/m16/shot-actions.md`（M16.1）。
> write scope：`crates/yilan-core/src/snip/after_capture.rs`、`crates/yilan-core/src/settings2/{features.rs,mod.rs,keys/{table.rs,rows.rs,tests.rs}}`、`crates/yilan-platform/src/snip/{mod.rs,opener.rs}`、`apps/yilan-desktop/src/snip/{commit_flow.rs,commands.rs,quick_actions.rs,mod.rs}`、`apps/yilan-desktop/src/lib.rs`、`ui/src/lib/snip/{Overlay.svelte,api.ts,overlay.css,quickActions.ts,quickActions.test.ts}`、`ui/src/lib/settings/{types.ts,defaults.ts,catalog.ts,search.test.ts,pages/CapturePage.svelte}`、`docs/m16/m164-quick-actions.md`。
> `ui/src/lib/settings/mock.ts` 未改：其 snip 形状来自 `defaults.ts` 的 `defaultSettings()`，`mergeInto` 对旧 localStorage 缺失的新字段保留默认值，无需另写入。

## 1. 语义定稿

- 默认确认（Enter /「完成」/ ⌘F）的动作由 `snip.afterCapture.action` 决定：
  - `saveAndCopy`（默认）：保存文件 + 复制到剪贴板 + 写历史（既有默认，逐字节不变）；
  - `saveOnly`：保存文件 + 写历史，**不写剪贴板**；
  - `copyOnly`：只写剪贴板，`snip.autoSaveAfterCopy` 决定是否同时落盘并写历史。
- 显式「仅复制」（Toolbar 按钮 / ⌘⇧C，`copy_only=true`）语义保持：始终只复制，是否同时落盘由 `snip.autoSaveAfterCopy` 决定，忽略 `afterCapture.action`。
- `snip.afterCapture.showQuickActions`（默认 false）：提交后**已落盘**且开启时，覆盖层保持打开并显示快速动作条；默认 false 时提交后自动关窗，行为与 M16.1 完全相同（后端照旧 `close_overlays` → `finish_commit`，DTO 只多 `quickActions=false`）。
- 快速动作条只在有落盘路径时出现（`copyOnly + autoSaveAfterCopy=false` 无路径 → 不出现，仍自动关窗）。
- 快速动作条：打开文件 / 在 Finder 显示 / 复制路径 / 用配置 App 打开（`openWith` 非空时才显示）/ 关闭；Esc 或「关闭」走 `snip_cancel` 退出，不重复提交、不重复写截图历史、不再复制图像。
- 「复制路径」口径：通过 `ClipboardPort::write_text` 写普通文本，会被剪贴板历史按既有轮询规则采集为一条文本条目（与其它 App 复制文本一致），不写截图历史；不特殊抑制剪贴板历史。写文本会替换当前剪贴板内容（例如刚复制的图像）——这是用户主动点「复制路径」的结果。
- `openWith` 为空 = 未配置（快速动作条不显示该按钮；`snip_open_with` 返回中文错误）。配置值只接受 App 名称或 bundle id；校验纯函数在 core，命令层与平台层再做存在性检查。
- 错误路径：打开 / 显示 / 复制路径 / 用 App 打开失败只把中文错误显示在动作条内，覆盖层保留可重试；快速动作条显示期间屏蔽画布指针 / 滚轮 / 快捷键与预设 / 工具栏。
- 后端在 `keep_open` 时跳过 `finish_commit`：会话与覆盖层保留（不 emit `Done`），等前端关闭时 `snip_cancel` 清会话并关窗。若保存失败（`?` 提前返回），覆盖层也保持打开可重试。

## 2. 契约表

### 2.1 设置键（`snip.afterCapture.*`，`settings2` 键表第 81 行）

| 键 | 类型 / 白名单 | 默认 | 说明 |
|---|---|---|---|
| `snip.afterCapture.action` | enum `saveAndCopy` \| `copyOnly` \| `saveOnly` | `saveAndCopy` | 默认确认（Enter /「完成」/ ⌘F）的行为；非法值 normalize 回默认 |
| `snip.afterCapture.openWith` | string（App 名称或 bundle id，≤128 字符） | `""` | 空 = 未配置；normalize 去首尾空白 + 截断 128；合法性在命令层用 `validate_open_with` 校验 |
| `snip.afterCapture.showQuickActions` | bool | `false` | 提交后覆盖层是否停留显示快速动作条；默认仍自动关闭 |

- 键表：`KEYS.len()` 173 → **176**；`CONTRACT_ROWS.len()` 80 → **81**（新增第 81 行「提交后动作 / 快速动作条（M16.4）」，`Section::Snip`）。
- `SnipSettings` 新增嵌套字段 `afterCapture: { action, openWith, showQuickActions }`（`#[serde(rename_all = "camelCase", default)]`）。旧 settings JSON 缺 `afterCapture` → 默认值，向后兼容。
- **store schema 不变**（保持 `LATEST_SCHEMA_VERSION = 10`）：本次只增 `settings.json` 字段，不改 SQLite 表。
- UI：`types.ts` 增 `AfterCaptureAction` / `AfterCaptureSettings`，`SnipSettings.afterCapture`；`defaults.ts` 增默认；`catalog.ts` 增 3 条设置项（88 → 91 项，`search.test.ts` 断言同步）。

### 2.2 `snip_commit`（向后兼容，仅增字段）

入参不变（`sessionId` / `displayId` / `rect` / `annotations` / `cropPngBase64` / `preset` / `copyOnly?`）。返回 `SnipCommitDto` 新增：

| 字段 | 类型 | 说明 |
|---|---|---|
| `quickActions`（camelCase） | bool，`#[serde(default)]` | 本次提交是否保留覆盖层等待快速动作条（= `plan.save_file && showQuickActions`）；旧消费方忽略即可 |

- 原有 `path / pixelW / pixelH / scale / bytes / annotations / saved` 全部保留不变。
- `saved=true` 仍表示落盘；`saveOnly` 时 `path` 为落盘路径、`bytes` 为文件字节数、`saved=true`；未落盘时 `path=""`、`bytes` 为剪贴板载荷字节数、`saved=false`、`quickActions=false`。

### 2.3 新 Tauri 命令（注册进 `apps/yilan-desktop/src/lib.rs`）

| 命令 | 入参 | 行为 | 返回 |
|---|---|---|---|
| `snip_open_file` | `path: String` | 校验路径非空、存在、是普通文件 → `open <path>`（默认程序） | `Result<(), String>`；失败中文错误 |
| `snip_reveal_path` | `path: String` | 校验路径 → 复用 `crate::clipboard::backup::reveal`（`open -R`） | `Result<(), String>`；不存在 / 系统未响应 → 中文错误 |
| `snip_copy_path` | `path: String` | 去空白后 `ClipboardPort::write_text` 写路径文本 | `Result<(), String>` |
| `snip_open_with` | `path: String`, `app: Option<String>` | 校验路径；`app` 非空优先，否则读 `snip.afterCapture.openWith`；`validate_open_with` → NSWorkspace 确认 App 存在 → `open -b <bundleId> \| -a <appName> <path>` | `Result<(), String>`；未配置 / 非法 / 找不到 App 均为中文错误 |

- 平台差异只在 `crates/yilan-platform/src/snip/opener.rs` 的 `#[cfg(target_os = "macos")]` / `#[cfg(not(...))]` 内；业务层无 `#[cfg(target_os)]`。
- `open` 调用一律 `std::process::Command` argv 直传，不经 shell；路径先校验存在且为文件。bundle id 用 `-b`（`NSWorkspace.URLForApplicationWithBundleIdentifier`），App 名称用 `-a`（`fullPathForApplication`）。
- 平台 opener 的非 macOS 分支返回中文错误（「打开文件仅支持 macOS」等）。

### 2.4 core 纯函数（`yilan_core::snip::after_capture`）

```rust
pub const AFTER_CAPTURE_ACTIONS: &[&str] = &["saveAndCopy", "copyOnly", "saveOnly"];
pub enum AfterCaptureAction { SaveAndCopy, CopyOnly, SaveOnly } // Default = SaveAndCopy
impl AfterCaptureAction { pub fn from_slug(&str) -> Option<Self>; pub fn slug(self) -> &'static str; }
pub struct CommitPlan { pub save_file: bool, pub copy: bool, pub record_history: bool, pub notify: bool }
pub fn commit_plan(action: AfterCaptureAction, auto_save_after_copy: bool, copy_only: bool) -> CommitPlan;
pub const OPEN_WITH_MAX_CHARS: usize = 128;
pub fn validate_open_with(raw: &str) -> Result<Option<String>, String>;
```

提交计划矩阵（`save_file` / `copy` / `record_history` / `notify`）：

| 入口 | action | autoSaveAfterCopy | save | copy | history | notify |
|---|---|---|---|---|---|---|
| 默认确认 | saveAndCopy | 任意 | ✓ | ✓ | ✓ | ✓ |
| 默认确认 | saveOnly | 任意 | ✓ | ✗ | ✓ | ✓ |
| 默认确认 | copyOnly | false | ✗ | ✓ | ✗ | ✗ |
| 默认确认 | copyOnly | true | ✓ | ✓ | ✓ | ✓ |
| ⌘⇧C（copy_only=true） | 任意 | false | ✗ | ✓ | ✗ | ✗ |
| ⌘⇧C（copy_only=true） | 任意 | true | ✓ | ✓ | ✓ | ✓ |

`validate_open_with`：
- `""` / 纯空白 → `Ok(None)`（未配置）；
- 合法：`com.apple.Preview` / `Visual Studio Code` / `预览` → `Ok(Some(trimmed))`；
- 拒绝：含 `/` `\`、控制字符、`..`、`.` / `..`、前导 `-`、超过 128 字符、shell 元字符 `; & | ` $ ( ) < > { } [ ] * ? ! # ~ ' " ^ % =`；错误为中文 `String`。
- normalize 只 trim + 截断 128；不在设置层清空非法值（命令层给明确错误）。

## 3. 实现落点（file:line）

- `crates/yilan-core/src/snip/after_capture.rs:14` `AfterCaptureAction`；`:60` `commit_plan`；`:92` `OPEN_WITH_MAX_CHARS`；`:100` `validate_open_with`；单测模块含默认/保存不复制/仅复制/显式仅复制/App 校验等 9 条。
- `crates/yilan-core/src/settings2/features.rs:406` `SnipSettings.after_capture`；`:472` `AfterCaptureSettings`（Default / Normalize）。
- `crates/yilan-core/src/settings2/mod.rs:22` 重导出 `AfterCaptureSettings`。
- `crates/yilan-core/src/settings2/keys/table.rs:575-582` 三个新键（row 81）；`rows.rs:398-402` 第 81 行；`keys/tests.rs:17-24` 176、`:98` 81。
- `apps/yilan-desktop/src/snip/commit_flow.rs:30` `plan_commit(copy_only, snip)` 读取 `after_capture.action`；`:66` `plan.copy.then_some(port)`（saveOnly 不复制）；新增 4 条 action 单测。
- `apps/yilan-desktop/src/snip/commands.rs:86-99` `SnipCommitDto.quick_actions`；`:464` `keep_open = plan.save_file && snip.after_capture.show_quick_actions`；`:467` 仅非 keep_open 提前关覆盖层；`:507` 仅非 keep_open 调 `finish_commit`；`:532` 返回 `quick_actions: keep_open`。
- `apps/yilan-desktop/src/snip/quick_actions.rs`（新文件）：`:32` `resolve_open_with`；`:46` `copy_path_with`；`:57` `snip_open_file`；`:64` `snip_reveal_path`；`:75` `snip_copy_path`；`:81` `snip_open_with`；`:18` `commit_path`；含临时文件 / RecordingPort 单测 3 条。
- `crates/yilan-platform/src/snip/opener.rs`（新文件）：`:16` `resolve_app`（NSWorkspace bundle id → `-b` / name → `-a`）；`:41` `open_file`；`:54` `open_with_app`；`:98/:103` 平台无关入口；含「不存在的 App」「不存在的路径」单测。
- `crates/yilan-platform/src/snip/mod.rs:12` `pub mod opener;`；`apps/yilan-desktop/src/snip/mod.rs:25` `pub mod quick_actions;`；`apps/yilan-desktop/src/lib.rs:126-129` 注册 4 个命令。
- `ui/src/lib/snip/quickActions.ts`（新文件）：`:34` `quickActionTarget`；`:49` `quickActionButtons`；`quickActions.test.ts` 4 条。
- `ui/src/lib/snip/Overlay.svelte`：`:176` afterCapture / quickActions 状态；`:278` 读设置；`:1103` Esc 分支（quickActions 优先）；`:1284` `closeQuickActions`；`:1300` `runQuickAction`；`:1382` commit 成功后 `quickActionTarget`；`:1517-1540` 动作条 DOM；工具栏 / 预设 / 放大镜 / tool-chip 在 quickActions 时隐藏。
- `ui/src/lib/snip/api.ts`：`CommitResult.quickActions?`；`openSnipFile` / `revealSnipPath` / `copySnipPath` / `openSnipWith`。
- `ui/src/lib/snip/overlay.css`：末尾 `.snip-overlay .quick-card` / `.quick-head` / `.quick-title` / `.quick-path` / `.quick-actions` / `.quick-btn`（primary / ghost / disabled）/ `.quick-error` / `.quick-notice` / `.quick-hint`（沿用既有暗色玻璃卡片语言，不改设计体系）。
- `ui/src/lib/settings/types.ts:156` 起 `afterCapture`；`defaults.ts:136` 默认；`catalog.ts:103-105` 3 条；`search.test.ts:42-44` 91；`CapturePage.svelte:247-272` 新「提交后」卡片（Segmented 默认确认动作 / Switch 停留显示快速动作条 / text-input 配置 App）。

## 4. 验收命令与真实输出

所有命令在 worktree `/Users/bsfeng/IdeaProjects/look-wt-m164-quick-actions` 执行；输出经 `(cmd > log 2>&1; echo exit=$?)` 记录真实退出码。

| 命令 | 真实结果 |
|---|---|
| `cargo fmt --all -- --check` | exit 0 |
| `cargo ck`（`check --workspace --all-targets`） | exit 0（Finished dev profile） |
| `cargo test -p yilan-core snip::after_capture` | exit 0；`test result: ok. 9 passed; 0 failed` |
| `cargo test -p yilan-core settings2::` | exit 0；`test result: ok. 110 passed; 0 failed` |
| `cargo test -p yilan-desktop snip::commit_flow` | exit 0；`test result: ok. 7 passed; 0 failed` |
| `cargo test -p yilan-desktop snip::quick_actions` | exit 0；`test result: ok. 3 passed; 0 failed` |
| `cargo test -p yilan-platform snip::opener` | exit 0；`test result: ok. 2 passed; 0 failed` |
| `cargo test -p yilan-desktop snip` | exit 0；`test result: ok. 42 passed; 0 failed` |
| `pnpm --dir ui check`（svelte-check） | exit 0；`svelte-check found 0 errors and 0 warnings` |
| `pnpm --dir ui test`（`node --test`） | exit 0；`tests 129 / pass 129 / fail 0` |
| `pnpm --dir ui build`（vite build） | exit 0；`✓ built in 808ms`（有既有 INEFFECTIVE_DYNAMIC_IMPORT 警告） |
| `cargo lint`（clippy -D warnings） | exit 0（`Finished dev profile ... in 0.28s`） |

desktop 测试明细：`commit_flow` 7 条（仅复制不落盘 / 仅复制+autoSave 落盘 / 默认确认字节一致 / saveOnly 保存不复制 / copyOnly 动作 / copyOnly+autoSave / 显式仅复制优先于 saveOnly）；`quick_actions` 3 条（commit_path 文件校验 / 复制路径文本 / openWith 解析与校验）；`opener` 2 条（不存在的 App / 不存在的路径）；`yilan-desktop snip` 全量 42 条通过；`settings2` 110 条（含新增 `snip_after_capture_defaults_and_normalize` 与键表 / 默认值一致性校验）。

## 5. 未验证项

- **真机覆盖层窗口 / NSWorkspace 打开**：未在真实屏幕录制权限与桌面 Tauri 会话里跑 `snip_commit` + 覆盖层停留 + 点击动作条；`open -b/-a` 的成功路径、Finder reveal 的实际定位未验证。已验证的是纯逻辑 / 临时 store 单测、平台 opener 的「不存在的 App / 路径」负路径、`cargo ck`、svelte-check / vite build。
- **UI 视觉**：未对真实覆盖层快速动作条截图（无真机 Tauri 窗口）；仅完成 svelte-check、vite build、UI 纯逻辑单测。按钮换行 / 窄屏 / 中文字宽 / 遮挡属于未目视验证项。
- **剪贴板历史联动**：「复制路径」写入普通文本后由剪贴板采集轮询记录为文本条目的行为按现有代码推导（`capture.rs` 读 change_count），未在运行中的 app 里实测。
- **真实 App 存在性**：`app_available` 只验证了不存在的 bundle id / 名称；未验证 `URLForApplicationWithBundleIdentifier` / `fullPathForApplication` 对本机已装 App（如 Preview）返回且 `open -b/-a` 成功。
- **Esc / 关闭**：只做了代码路径与 UI 纯逻辑校验，未在真实 Tauri 覆盖层按 Esc 验证 `snip_cancel` 收尾。

## 6. 未做项

- 快速动作条不会自动定时关闭（需 Esc / 关闭），未做 CleanShot 式 auto-close 倒计时。
- 未做「恢复最近关闭的截图」、拖拽到其它 App、更多动作（标注 / 贴图 / 上传）——超出本轮 P0-1 最小闭环。
- `openWith` 仅支持文本输入 App 名称 / bundle id，未做 `.app` 文件选择器 / 已装 App 下拉。
- 未改 store schema（保持 10）；未改 `docs/28`、`docs/29`、`README`、`docs/03`、`docs/20`；未 push。
