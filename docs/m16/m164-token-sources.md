# M16.4 · Token 数据源补齐（token-sources）契约

> 范围：`docs/research/06` S9 —— 在既有 dsh / claude-code / codex / opencode 四源之上补 **Gemini CLI / GitHub Copilot CLI / OpenClaw** 三源，并接入发现、扫描、聚合定价、`--cli token`、索引与 Token 设置页。
> 纯逻辑在 `yilan-core::token`，IO 在 `yilan-token`，设置键 / 枚举在 `yilan-core::settings2`，桌面仅做根目录映射；store schema **不变**（当前 LATEST_SCHEMA_VERSION=10）。

## 1 上游取证（ccusage，7890 代理，2026-12-18）

- 仓库：`https://github.com/ccusage/ccusage`（main；npm `ccusage@20.1.3` 同日抓取）。
- 源码：`rust/adapters/gemini/{README.md,src/{lib,paths,loader,parser}.rs}`、`rust/adapters/copilot/{README.md,src/{lib,paths,loader,parser,parser/session_state}.rs}`、`rust/adapters/openclaw/{README.md,src/{lib,paths,loader,parser,sqlite}.rs}`，经 `https://gh-proxy.com/https://raw.githubusercontent.com/...` 抓取。
- 取证记录：三源在 ccusage 的 descriptor id / 名称分别是 `gemini` / `Gemini CLI`、`copilot` / `GitHub Copilot CLI`、`openclaw` / `OpenClaw`；`crates/yilan-core/tests/fixtures/token/README.md` 记录 fixture 来源与上游格式假设。文件格式本身无版本字段，以 ccusage 2026-12-18 main 源码为准。
- 本机未安装这三款工具、也无其数据目录：所有验证基于 ccusage 源码格式与自造 fixtures，**真实本机数据未验证**。

## 2 数据源与发现契约

| 来源 | id | label | 默认根目录（`SourceRoots::from_home`） | 发现规则 | 文件形态 |
|---|---|---|---|---|---|
| Gemini CLI | `gemini` | `Gemini CLI` | `~/.gemini/tmp` | 递归 ≤6 层，`*.json` 与 `*.jsonl`（与 ccusage 一致：不要求 tmp/chats 路径段） | JSONL（会话头 + `type:"gemini"` 记录）或整文件 JSON（`messages[]` / 单记录 / `stats` 汇总） |
| GitHub Copilot CLI | `copilot` | `GitHub Copilot CLI` | `~/.copilot` | `<root>/session-state/<session-id>/events.jsonl`（仅一层 session 目录） | JSONL：`session.usage_record` 每次调用收据 |
| OpenClaw | `openclaw` | `OpenClaw` | `~/.openclaw` | 递归 ≤6 层，`*.jsonl` 及归档 `*.jsonl.deleted.*` / `*.jsonl.reset.*`（与 ccusage `is_openclaw_session_file` 一致） | JSONL：`model_change` / `message(role=assistant, usage)` 等 |

- 目录缺失 / 不可读静默跳过；一个来源根存在但 0 文件 → 0 事件，不报错；没有任何来源根 → 空表。
- 新根字段：`SourceRoots.{gemini,copilot,openclaw}: Option<PathBuf>`；`present()` 顺序按 `TokenSource::ALL`（dsh, claude-code, codex, opencode, gemini, copilot, openclaw）。
- 设置覆写：`apply_settings` 对三源同样认 `token.source.<id>.enabled`（缺失按 true）与 `token.source.<id>.rootPath`（非空替换默认根）；`gemini` 的 rootPath 即 ccusage 的 `GEMINI_DATA_DIR` 语义（递归根），`copilot` / `openclaw` 分别是 `COPILOT_HOME` / `OPENCLAW_DIR` 语义。
- 未接管的目录：Copilot OTEL（`~/.copilot/otel/**/*.jsonl` 与 `COPILOT_OTEL_FILE_EXPORTER_PATH`）、OpenClaw SQLite（`agents/*/agent/openclaw-agent.sqlite`）、OpenClaw 旧别名目录（`~/.clawdbot` / `~/.moltbot` / `~/.moldbot`）见 §7 未做项。

## 3 统一事件与编码（不改 schema）

沿用 `docs/m13-sources/contract.md`：非 DSH 来源 provider 编码为 `@<source>/<provider>`；`content_key` 仍由 `(session_id, ts_ms, provider, model, 四桶)` 决定。新增三源映射：

| 来源 | provider（编码后） | model |
|---|---|---|
| Gemini CLI | `@gemini/google` | 记录 `model`（整文件 `stats.models` 用键名；都缺为 `unknown`） |
| GitHub Copilot CLI | `@copilot/github` | `usage.model` 去掉内部后缀 `-1m-internal` / `-1m`（ccusage `normalize_copilot_model` 同口径） |
| OpenClaw | `@openclaw/<provider>`（`message.provider` → 最近一次 `model_change` 的 provider → `unknown`） | `message.modelId` → `message.model` → 最近一次 `model_change` 的 modelId/model → `unknown` |

所有事件 `cwd = ""`（三源记录不含 cwd；不伪造），`session_id` 取值见下。

### 3.1 Gemini CLI 字段映射（对齐 ccusage `gemini/src/parser.rs`）

- JSONL：首行会话头 `{"sessionId","projectHash","startTime"}`；用量行 `{"id","timestamp","type":"gemini","model","tokens":{...}}`。`sessionId` / `session_id` 更新会话；`model` 更新当前模型（用量行缺 model 时沿用）。`type != "gemini"` 的行（含 `stats` 汇总行）计入 `skipped_lines`，不产生事件。
- 整文件 JSON：`messages[]` 中仅 `type=="gemini"`；或顶层 `type=="gemini"` 单记录；或 `stats`（或 `result.stats`）里的 `models.<model>.tokens` / 直接 `tokens`（按模型各一条）。
- `tokens` 键别名：input=`input|prompt|input_tokens|prompt_tokens`，output=`output|candidates|output_tokens|candidates_tokens`，cached=`cached|cached_tokens`，thoughts=`thoughts|reasoning|thoughts_tokens|reasoning_tokens`，tool=`tool|tool_tokens`，total=`total|total_tokens`；非数值 / 负数按 0，浮点截断。
- 映射：`cache_read = cached`；**直接记录**用 ccusage `normalize_session_input`：若 `cached>0` 且 `total == input+output+thoughts+tool` 且 `total != 该值+cached`，则 `uncached_in = input - min(input,cached)`，否则 `uncached_in = input`；**stats 汇总**用 `subtract_cached_overlap_tokens`：`uncached_in = input - min(input,cached)`。两种都把 `tool` 并入输入（`uncached_in += tool`）。`cache_write = 0`。
- 本项目 `TokenUsage` 无单独 reasoning 桶：`thoughts` 并入 `output`（保证 total 不丢；文档明确此口径差异，金额按 output 计）。
- 时间：JSONL 只认记录自己的 `timestamp` / `created_at`（无 fallback）；整文件 JSON 的 `messages[]` 可用记录时间或会话 `startTime` / `lastUpdated`（再退文件 mtime）；单记录 / stats 退文件 mtime。无有效时间计入 `bad_lines` 并跳过。
- 去重：JSONL 同一记录 `id` 重复出现 → 原位替换为后一条（ccusage `direct_event_indexes` 同口径），计入 `skipped_lines`；无 `id` 的不去重（由 store `content_key` 兜底）。
- 缺 model / `tokens` / 全 0 用量 → `skipped_lines`，不产生假 0 事件。

### 3.2 GitHub Copilot CLI 字段映射（对齐 ccusage `copilot/src/parser/session_state.rs`，最小子集）

- 发现仅 `~/.copilot/session-state/<session-id>/events.jsonl`；session 兜底 id = 目录名。
- 只消费 `type == "session.usage_record"` 的事件（每次模型调用一条收据）：`data.usage` 为对象，字段 `model`、`inputTokens`、`outputTokens`、`cacheReadTokens`、`cacheWriteTokens`、`reasoningTokens`、`copilotUsage.totalNanoAiu`、`accounting.{sourceSessionId,sequence}`、`apiCallId`、`serviceRequestId`。
- 映射：`cache_read = cacheReadTokens`，`cache_write = cacheWriteTokens`，`output = outputTokens`（ccusage 说明 session-state 的 reasoning 已包含在 output 里，故不再加），`uncached_in = inputTokens - min(inputTokens, cache_read + cache_write)`（Copilot 的 input 含缓存读写，ccusage 同口径）。`cache_write` 保留独立桶（与 Claude 相同；Gemini 为 0）。
- `session_id`：`accounting.sourceSessionId` 非空时用它（收据可能被复制到 resume 后的文件；用它才能让 store `content_key` 跨文件去重），否则文件所在 session 目录名。
- 去重键：有 `accounting.sourceSessionId` 且 `sequence > 0` → `acct:<source>:<sequence>`（跨文件唯一，重复计 `skipped_lines`）；否则事件 `id`（文件内）；否则行号。
- 时间：事件顶层 `timestamp` ISO-8601（`Z` / `±HH:MM`）；缺失 / 无效计入 `bad_lines` 并跳过。
- 全 0 用量（`inputTokens+outputTokens+cacheRead+cacheWrite==0`）跳过计入 `skipped_lines`（ccusage 把无 token 收据仍算一次请求；本项目 `TokenEvent` 无独立请求字段、现有解析器也不产 0 事件，故按「不塞假 0」收敛，记为差异）。
- `session.shutdown` / `session.usage_checkpoint` 的累计 `modelMetrics` **不消费**（计入 `skipped_lines`）：它们是累计快照，若没有跨文件、按 (session, model) 差值 + 收据水位对账，会与 usage_record 重复计数；本轮只取无重叠的逐调用收据，见 §7。

### 3.3 OpenClaw 字段映射（对齐 ccusage `openclaw/src/parser.rs`，最小子集）

- 发现递归 `*.jsonl` 及归档 `*.jsonl.deleted.*` / `*.jsonl.reset.*`；session 兜底 id = 文件名截到第一个 `.jsonl`（如 `abc.jsonl.reset.2026-...` → `abc`）。
- `type == "model_change"`，或 `type == "custom" && customType == "model-snapshot"`：读取 `data.{modelId,model,provider}`（无 `data` 时读顶层）更新当前 model / provider；不产事件。
- `type == "message"` 且 `message.role == "assistant"` 且有 `message.usage`：`usage.{input,output,cacheRead,cacheWrite,totalTokens,cost.total}`。
- 映射：`uncached_in = usage.input`，`output = usage.output`，`cache_read = usage.cacheRead`，`cache_write = usage.cacheWrite`（与 ccusage 一致；ccusage `TokenUsageRaw` 中 input 与 cache 分列，不互相减）。`usage.totalTokens` 只用于跳过全 0（不落库为额外桶）。cost 字段不消费（本项目统一走 PriceTable 定价，不采用上游记录的美元）；`cost.total` 保留在 fixture 中说明来源格式。
- 时间：`message.timestamp` → 顶层 `timestamp`（数字 epoch 毫秒或 ISO-8601 字符串）；缺失 / 无效计入 `bad_lines` 并跳过。
- 去重：事件 `id`（顶层 `id`）文件内重复 → 跳过；另有与 store 同源的 `content_key` 文件内去重（重复行计入 `skipped_lines`）。跨文件重复由 store 兜底。
- 全 0 用量（`input+output+cacheRead+cacheWrite == 0` 且 `totalTokens == 0`）→ `skipped_lines`，不产生假 0 事件。

## 4 设置键与枚举（schema 不变）

| 键 / 枚举 | 变更 |
|---|---|
| `token.source.<id>.enabled` / `token.source.<id>.rootPath` | 通配键路径不变；`<id>` 白名单新增 `gemini` / `copilot` / `openclaw`；默认 enabled=true、rootPath=`""` |
| `TokenSettings::default().source` | 7 条：dsh、claude-code、codex、opencode、gemini、copilot、openclaw（均 enabled=true） |
| `crates/yilan-core/src/settings2/services.rs::TOKEN_SOURCES` | `token.selectedSource` 白名单扩容为 8 项：all + 7 源 id |
| `crates/yilan-core/src/settings2/keys/table.rs::TOKEN_SOURCES` | 同步 8 项（`token.selectedSource` 枚举） |
| `crates/yilan-core/src/token/source.rs::TokenSource::ALL` | 7 项；`as_str` = `gemini` / `copilot` / `openclaw`；`label` = `Gemini CLI` / `GitHub Copilot CLI` / `OpenClaw` |
| `parse` 别名 | `gemini|gemini-cli|gemini_cli`；`copilot|copilot-cli|github-copilot|github-copilot-cli`；`openclaw|open-claw`（白名单，未知返回 None） |
| UI `TOKEN_SOURCE_IDS` / `TOKEN_SOURCE_FILTERS` / `SOURCE_LABEL` | 同步 7 个来源 id |
| `ui/src/lib/settings/{defaults,mock}.ts` | 默认 token.source 加 3 条；设置页 mock overview 加 3 个来源目录（`~/.gemini/tmp`、`~/.copilot`、`~/.openclaw`）；Token 面板 mock 来源切分 / sourceLabel 同步 |
| store schema | 不变（LATEST_SCHEMA_VERSION=10）；无迁移、无新列 |

`--cli token --json` 的 `sources[]` 由现有 `source_rows()` 按 `source_of(event)` 分组自动带出新源（含 `source` / `label` / `totals` / `sessions` / `cost` / `unpriced_requests`），`sessions[].source` 与 `--csv` 的 `source` 列同样自动带出。`token.selectedSource` 与 `?source=` 白名单同步接受新 id。

## 5 实现落点

- 枚举 / 编码：`crates/yilan-core/src/token/source.rs:14-83`（`TokenSource` 7 个变体、`ALL`、`as_str` / `label` / `parse` 白名单）。
- 解析器（纯逻辑）：`crates/yilan-core/src/token/sources_more.rs:154` `GeminiParser`（JSONL）、`:240` `parse_gemini_document`（整文件 JSON）、`:373` `CopilotParser`、`:482` `OpenClawParser`；单测 `:623-840` 共 8 条；`crates/yilan-core/src/token/mod.rs:14,36-40` 注册与导出。`sources.rs` 既有 helper 改为 `pub(crate)`（`:29-60`）。
- fixtures：`crates/yilan-core/tests/fixtures/token/{README.md,gemini/session-2026-12-13.{json,jsonl},copilot/events.jsonl,openclaw/abc.jsonl}`（由 `:623-` 单测 `include_str!` 读取）。
- 发现：`crates/yilan-token/src/discover.rs:52-84`（`SourceRoots.{gemini,copilot,openclaw}` + `from_home`）、`:89-110` `present()`、`:147-177` `apply_settings`；`:335` `discover_gemini`、`:354` `discover_copilot`、`:409` `discover_openclaw`（含 `is_openclaw_session_file` 归档规则）、`:469` `discover_all`；`crates/yilan-token/src/lib.rs:9-14` 导出。
- 扫描：`crates/yilan-token/src/scan.rs:161-186` 新 `PlainParser` 分支与来源分派、`:188-231` JSONL 逐行解析、`:233-240` `scan_gemini_document_file`（整文件 JSON + mtime fallback）。
- 端到端：`crates/yilan-token/tests/sources.rs` `seven_sources_scan_into_store_and_snapshot_filters_by_source`（夹具 `:77-223`，断言 7 家 / 9 事件 / 二次扫描 0 新增）。
- 设置：`crates/yilan-core/src/settings2/services.rs:10-19`（`TOKEN_SOURCES` 8 项）、`:182-205`（默认 7 条 source）、单测 `:444-479`；`crates/yilan-core/src/settings2/keys/table.rs:31-40`（同白名单，键行 67/68 不变）。
- 桌面：`apps/yilan-desktop/src/settings/commands.rs:263-287` `token_source_dirs` 增加三源根映射（单测 `:528` 断言顺序与目录）；`apps/yilan-desktop/src/token/{index.rs:26,41,mod.rs:279,392}` 仅注释 / 缺源提示文案。
- UI：`ui/src/lib/settings/token_api.ts:8-16`（`TOKEN_SOURCE_IDS`）、`ui/src/lib/settings/defaults.ts:63-71,158-170`（默认 7 源）、`ui/src/lib/settings/mock.ts:68-77`（overview 三源）、`ui/src/lib/token/sourceFilter.ts:4-14`（过滤器 8 项）、`ui/src/lib/token/types.ts:262-272`（`SOURCE_LABEL`）、`ui/src/lib/token/mock.ts:400-411`（mock 来源切分，份额和 1）；测试 `ui/src/lib/settings/token_api.test.ts`、`ui/src/lib/token/sourceFilter.test.ts` 更新为 7 源 / 8 过滤器值。
- 设置页 `ui/src/lib/settings/pages/TokenPage.svelte` 无需改结构：来源卡由 overview.sources 驱动，三源自动出现（开关 / rootPath 走既有 `token.source.<id>.*`）。
- 文档：本文件；`docs/m13-sources/contract.md` 保持旧四源历史契约不改（本文件为增量）。

## 6 验收命令与真实输出

所有命令在 worktree `/Users/bsfeng/IdeaProjects/look-wt-m164-token-sources`（分支 `m164/token-sources`）执行，日志在 `/tmp/m164-*.log`（不进仓库）：

| 命令 | 真实退出码 / 输出 |
|---|---|
| `cargo ck` | exit 0 |
| `cargo test -p yilan-core token` | exit 0；`test result: ok. 103 passed; 0 failed; 0 ignored`（含 `sources_more` 8 条） |
| `cargo test -p yilan-core settings2` | exit 0；`test result: ok. 109 passed; 0 failed` |
| `cargo test -p yilan-token` | exit 0；unit 20 passed；integration `tests/sources.rs` 2 passed（real_data 1 ignored）；0 failed |
| `cargo test -p yilan-desktop token` | exit 0；28 passed, 0 failed |
| `cargo test -p yilan-desktop settings` | exit 0；27 passed, 0 failed（含 `token_source_dirs_include_all_seven_sources_in_order`） |
| `cargo test -p yilan-desktop cli` | exit 0；48 passed, 0 failed |
| `cargo fmt --all -- --check` | exit 0 |
| `cargo lint` | exit 0（`Finished dev profile ... in 7.55s`，0 warning/error 行） |
| `cargo build -p yilan-desktop` | exit 0（CLI smoke 用二进制） |
| `pnpm --dir ui check` | exit 0；`svelte-check found 0 errors and 0 warnings` |
| `pnpm --dir ui test` | exit 0；`tests 125 / pass 125 / fail 0` |
| `pnpm --dir ui build` | exit 0；`✓ built in 844ms` |
| CLI smoke（临时 HOME） | exit 0；见下 |

CLI smoke（临时 `HOME`，内放三源 fixture、`~/Library/Application Support/yilan/clipboard.db` 空库触发首次播种；OpenClaw fixture 的毫秒时间戳在临时副本里替换为「当前 - 1h」，因为 `--cli token` 只加载近 30 天；临时目录随后删除）：

```
HOME=$TMP ./target/debug/yilan-desktop --cli token --offline --json
→ exit=0, available=true, events=5
source openclaw | OpenClaw | events 1 | requests 1 | usage {uncached_in:1660, output:55, cache_read:108928, cache_write:20}
source copilot  | GitHub Copilot CLI | events 2 | requests 2 | usage {uncached_in:650, output:212, cache_read:300, cache_write:50}
source gemini   | Gemini CLI | events 2 | requests 2 | usage {uncached_in:62, output:42, cache_read:40, cache_write:0}
session sources: ['copilot', 'gemini', 'openclaw']
```

（copilot 2 = receipt-1 + receipt-2，复制件与 shutdown 不计；gemini 2 = 同 id 后一条替换 + g-2；openclaw 1 = 重复 id 只计一次。`--csv` 的 `source` 列由同一 `session_rows` 生成，未单独跑 CSV smoke。）


## 7 未做 / 未验证

- **未验证**：本机未安装 Gemini CLI / GitHub Copilot CLI / OpenClaw，真实用户数据（含真实格式演进）未跑；未验证 `--cli token --json` 对真实三源数据的金额与 ccusage `daily --json` 误差（验收要求对同一 fixture 由两侧解析可复核；本轮只以 ccusage 源码口径造 fixture）。
- **未做**：Copilot OTEL JSONL 来源解析与收据 ↔ span 对账；Copilot `session.shutdown` / `session.usage_checkpoint` 累计区间差分与收据水位对账；Copilot 记录成本 `totalNanoAiu` 入账；Copilot 无 token 收据的 request 计数；Copilot 缺 model / session 的 trace 回填。
- **未做**：OpenClaw SQLite `agents/*/agent/openclaw-agent.sqlite` transcript_events（格式见 ccusage `openclaw/src/sqlite.rs`）；OpenClaw 旧目录别名 `~/.clawdbot` / `~/.moltbot` / `~/.moldbot`；OpenClaw 记录美元成本入账。
- **未做**：Gemini 整文件 JSONL 里的 `stats` 汇总行（只消费 `type:"gemini"` 逐条记录）；Gemini 对 `stats` 与直接事件的去重；Gemini 多根 `GEMINI_DATA_DIR` 逗号列表（本项目设置是单 rootPath）；Gemini 读取 `logs.json` prompt 数组（ccusage 也忽略）。
- 设置页面：来源卡由后端 `TokenSource::ALL` 驱动，三源自动出现；未新增独立页面 / 新样式。真实桌面 GUI 截图验收未做（未启动 app）。
- 未修改 `docs/28`、`docs/29`、`README`、`docs/03`、`docs/20`（由 lead 统一回写）。
