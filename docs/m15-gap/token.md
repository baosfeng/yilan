# gap-token：Token 未消费设置键对齐（M15 gap）

> tree=tree-d32856759ad7c3c6 · task=gap-token · 基线 HEAD aad5ee2 · 状态：两轮实现与定向门禁完成，待 lead 验收（未 commit / 未 push）

## 1. 任务契约

让以下设置键真实生效并给 TokenPage 加控件：`token.autoIndex.enabled`、`token.autoIndex.interval`（ms，60_000–3_600_000）、`token.source.<id>.enabled`、`token.source.<id>.rootPath`、`harness.sessionsRootPath`（顶层键）；先判定 `token.selectedSource`。

**第二轮（lead 默认值决策）：默认必须等于既有行为** —— `autoIndex.enabled` 默认 **true**；`autoIndex.interval` 默认 **60_000 ms**；`token.source.<id>.enabled` 四类（dsh / claude-code / codex / opencode）默认都 **true**，缺失条目按 true；`TokenSettings::default()` 含四类 enabled=true。键名未变；`token.source.<id>` 的 map 中显式 `enabled=false` 仍生效。

## 2. 最终语义（每个键）

| 键 | 语义 | 消费位置 |
|---|---|---|
| `token.autoIndex.enabled` | 默认 **true**（取既有行为）。true：每 interval 增量重扫；false：不周期重扫，阻塞等手动刷新/重建或设置变更。启动仍做一次初始扫描（false 时亦保留）。无 busy loop。 | `apps/yilan-desktop/src/token/mod.rs::wait_timeout` + `spawn_indexer`（mod.rs:203,211） |
| `token.autoIndex.interval` | 毫秒；只用 core Normalize 后值（60_000–3_600_000，默认 **60_000** = 既有 60 秒）。从上次扫描完成时刻起算；改间隔即时重算等待。 | core `services.rs:139-143`；desktop `wait_timeout` |
| `token.source.<id>.enabled` | 缺失条目按 **true**（四类默认都开；M15 修正取既有四源行为）。显式 false → 该来源根置空，不发现、不扫描、不写入。GUI 索引线程与 CLI 首次播种同口径。 | `crates/yilan-token/src/discover.rs::SourceRoots::apply_settings`（:113） |
| `token.source.<id>.rootPath` | 非空替换默认根：dsh=会话根；claude-code=projects 根；codex=sessions 根；opencode=**storage 根**（其下 message/ 与 session/）。空白经 core Normalize 后为空 → 默认根。 | `apply_settings`；index.rs::effective_roots（:42） |
| `harness.sessionsRootPath` | 顶层键；dsh 根覆盖。优先级：`token.source.dsh.rootPath`（非空）> `harness.sessionsRootPath`（非空）> `~/.dsh/sessions`。 | `apply_settings` |
| `token.selectedSource` | **未消费键 / 面板 UI 状态**。core 只归一枚举（services.rs:200），索引/CLI/面板均未读；面板来源筛选是本地 URL `?source=` 状态（M13.4）。本轮不接，仅报告。 | — |

调度：`settings_patch` / `settings_reset_section` / 恢复备份均 emit `settings:changed`（settings/commands.rs:28-31,41-57）；`TokenState::init` 用 `app.listen(SETTINGS_CHANGED_EVENT)` 唤醒索引线程（`IndexRequest::SettingsChanged`）。roots（启用/根目录/harness）变化立即触发一次重扫（即使 autoIndex=false）；只改 interval 且 autoIndex=true 时重算剩余等待；autoIndex=false 时用 `Receiver::recv()` 阻塞。

CLI 播种：`ensure_seeded` 走 `configured_roots_from_env()`（读 settings.json + 归一后同一 `effective_roots`），只播已启用来源并尊重 rootPath / harness。默认四类都开 → 与旧行为一致（全扫）。

## 3. 改动清单

| 文件 | 改动 |
|---|---|
| `crates/yilan-core/src/settings2/services.rs` | **默认值（第二轮）**：`TokenAutoIndex::default` enabled=true、interval=60_000；`TokenSettings::default` 含 dsh/claude-code/codex/opencode 四个 enabled=true 条目。测试更新：`token_auto_index_defaults_on_at_60s_and_clamps_both_ends`、`token_default_enables_all_four_sources` |
| `crates/yilan-core/src/settings2/keys/table.rs` | **默认值（第二轮）**：行 64 `token.autoIndex.enabled`=true；行 65 interval 默认 60_000（夹紧 60_000–3_600_000）；行 67 `token.source.<id>.enabled`=true |
| `crates/yilan-token/src/discover.rs` | 新增 `SourceRoots::apply_settings`（:113）：enabled 过滤（缺失条目按 true）、rootPath 覆盖、harness 兜底与优先级；3 条单测更新（默认四源开且默认根不变、filter、rootPath/harness 优先级；空 map 也按 true） |
| `apps/yilan-desktop/src/token/index.rs` | 新增 `effective_roots`（:42）、`configured_roots_from_env`（:47）；`ensure_seeded`（:119）同口径；播种测试改为 `default_settings_seed_all_sources_and_disabled_or_overridden_source_is_respected`（默认播 claude；显式禁用不播；rootPath 覆写生效） |
| `apps/yilan-desktop/src/token/mod.rs` | `TokenState` 持有 `Arc<SettingsStore>` + `base_roots`，新增 `effective_roots()`（:62）、`scan_config()`；`IndexRequest::SettingsChanged` + settings:changed 监听；`spawn_indexer`（:211）/`wait_timeout`（:203）按设置调度；`scan_once` 用每次配置 roots；默认来源测试改为 `default_settings_enable_all_sources_in_effective_roots`（并断言默认 autoIndex=true/60_000） |
| `apps/yilan-desktop/src/settings/commands.rs` | **lead 已批准的小改**：`token_settings_overview` 用 `state.effective_roots()`；`token_source_dirs(effective)` 生效根优先、禁用来源回退展示默认目录但 present 只按生效根；OpenCode 展示根统一为 storage 根。未动其它区域 / 未触碰 gap-syscmd 改动 |
| `ui/src/lib/settings/pages/TokenPage.svelte` | 自动索引卡（开关 + 秒级 Stepper，写回 ms）；数据源卡（每来源启用 Switch + 根目录输入 + 已发现/未发现/未启用 + DSH 兼容根目录输入）；默认文案同步为 true / 60_000 / 四类均开；移除「固定 60s」；监听 settings:changed |
| `ui/src/lib/settings/token_api.ts`（新） | 专用 invoke 包装（真实环境失败原样抛出，仅 DEV mock 显式走 mockSettings）；`tokenSourceEnabled` 缺失条目返回 true；`TOKEN_INTERVAL_DEFAULT_MS=60_000`；纯函数转化/夹紧 |
| `ui/src/lib/settings/token_api.test.ts`（新） | 4 条单测：默认四类均开（缺失 true）、显式开关覆盖、间隔秒↔ms 与夹紧、harness 顶层优先 |
| `ui/src/lib/settings/defaults.ts` | **第二轮**：UI mock 默认同步 backend：autoIndex {enabled:true, interval:60000}；source 四类 enabled:true；harness 移到顶层（`harness.sessionsRootPath`） |
| `ui/src/lib/settings/types.ts` | 新增顶层 `harness?: HarnessSettings`；`TokenSettings.harness?` 仅兼容旧 mock 形状 |
| `docs/16-M8契约.md` | **第二轮**：文末追加「M15 修正（2026-12-17）：Token 默认取既有行为」小节，列行 64/65/67 新默认 + 行 68 语义，注明「默认取既有行为，键名未变」 |
| `docs/m15-gap/token.md`（新） | 本交接文档 |

未改：state.rs、lib.rs、settings/api.ts、SettingsWindow.svelte、GeneralPage/SystemPage、mock.ts、catalog.ts。

## 4. 证据（第二轮复跑，命令 + exit code）

| # | 命令 | 结果 |
|---|---|---|
| 1 | `cargo ck`（`/tmp/gap-token-ck-final2.log`） | **exit 0**（Finished dev profile） |
| 2 | `cargo test -p yilan-token`（`/tmp/gap-token-token-final2.log`） | **exit 0**：lib 18 passed / 0 failed；sources 2 passed；real_data 1 ignored |
| 3 | `cargo test -p yilan-desktop token`（`/tmp/gap-token-desktop-final2.log`） | **exit 0**：19 passed / 0 failed（含 `default_settings_enable_all_sources_in_effective_roots`、`default_settings_seed_all_sources_and_disabled_or_overridden_source_is_respected`、`wait_timeout_stops_periodic_scan_when_disabled_and_tracks_elapsed_interval`、`token_overview_serializes_camel_case`） |
| 4 | `cargo test -p yilan-core settings2`（`/tmp/gap-token-core-final2.log`） | **exit 0**：95 passed / 0 failed（含 `every_json_key_default_matches_model_default`、`token_auto_index_defaults_on_at_60s_and_clamps_both_ends`、`token_default_enables_all_four_sources`） |
| 5 | `cd ui && pnpm check` / `cd ui && pnpm test` | check **exit 0**（0 errors / 0 warnings）；test **exit 0**：tests 91 / pass 91 / fail 0 |

补充：改动 Rust 文件（services.rs、keys/table.rs、discover.rs、token/index.rs、token/mod.rs）`rustfmt --edition 2021` exit 0；settings/commands.rs 未整文件格式化（同文件有其它 agent 未提交改动，避免动其代码）。

## 5. UI 实测（第二轮重采；离屏 Vite 1448 + headless Chrome mock，退出后 job 已 kill，未动用户界面/真实 HOME）

- 截图：`../look-evidence/m15-gap-token-settings.png`（760×1200 全页）、`../look-evidence/m15-gap-token-settings-viewport.png`（760×540 窗口视口，已更新为新默认）。
- 实测新默认呈现（760×540 截图）：自动索引卡 meta「每 60 秒」、Stepper 显示「60 秒」、开关开启；数据源卡 meta「4 / 4 启用 · 2 已发现」，四个来源开关均开；DSH 兼容根目录输入仍在；无重叠/横向溢出（Row 行高 34px 沿用）。
- 控件：自动索引 Switch ×1、间隔 Stepper ×1、来源 Switch ×4、来源根目录输入 ×4、DSH 兼容根目录输入 ×1。
- 首轮截图（旧默认 false/300s/dsh-only）已由本轮覆盖；仅默认态离屏截图，未在 mock 中逐个点开关做交互截图。

## 6. 未完成 / 风险 / 需 lead 决策

1. **默认行为与既有行为对齐**：autoIndex 默认 true/60s、四类来源默认 true → 默认回到 M13.4/M14.1 的周期 60s 全源扫描行为；仅当用户显式关开关 / 禁用来源 / 改根目录时行为变化（这正是本轮让键生效的目标）。已有 `settings.json` 中若只有 dsh 条目，其余缺失条目按 true（四源仍开）；若其中显式写了 enabled=false 则保持 false（用户显式意图）。
2. **真实 Tauri 接线未点验**：`app.try_state::<Arc<SettingsStore>>()` + `app.listen(settings:changed)` 与事件循环只经编译验证；单测覆盖纯调度（wait_timeout）与 roots 派生/播种。未在真面板改设置观察下轮扫描。
3. **`token.selectedSource` 仍未消费**（契约行 66「重扫/清理目标来源」无后端动作；面板来源筛选是本地 `?source=`）——保持仅报告，需 lead 决策是否另开任务。
4. **OpenCode rootPath 口径**：storage 根（其下 message/ 与 session/），overview 展示已统一；DEV mock（`mock.ts`，scope 外）仍显示 `.../storage/message`，仅影响纯浏览器预览占位符。
5. **CLI 读盘不跑 v1→v2 迁移**：`configured_roots_from_env()` 直接 `read_settings(settings_path)`；旧 v1 文件缺 token 段时回落新默认（autoIndex true/60s、四源开，与旧行为一致）。GUI 仍先 `migrate::run_at_startup()`。
6. **`TokenSourceSettings` 的派生 Default 仍是 enabled=false**：仅影响反序列化时 `source` 里出现空对象 `{}` 的情况；缺失整个条目在 `apply_settings`/UI 均按 true。
7. 无 commit / push；未跑全量 `cargo t` / `cargo lint` / `pnpm build`（按分工由 lead 收尾统一跑）。
