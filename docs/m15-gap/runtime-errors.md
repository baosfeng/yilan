# gap-runtime-errors · 清除 withMock 静默回落 mock 的假成功

> 子 agent：gap-runtime-errors · 2026-12-17 · 基线 HEAD 7a244e8（工作区开工时干净）
> 任务：M15 剩余未实现项——真实 Tauri 模式下 settings/token/billing 三处 API 的 withMock 在 invoke 失败时 console.warn 后回落 mock，页面显示假数据；改为失败上抛并给调用方最小错误态。

## 1 任务与 write scope

- 范围：`ui/src/lib/settings/api.ts`、`ui/src/lib/token/api.ts`、`ui/src/lib/billing/api.ts`（withMock 语义）；调用这些 API 的面板页与设置页组件；测试文件；本文档。
- 不做：commit / push；不碰 `/Applications/一览.app` 与真实 HOME；不改 `AppearancePage` / `CapturePage` / `ClipboardPage` / `snip/**` / `clipboard/ClipboardPage.svelte` / `apps/yilan-desktop/**` / `docs/27`；未跑全量 cargo t / lint / pnpm build。

## 2 已确认现状（开工复核）

- 开工时 `settings/api.ts:26-37`、`token/api.ts:16-27`、`billing/api.ts:27-38` 的 `withMock` 在非 mock 失败时 `console.warn` 后 `return fallback()`。
- `grep -rn withMock ui/src` 只命中这三个文件；`clipboard/api.ts` 全部 `if (isMockMode)` 分支、非 mock 直接 invoke，无 withMock。`clipboard/api.ts:127-135` 的 `quickPasteEnabled` 读设置失败返回 false 是既有文档化的 fail-closed（不展示任何数据，宁可不贴），未改。
- 调用方：`token/TokenPage.svelte` 快照已有 failure 错误态+重试，但状态/明细/刷新失败被吞；`billing/BillingPage.svelte` load 有 failure，刷新只 toast，prefs 失败 `.catch(() => {})`，InstancesScreen 在 snapshot=null 时空白；`settings/SettingsWindow.svelte` bootstrap 有 catch 但错误态无重试，clearClipboard/toggleInstance/saveCredential/clearCredential/resetNotifications/restoreBackup/quit/onPreview 无 catch（潜在未处理 rejection）；`settings/pages/NotificationsPage.svelte` 直接调用 `systemPermissionOpen` 无 catch；`settings/pages/TokenPage.svelte` 用 `token_api.ts`（已直接抛错）但失败共用一个 failure 字符串且无重试按钮。

## 3 实现

### 3.1 withMock 语义（三个文件）

- `ui/src/lib/settings/api.ts:26-36`、`token/api.ts:16-26`、`billing/api.ts:28-38`：`if (isMockMode) return fallback();`；否则 `return await call()`；`catch` 只记一次 `console.error`（模块级 failureLogged）后 `throw error`，不再调用 fallback。
- `settings/api.ts` 的 `notifySoundList/Upload/Delete/Preview`、`pickDirectory`、`pickFile` 统一改走 withMock（原来直接 invoke，语义相同：mock→mock，非 mock 失败抛出），保持单一入口。
- `billing/api.ts:123-133` 的 `subscribeBilling`：订阅失败仍返回空注销（不阻断手动刷新），但改为 `console.warn` 记录；调用方也保留 catch 日志。
- `clipboard/api.ts` 无 withMock、正常时直接 invoke 失败抛出；`quickPasteEnabled` 的 fail-closed 不变。

### 3.2 调用方错误态（中文提示 + 重试/刷新）

| 文件 | 改动 |
|---|---|
| `ui/src/lib/settings/SettingsWindow.svelte` | bootstrap 开头置 loading/清 error；设置读取失败态显示具体错误 + 「重试」按钮（`state-error`，约 :329）；`previewEvent()` 捕获 notifyPreview 失败并 toast（:149）；`clearClipboard` try/catch toast（:237）；`toggleInstance` / `saveCredential` / `clearCredential` 返回 `Promise<boolean>`，失败 toast 并返回 false（:251 起）；`resetNotifications` / `restoreBackup` / `quit` 失败 toast；`settings:changed` 订阅失败 `console.warn`。 |
| `ui/src/lib/settings/pages/BillingPage.svelte` | `onToggle/onSaveCredential/onClearCredential` 类型改 `Promise<boolean>`；凭据保存/清除失败时保留输入与弹层（仅成功才清空关闭）；Switch 用 `void onToggle`。 |
| `ui/src/lib/settings/pages/NotificationsPage.svelte` | 新增 `permissionError` + `openPermission()` 捕获 `systemPermissionOpen` 失败/返回 false，显示红色提示行（:69-92）；补 `.permission-error` 样式。 |
| `ui/src/lib/settings/pages/TokenPage.svelte` | 拆分 `overviewError` / `settingsError`（`failure` 派生，:66），一个成功不再掩盖另一个失败；失败行加「重试」按钮调用 `retry()` 同时刷新 overview 与 settings（:118）；订阅失败改 console.warn。 |
| `ui/src/lib/token/TokenPage.svelte` | `load` 失败清空旧 `snapshot` 并显示 failure（不再显示旧范围数据）；`loadStatus`/`refresh` 失败写 `statusFailure`，页脚显示错误原因（刷新按钮即重试）；明细 `openDetail` 失败写 `detailError`，明细区显示「明细读取失败」+ 重试（`retryDetail`）；来源筛选读/写设置失败写入页脚 `settingsWarning`（不再只 console.warn）；事件订阅失败 console.warn。 |
| `ui/src/lib/billing/BillingPage.svelte` | `loadPrefs()` 替代 `.catch(() => {})`，失败写 `prefsError`；`refresh()` 失败同时写 `failure`（不再只有瞬时 toast）；列表与 instances 二级页在 failure 时都显示「额度数据不可用」+ 错误详情 + 重试（二级页另给「返回额度」）；onMount/openInstances 走 `loadPrefs`；订阅失败 console.warn。 |
| `ui/src/lib/billing/InstancesScreen.svelte` | 新增 `prefsError` / `onretryprefs` props：提醒偏好读取失败显示红色提示 + 重试；未返回时显示「读取提醒偏好…」。 |

## 4 改动文件清单

| 文件 | 改动 |
|---|---|
| ui/src/lib/settings/api.ts | withMock 失败上抛；音效/目录选择统一走 withMock |
| ui/src/lib/token/api.ts | withMock 失败上抛 |
| ui/src/lib/billing/api.ts | withMock 失败上抛；订阅失败记日志 |
| ui/src/lib/settings/SettingsWindow.svelte | 失败重试态；所有事件处理器 catch+toast；布尔返回值 |
| ui/src/lib/settings/pages/BillingPage.svelte | 失败保留凭据输入；props 返回 boolean |
| ui/src/lib/settings/pages/NotificationsPage.svelte | 打开系统设置失败提示 |
| ui/src/lib/settings/pages/TokenPage.svelte | 拆分错误 + 重试 + 订阅日志 |
| ui/src/lib/token/TokenPage.svelte | 状态/刷新/明细错误态与重试；旧数据不冒充新范围 |
| ui/src/lib/billing/BillingPage.svelte | 失败态优先展示 + 重试；prefsError；订阅日志 |
| ui/src/lib/billing/InstancesScreen.svelte | 提醒偏好错误态 + 重试 |
| docs/m15-gap/runtime-errors.md | 本文档 |

## 5 验证

- `cd ui && pnpm check`：**exit 0**，`svelte-check found 0 errors and 0 warnings`（日志 `/tmp/runtime-errors-check.log`）。
- `cd ui && pnpm test`：**exit 0**，`ℹ tests 109 / ℹ pass 109 / ℹ fail 0`（日志 `/tmp/runtime-errors-test.log`；未新增测试文件，仍是原有 109 条）。
- `git diff --check`：exit 0。
- 运行时验证（临时脚本 `/tmp/runtime-errors-mock.mjs` / `/tmp/runtime-errors-fail.mjs`，用 ui 自带 vite `createServer` + `ssrLoadModule`，未落仓库）：
  - mock 模式（`globalThis.window = { location: { search: '' } }`，`import.meta.env.DEV` 为 true 且无 `__TAURI_INTERNALS__` → isMockMode=true）：`settingsGet`、`providerRows`、`tokenSnapshot`、`billingSnapshot`、`clipboardList` 全部成功，输出 `{"ok":true,"settingsProviders":13,"sessions":2284,"billingInstances":16,"clipboardItems":8}`。
  - 非 mock 模式（stub `window.__TAURI_INTERNALS__.invoke` 恒抛 `ipc failed: <cmd>`）：settingsGet / providerRows / aboutInfo / tokenSnapshot / tokenStatus / billingSnapshot / billingAlertPrefs 全部 reject 原错误，无任何 resolve 成 mock 数据；`invokeCalls=7`，`loggedErrors=3`（每个模块只记一次）。
- `grep -rn '回落 mock\|fallbackNoticeShown' ui/src` 仅剩注释，无 `return fallback()` 残留于 catch 分支。

## 6 未完成 / 风险 / 未验证

- **未真机验证**：未在真实 Tauri webview 里逐页触发 IPC 失败看错误态/重试按钮（按不抢焦点纪律）；以上是类型检查 + 现有单测 + Vite SSR 运行时脚本证据。
- 未新增自动化测试文件：withMock 依赖 `import.meta.env`（node --test 无法直接导入），本轮用 /tmp 临时运行时脚本验证两条路径，未把脚本入库。若需要可补为 vitest/带环境桩的测试。
- `settings/api.ts` 的 `quitApp` 仍保留既有 catch（app_quit 失败时关闭当前窗口），未改语义；`quickPasteEnabled` 的 fail-closed 未改。
- 写入类操作（切换 provider、保存/清除凭据、设置 patch、Token 重建等）失败目前是 toast + 保持原值，而不是整页错误态；加载类失败均有错误态和重试。
- `docs/27` §4 中「withMock 仍可能回落 mock」一行需由 lead 更新（本轮按纪律未改 docs/27）。
