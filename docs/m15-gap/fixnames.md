# M15 gap · fixnames：serde 字段名对齐 / harness 可写 / Token 来源筛选持久化

> 子 agent：gap-fixnames · tree `tree-d32856759ad7c3c6` · task `gap-fixnames` · 基线 HEAD `aad5ee2`
> write scope：见下；另经 lead 明确授权修改 `crates/yilan-core/src/settings2/services.rs` 的 `TOKEN_SOURCES` 常量与相关测试、`keys/table.rs` 同一白名单。未 commit / 未 push。

## 1. 任务与结论

| 任务 | 结论 | 关键落点 |
|---|---|---|
| A（P0）serde 字段名 | 已修：TS 统一改成 Rust 真实 serde 名，全仓代码无旧名残留 | `types.ts:91,95,159`、`defaults.ts:115,119,148`、`pages/ClipboardPage.svelte:156,158,163,166,172` |
| B（P0）harness 写入 | 已修：`harness` 加入可写顶层白名单；patch 成功、trim 归一、落盘；token 段重置同时重置 harness；`settings:changed` 带 `harness` | `apps/yilan-desktop/src/settings/mod.rs:42,209`；`commands.rs:510-518` 测试 |
| C（P1）selectedSource | 已接：面板 Token 来源筛选点击写回 `settings.token.selectedSource`；无 `?source=` 时读取设置，非法回 all；`?source=` 直达优先 | `ui/src/lib/token/sourceFilter.ts`（新）、`TokenPage.svelte:17-18,49-50,152-180,203` |

## 2. 已确认事实 / 设计口径

- Rust serde 真实名：`imageOCREnabled`（`settings2/features.rs:56-57`）、`ignoredBundleIDs`（:61-62）、`sizeThresholdMB`（:458-459）；旧 TS 写法是 `imageOcrEnabled` / `ignoredBundleIds` / `sizeThresholdMb`，改前全仓 grep 旧名只在 `types.ts` / `defaults.ts` / `pages/ClipboardPage.svelte` 命中（mock 从 defaultSettings 生成，无独立旧名）。
- `core.settings2.services::TOKEN_SOURCES` 原为 `["all","dsh","claude","codex"]`（旧名 + 缺项），会把 `claude-code` / `opencode` 静默归一成 `all`；经 lead 授权改为 `["all","dsh","claude-code","codex","opencode"]`，`keys/table.rs` 的白名单常量同步；新增 core 单测覆盖五值保留与旧值回落。
- `harness` 不在 `WRITABLE_ROOTS` 时 `validate_patch` 顶层直接报 `unknown_field`（`mod.rs:269`），与 Token 设置页 `patch({harness:{sessionsRootPath}})` 冲突。现 `WRITABLE_ROOTS` 长度 14→15，`Section::Token => &["token","harness"]`。
- `settings_reset_section("token")` 现在同时把 `harness.sessionsRootPath` 恢复默认 `""`（= 默认根），与 Token 页「DSH 兼容根目录」属于同一分类一致；其它段不受影响。
- 设置变更事件监听方（`SettingsWindow.svelte:183` 重新 bootstrap、`state.rs`/`TokenState`/hotkey 监听）都不按键名过滤，`changed_sections` 原样返回 `["harness"]` 不影响刷新；补了单测锁定。
- 来源筛选纯函数 `normalizeSourceFilter` / `resolveSourceFilter`：白名单外一律 all；`?source=` 参数存在时优先且非法也回 all（不回落设置），仅参数缺省时取持久化值。
- TokenPage 读写走 `ui/src/lib/settings/token_api.ts` 的 `tokenSettingsGet/Patch`（真实 Tauri 直接调 `settings_get` / `settings_patch`，失败原样抛出；isMockMode 走 `mockSettings`，没有引入新的 withMock 静默成功）；失败仅 `console.warn` 不阻塞界面。

## 3. 改动清单

| 文件 | 改动 |
|---|---|
| `ui/src/lib/settings/types.ts` | `ClipboardSettings.imageOCREnabled` / `ignoredBundleIDs`、`TransferSettings.autoAccept.sizeThresholdMB` |
| `ui/src/lib/settings/defaults.ts` | 同样三个字段名对齐（默认值不变） |
| `ui/src/lib/settings/pages/ClipboardPage.svelte` | Switch 绑定 `imageOCREnabled`；忽略应用 meta 读 `ignoredBundleIDs.length`、ListEditor items / patch 改 `ignoredBundleIDs` |
| `ui/src/lib/token/sourceFilter.ts`（新） | `TOKEN_SOURCE_FILTERS`、`normalizeSourceFilter`、`resolveSourceFilter` 纯函数 |
| `ui/src/lib/token/sourceFilter.test.ts`（新） | 3 条 node:test：五合法值/失败回落；URL 优先且非法直达不回落；无参数取设置 |
| `ui/src/lib/token/TokenPage.svelte` | 初始 source 走 `resolveSourceFilter`；onMount 先读设置再加载（有 `?source=` 直接加载，保留直达 detail）；`setSource` 写回设置；失败告警 |
| `apps/yilan-desktop/src/settings/mod.rs` | `WRITABLE_ROOTS` + `harness`（15）；`section_roots(Section::Token)` 含 `harness`；新增 4 条单测（harness patch/trim/落盘、token 重置含 harness、serde 字段名 patch 接受并落盘） |
| `apps/yilan-desktop/src/settings/commands.rs` | 仅 tests 模块新增 `changed_sections_reports_harness_as_a_writable_root` |
| `crates/yilan-core/src/settings2/services.rs` | （lead 授权）`TOKEN_SOURCES` 五值；新增 `token_selected_source_keeps_all_five_valid_values` 测试 |
| `crates/yilan-core/src/settings2/keys/table.rs` | （lead 授权）`TOKEN_SOURCES` 白名单常量同步五值 |
| `docs/16-M8契约.md` | 文末追加「M15 gap 修正：serde 字段名对齐 / harness 可写 / Token 来源筛选持久化」小节（未改他人段落） |
| `docs/m15-gap/fixnames.md`（新） | 本交接文档 |

未触碰：App.svelte、panel.rs、tray.rs、lib.rs、notify/**、snip/**、GeneralPage/SystemPage、TokenSettings 页（`ui/src/lib/settings/pages/TokenPage.svelte`）、billing/update、mock.ts、clipboard/**。（`apps/yilan-desktop/src/settings/commands.rs` 文件内他路改动原样保留。）

## 4. 证据（命令 + exit / 关键输出）

| # | 命令 | 结果 |
|---|---|---|
| 1 | `cargo ck` | exit 0（Finished dev profile，2.0s） |
| 2 | `cargo test -p yilan-core settings2` | exit 0：**106 passed; 0 failed**；含 `token_selected_source_keeps_all_five_valid_values ... ok` |
| 3 | `cargo test -p yilan-desktop settings` | exit 0：**26 passed; 0 failed**（lib；98 filtered）；含 `patch_accepts_harness_sessions_root_and_trims`、`reset_token_section_also_resets_harness_root`、`patch_accepts_rust_serde_camel_case_for_clipboard_and_transfer`、`changed_sections_reports_harness_as_a_writable_root` 全 ok |
| 4 | `cd ui && pnpm check` | exit 0：svelte-check found 0 errors and 0 warnings |
| 5 | `cd ui && pnpm test` | exit 0：tests 109 / pass 109 / fail 0；含 sourceFilter 3 条新测试 |
| 6 | `grep -rn "imageOcrEnabled\|ignoredBundleIds\|sizeThresholdMb" ui apps crates` | no matches（旧名代码清零） |

## 5. 未完成 / 风险 / 需 lead 决策

1. **真实 Tauri 未点验**：字段名 / harness 写入 / 来源持久化由类型检查、Rust 单测、svelte-check、纯函数单测覆盖；未启动真实应用点剪贴板设置页或 Token 面板。`settings_patch({harness:{sessionsRootPath}})` 已由 `SettingsStore::patch` 同路径单测证明。
2. **TokenPage 初始加载依赖 `tokenSettingsGet()`**：无 `?source=` 时先等设置返回再拉快照；若真实 `settings_get` 异常只告警并回退 all 加载（不阻塞）。未测慢 IPC 下的首屏时延。
3. **点击 selectedSource 会 emit `settings:changed`**：`TokenState`/`state.rs` 等监听方会重新读设置；来源根未变时不应触发重扫（由 gap-token 的实现保证，本轮未重复验证其调度）。
4. **持久化筛选只对白名单四源 + all 生效**：点击非白名单 chip id 会被归一成 all（当前后端来源集合固定为这五个，正常不可达）。
5. 未跑全量 `cargo t` / `cargo lint` / `pnpm build`（按分工由 lead 收尾统一跑）；未 commit / 未 push。
