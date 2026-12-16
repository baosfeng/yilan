# M13.4 · Token 多数据源（Claude Code / Codex / OpenCode）

> 里程碑：[20-对标差距与新里程碑](../20-对标差距与新里程碑.md) M13.4；竞品依据：[03-监控竞品](../research/03-监控竞品.md) B 表（ccusage 20 源 / codeburn 37 源 / vibe-usage ~30 源）。
> 实现契约与来源格式假设：[contract.md](contract.md)。

## 1 结论

- 除 DSH 外接入 **Claude Code、Codex、OpenCode（JSON storage）** 三家；缺目录静默跳过；Cursor 未做（可选）。
- 统一事件仍是 `TokenEvent`，来源编码进 `provider`（`@<source>/<provider>`；DSH 旧数据原样 → `dsh`），所有读写经 `crates/yilan-core/src/token/source.rs::source_of/provider_of` 唯一入口；不改 store schema，旧库无需迁移且重复打开幂等。
- `TokenSnapshot` 新增 `source` / `sources`（来源汇总）；`token_snapshot` / `token_detail` 加可选 `source`；Tauri 旧调用（不传 source）保持兼容。
- CLI `--cli token --json` 新增 `sources` 汇总，`sessions[].source`，CSV 末尾追加 `source`；首次 `--cli token` 在空缓存上做一次**有上限**（256 文件 / 8s / 单文件 64MB）的本地播种，之后只读缓存（`cli:source-seed` 哨兵）。
- 定价：按 `model` 查既有 `pricing.json`。新来源命中（夹具 Codex `deepseek-v4-flash`）照常计价；未命中（`claude-sonnet-4-5` / `claude-opus-4-1`）显式未定价：`TokenSourceRow.cost=null`、`unpriced_requests>0`、`unpriced_models` 列出，UI 显示「—」。
- UI：共享页头（总览 / 分布上方）新增来源切换条「全部 / DSH / Claude Code / Codex / OpenCode」；切来源后快照与二级页同源过滤。

## 2 改动文件（全部在 write scope 内）

| 文件 | 改动 |
|---|---|
| `crates/yilan-core/src/token/source.rs`（新） | `TokenSource`、provider 编解码唯一入口、`TokenSourceRow`、5 条单测 |
| `crates/yilan-core/src/token/sources.rs`（新） | Claude Code / Codex / OpenCode 纯解析器 + ISO-8601 解析 + 12 条单测 |
| `crates/yilan-core/src/token/model.rs` | `TokenSnapshot.source` / `TokenSnapshot.sources` |
| `crates/yilan-core/src/token/aggregate.rs` | `source_rows`、`snapshot_with_source`、Model key 用 `provider_of`、2 条来源聚合单测 |
| `crates/yilan-core/src/token/mod.rs` | 导出新模块与函数 |
| `crates/yilan-token/src/discover.rs` | `SourceRoots::from_home`、Claude / Codex / OpenCode 发现、`discover_all`、`SessionFile{source,cwd_hint}`、缺失目录静默 |
| `crates/yilan-token/src/scan.rs` | `FileScan.source`、`scan_source_file`、`scan_sources_chunk`（按源选择 zstd / JSONL / JSON） |
| `crates/yilan-token/src/plan.rs` / `lib.rs` / `Cargo.toml` | SessionFile 测试补字段；导出；`serde_json` 运行依赖（OpenCode session cwd 预取） |
| `crates/yilan-token/tests/sources.rs`（新） | 隔离 HOME 四家端到端、按源数字、去重、未定价、旧库重开幂等 2 条 |
| `apps/yilan-desktop/src/token/index.rs`（新） | 多源索引编排（发现→增量→并行扫描→写库）；CLI 限时播种 `ensure_seeded` + 哨兵；3 条单测 |
| `apps/yilan-desktop/src/token/mod.rs` | `roots: SourceRoots`；多源 discover/plan/scan；`snapshot(..., source)` 走 `snapshot_with_source`；`detail` 按 source 过滤；初始可用=至少一个源根存在 |
| `apps/yilan-desktop/src/token/commands.rs` | `token_snapshot` / `token_detail` 加可选 `source: Option<String>` |
| `apps/yilan-desktop/src/cli/report.rs` | `TokenReport.sources` / `SourceReport`；`SessionReport.source`、会话按 `(source, session_id)` 分组、providers 去标签；CSV 追加 `source`；`token_report` 首次播种；2 条单测 |
| `ui/src/lib/token/types.ts` / `api.ts` | `TokenSourceRow`、`TokenSnapshot.source/sources`、`sourceLabel`；`tokenSnapshot/tokenDetail` 带 source 参数 |
| `ui/src/lib/token/mock.ts` | `sources` 汇总 + 按来源缩放（含 5h 卡 / 分布成本 / 未定价模型），仅离屏验收用 |
| `ui/src/lib/token/TokenPage.svelte` | 共享页头来源切换条、页头 badge、`?source=` 直达、snapshot/detail 传 source |
| `docs/m13-sources/fixture.py` | 隔离 HOME 夹具生成脚本（Claude / Codex / OpenCode + 空 DB） |
| `docs/m13-sources/cli-token-sources.json` / `.csv` | 真二进制隔离 E2E 输出落盘 |
| `docs/m13-sources/01–04*.png` | 离屏 Vite + headless Chrome 截图 |

## 3 隔离端到端（真二进制 `--cli token --json`）

夹具：`HOME=/tmp/m13-sources-home`，仅 Claude Code（1 个 session 文件：msg_1 重复两行取 output=55、msg_2、user 行、1 行坏 JSON）、Codex（meta + turn_context + 两拍累计 token_count + 1 行重复累计）、OpenCode（1 个 assistant message + 1 个 user message），无 DSH 数据。预建 `~/Library/Application Support/yilan/clipboard.db` 空文件。

```bash
python3 docs/m13-sources/fixture.py /tmp/m13-sources-home
env -u XDG_DATA_HOME HOME=/tmp/m13-sources-home \
  ./target/debug/yilan-desktop --cli token --json > docs/m13-sources/cli-token-sources.json
env -u XDG_DATA_HOME HOME=/tmp/m13-sources-home \
  ./target/debug/yilan-desktop --cli token --csv > docs/m13-sources/cli-token-sources.csv
```

实测输出（exit 0；`docs/m13-sources/cli-token-sources.json`）：

| 来源 | events | requests | uncached_in | output | cache_read | cache_write | priced_events | unpriced_events | cost.total |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| claude-code | 2 | 2 | 200 | 75 | 1800 | 30 | 0 | 2 | 0.0（未定价，UI「—」） |
| codex | 2 | 2 | 200 | 30 | 100 | 0 | 2 | 0 | 0.0000483 |
| opencode | 1 | 1 | 30 | 15 | 50 | 5 | 0 | 1 | 0.0（未定价，UI「—」） |
| **today 合计** | — | **5** | **430** | **120** | **1950** | **35** | 2 | 3 | 0.0000483 |

- 逐位核对：合计 = 三家之和；`events=5`；`sessions` 3 行：`cc-1`(claude-code, providers=[anthropic], cost=null, unpriced_requests=2)、`codex-1`(codex, providers=[openai], cost=0.0000483, unpriced_requests=0)、`ses_1`(opencode, providers=[anthropic], cost=null, unpriced_requests=1)。
- Codex 成本手算：`(200×0.15 + 30×0.6 + 100×0.003) / 1e6 = 48.3e-6 = 0.0000483`（`pricing.json` 的 `deepseek-v4-flash`，说明新来源按模型计价生效）。
- Codex `cache_read=100` 来自两拍：`240/40/20 → 300/100/30`（Δ input 60 全在缓存 → uncached 0、cache_read 60、output 10）；重复累计行 delta=0 被丢弃。
- Claude `output=75` = msg_1 55 + msg_2 20（重复行 output=40 被丢弃）；坏行只计数不中断。
- 未定价：`sources[claude-code].cost.unpriced_models = ["claude-opus-4-1","claude-sonnet-4-5"]`、`priced_events=0`、`unpriced_events=2`；Snapshot 的 `TokenSourceRow.cost=null`、`TokenDistroRow.cost=null`、`sessions[].cost=null`（JSON 里 `cost.total` 只汇总已定价事件，是否未定价看 `priced_events/unpriced_events/unpriced_models`；UI `costValue` 显示「—」而不是 $0）。
- CSV：3 行数据 + 表头，表头为 `session_id,project,cwd,providers,models,requests,uncached_in,output,cache_read,cache_write,total_tokens,cost,currency,unpriced_requests,first_ms,last_ms,source`；未定价 `cost` 列为空白；providers 已去 `@source/` 标签。

### 二次调用只读缓存（证据）

复制已播种的 HOME 到 `/tmp/m13-sources-cache-home`，在 Claude 文件末尾追加一条 `msg_new`（999/999 tokens）后再跑 `--cli token --json`：

- exit 0；`events` 仍为 5，`totals` 与 `sources` 与首次逐字段相等（未重扫、未入库新行）；
- `clipboard.db` mtime 前后相同（`1797434932`）；`token_scan` 5 行 = 4 个夹具文件 + 哨兵 `cli:source-seed`（session_id NULL, size 0）。

播种条件（`apps/yilan-desktop/src/token/index.rs::ensure_seeded`）：DB 文件存在 && `token_event` 0 条 && `token_scan` 0 行 && 至少一个来源根存在；上限 `SEED_MAX_FILES=256` / `SEED_BUDGET=8s` / `SEED_MAX_FILE_BYTES=64MiB`；尝试完必写哨兵。`token_report_with` 不播种（避免单测/库内调用扫真实 HOME）。

## 4 截图（离屏 Vite 1432 + headless Chrome，mock 数据）

窗口 520×620 @2x = 1040×1240；mock 只替换数据来源，字段形状与后端契约一致。

| 文件 | 内容 |
|---|---|
| [01-overview-all.png](01-overview-all.png) | 概览 · 全部来源：切换条 全部(active)/DSH/Claude Code/Codex/OpenCode；badge「全部来源」；成本 $4.15；未定价 1 个模型 |
| [02-overview-claude-code.png](02-overview-claude-code.png) | 概览 · Claude Code：badge「Claude Code」，266M→58.5M tok、6,754→1,486 请求、529 会话，成本「—」，5h 卡成本「—」，未定价 2 个模型 |
| [03-distro-codex.png](03-distro-codex.png) | 分布 · Codex：badge「Codex」，总数 266M→23.9M tok，每行成本「—」，汇总成本「—」 |
| [04-distro-all.png](04-distro-all.png) | 分布 · 全部来源（对照） |

截图参数：`--headless=new --hide-scrollbars --window-size=520,620 --force-device-scale-factor=2 --virtual-time-budget=4000 --user-data-dir=/tmp/...`，URL `http://127.0.0.1:1432/?tab=token[&screen=distro][&source=claude-code]`。

### 布局核对（520×620 视口，@2x 截图）

| 项 | 改前 | 改后 |
|---|---|---|
| 页头下第一行（switch） | 仅「总览 / 分布」Segmented，高 30px | 同一行右侧加 5 个来源 chip；行高仍 30px（`.switch { flex: 0 0 30px }` 未改） |
| 来源 chip | — | 高 20px、字号 9px、圆角 6px；`全部/DSH/Claude Code/Codex/OpenCode` 在 520 宽内单行显示（截图中 x≈220–493 区域）无换行、无滚动条、无与 Segmented 重叠 |
| 页头 badge | 「DSH 会话」 | 「全部来源」/「Claude Code」/「Codex」（随筛选）；会话数随筛选变化（离屏 mock：2,404 → 529 / 216） |
| 内容区高度 | 385px（`.screen`） | 未改；截图底部仍有既有空白（面板 620pt，内容预算 385pt 的既有问题，不是本轮引入） |

## 5 测试与门禁

（本轮新增单测：core 来源编解码 5 + 三家解析 11 + 来源聚合 2；token crate 端到端 2 + 发现 3；desktop 播种 3 + CLI 2 + 初始可用 1。）

| 命令 | 结果 |
|---|---|
| `cargo ck` | exit 0（workspace all targets） |
| `(cargo t > /tmp/m13-sources.log 2>&1; echo exit=$?)` 与 `cargo t` | **exit 0**：18 个测试目标全 ok，**987 passed / 0 failed / 4 ignored** |
| `cd ui && pnpm check` | **exit 0**：0 errors / 0 warnings |
| `cd ui && pnpm test` | **exit 0**：76 tests / 76 pass / 0 fail |
| 本任务 Rust 文件 `rustfmt --edition 2021 --check` | exit 0 |
| `cd ui && pnpm build` | exit 0（✓ built in 796ms） |
| `cargo test -p yilan-core token::` | 76 passed / 0 failed |
| `cargo test -p yilan-token` | 15 lib + 2 sources（+ real_data 1 ignored）；0 failed |
| `cargo test -p yilan-desktop token` | 16 passed / 0 failed |

## 6 未验证 / 未做（不包装成通过）

1. **真实工具数据未验证**：本机 `~/.claude` 只有 `log`、`~/.codex` 不存在、`~/.local/share/opencode` 不存在（`ls` 实测），三家解析只用合成夹具；未对真实 Claude Code / Codex / OpenCode 版本产物做端到端回归。
2. **真实 Tauri 面板的来源切换未点验**：按不抢焦点纪律未在用户实例里操作；切换条仅在离屏 Vite + mock 下截图，真实命令链路由 `cargo test`（核心 → 桌面状态 → CLI）覆盖，未在真面板里点过。
3. **OpenCode 新版 SQLite storage**（`opencode.db`）不支持、未验证；只支持 `storage/message/**/*.json` + `storage/session/**/*.json` 的经典 JSON 布局。
4. **OpenCode `tokens.reasoning` 口径**：当前按「未含在 output 内」另加（`output = output + reasoning`），未用真实数据确认。
5. **Claude Code** 的 sidechain / compact / 多版本 / `<synthetic>` 真实样本未全量回归；去重规则（同 `message.id` 取四桶总量最大）只经合成流式样例验证。**增量重扫边界**：DB 无 message id；若同一 `message.id` 在两次扫描间 usage 继续增长，旧行不会被替换（可能双计）；当前假设 Claude 落盘 usage 已是最终值。
6. **Codex** 累计差分未对真实 rollout 的字段变体（`last_token_usage`、多 model 切换、断点续写）对账；`reasoning_output_tokens` 视为已含在 `output_tokens` 内。
7. **CLI 播种上限**（256 文件 / 8s / 64MB）由常量与逻辑保证，未造 >256 文件、>8s 慢夹具或 >64MB 大文件实测截断；截断后哨兵已写，需等 GUI 后台索引补齐。
8. **真实 DSH 全量数据**未在本轮重扫（不触碰用户真实 HOME / 运行中的实例）；DSH 扫描器、`content_key` 与 model 聚合口径未变，旧库回归由 `legacy_dsh_row_stays_dsh_and_store_migration_is_idempotent` 与既有 yilan-token 测试覆盖。
9. **Cursor** 未接（可选）。
## 7 最终门禁（2026-12-16 23:4x，本任务收尾实测）

| 命令 | exit | 结果 |
|---|---|---|
| `cargo ck` | 0 | workspace all targets 通过（4 个其它模块既有 warning，非本任务） |
| `(cargo t > /tmp/m13-sources.log 2>&1; echo exit=$?)` | 0 | 18 个测试目标：**987 passed / 0 failed / 4 ignored** |
| `cd ui && pnpm check` | 0 | **0 errors / 0 warnings** |
| `cd ui && pnpm test` | 0 | **76 passed / 0 failed** |
| `cd ui && pnpm build` | 0 | ✓ built in 796ms |
| 本任务 14 个 Rust 文件 `rustfmt --edition 2021 --check` | 0 | 干净（`cargo fmt --all -- --check` 仍因其它 agent 未格式化文件为 1，未动 scope 外文件） |

过程说明：中途 `cargo t` 曾因其它并行任务在途失败（yilan-billing 6 条 / desktop billing 1 条 / core pin_store 1 条 / `pnpm check` 11 条），均已由各自 owner 修复后本轮全绿；本任务未修改这些 scope 外文件。未 commit（由 lead 统一提交）。
