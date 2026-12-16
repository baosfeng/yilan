# M13.4 Token 多数据源契约（实现口径）

> 范围：DSH（既有）+ Claude Code + Codex + OpenCode 三家新增来源；Cursor 不做（可选）。
> 字段名以本文件为准；与 `docs/10-M4契约.md` 不冲突（仅新增）。

## 1 数据源与根目录

根目录全部从 `HOME` 派生（`SourceRoots::from_home`，不依赖平台层）：

| 来源 | id | 根目录 / 发现规则 | 文件形态 |
|---|---|---|---|
| DSH（既有） | `dsh` | `~/.dsh/sessions/<编码 cwd>/<sessionId>/session[.vN].jsonl.zstd` | zstd 多帧 JSONL |
| Claude Code | `claude-code` | `~/.claude/projects/**/*.jsonl`（≤6 层，含 subagents） | 每行一个 JSON |
| Codex | `codex` | `~/.codex/sessions/**/*.jsonl`（`YYYY/MM/DD/rollout-*.jsonl`） | 每行一个 JSON |
| OpenCode | `opencode` | `$XDG_DATA_HOME/opencode/storage/message/<sessionId>/*.json`（未设 XDG 用 `~/.local/share/opencode/storage`）；cwd 从同 storage 的 `session/**/*.json` 预取 | 单文件单 JSON |

- 目录缺失 / 不可读**静默跳过**（`discover_all` 不返回错误）；找到的文件读失败才记 `ScanError` 并计入 `TokenStatus.error` 的失败文件数。
- 一个来源根存在但其下 0 文件 → 该来源贡献 0 事件，不算错误。
- 发现按 path/size/mtime 增量；`token_scan.path` 仍是唯一键（各家路径天然不重叠）。
- OpenCode 仅支持经典 JSON storage（`storage/message/...`）。**新版 OpenCode 的 SQLite `opencode.db` 不支持**；本机目录若只有 DB，则该来源静默 0 事件（见 README 未验证项）。

## 2 统一事件与 source 编码方案（不改 schema）

统一事件是既有 `TokenEvent`：`session_id, cwd, provider, model, ts_ms, usage{uncached_in, output, cache_read, cache_write}`，四桶互斥。

**约束**：本轮 write scope 不含 `crates/yilan-store`，`token_event` 表没有 `source` 列，且 `TokenEvent` 在 store 内有多处结构体字面量，不能加字段。因此：

- 非 DSH 来源入库时把来源编码进既有 `provider` 列：`@<source>/<provider>`（例：`@claude-code/anthropic`、`@codex/openai`、`@opencode/anthropic`）。
- DSH 旧数据与新增 DSH 数据的 `provider` 保持原样（如 `deepseek-account`），读取时推断为 `dsh`。
- **唯一编解码入口**（`crates/yilan-core/src/token/source.rs`）：`TokenSource::tagged_provider()`、`split_provider()`、`source_of()`、`provider_of()`、`TokenSource::parse_filter()`。聚合、分布、详情、定价、CLI、会话导出一律经这些函数，不在别处手写前缀判断。
- 白名单解码：只有 `@` 开头且 `/` 前是已知 source id 才拆分；未知命名空间与 provider 自带 `@`（`team@example.com`、`@scope/pkg`、`openrouter/@anthropic`）原样归 `dsh`。保留命名空间 `@<已知source>/` 有语义（DSH 实际 provider 未使用该形态）。
- `content_key` 仍按 `session_id ⇥ ts_ms ⇥ provider(编码后) ⇥ model ⇥ 四桶` 计算：不同来源的事件不会互相去重；同一来源重复扫描/多版本文件仍按原规则幂等去重。
- **旧库无需 DDL 迁移**：旧行 provider 原样 → `source_of` 推断 `dsh`；schema 仍为 `yilan-store` 当前版本。重复打开 Store（重复迁移）幂等由 `crates/yilan-token/tests/sources.rs::legacy_dsh_row_stays_dsh_and_store_migration_is_idempotent` 锁死。

### 2.1 将来若 store 给 `token_event` 加 `source` 列怎么迁

1. store 迁移（新 schema 版本）在单事务内：`ALTER TABLE token_event ADD COLUMN source TEXT NOT NULL DEFAULT 'dsh'`；
2. 从编码回填：`UPDATE token_event SET source = CASE WHEN provider LIKE '@claude-code/%' THEN 'claude-code' WHEN provider LIKE '@codex/%' THEN 'codex' WHEN provider LIKE '@opencode/%' THEN 'opencode' ELSE 'dsh' END`；
3. 同一事务去掉标签：`UPDATE token_event SET provider = substr(provider, instr(provider, '/') + 1) WHERE source <> 'dsh' AND provider LIKE '@' || source || '/%'`；
4. `content_key` 若包含 provider 需同步重算（或保留旧 key 不动，仅新增列）；
5. 代码层只改 `source_of` / `provider_of` 两个函数：改为读 `event.source` 列与裸 `event.provider`；其它调用方零改动；迁移完成前可「有列读列、无列回退标签」双读。

## 3 三家来源格式假设与字段映射

### 3.1 Claude Code（`~/.claude/projects/<encoded-cwd>/<session>.jsonl`）

```jsonc
{"cwd":"/p","sessionId":"cc-1","type":"assistant",
 "message":{"id":"msg_1","role":"assistant","model":"claude-sonnet-4-5",
   "usage":{"input_tokens":120,"output_tokens":55,"cache_read_input_tokens":1800,"cache_creation_input_tokens":30}},
 "requestId":"req_1","timestamp":"2026-12-16T12:00:00.000Z"}
```

| 统一字段 | 取值 |
|---|---|
| `uncached_in` | `message.usage.input_tokens` |
| `output` | `message.usage.output_tokens` |
| `cache_read` | `message.usage.cache_read_input_tokens` |
| `cache_write` | `message.usage.cache_creation_input_tokens` |
| `ts_ms` | 顶层 `timestamp` ISO-8601（`Z` / `±HH:MM` / 无时区按 UTC，小数秒截断到毫秒） |
| `session_id` | 事件 `sessionId`，缺省用文件名（去扩展名） |
| `cwd` | 事件 `cwd`（取最近出现值并回填给同文件此前事件）；无则空串 |
| `provider` | 固定 `anthropic`，编码后 `@claude-code/anthropic` |
| `model` | `message.model`；空或 `<synthetic>` 的行跳过 |

- 只认 `type == "assistant"` 且带 `message.usage` 的行；其它合法行计 skipped，不产生 0 事件。
- usage 四桶全 0 → 跳过。坏 JSON / 坏时间 → `bad_lines`，不中断。
- **去重**：同一 `message.id`（缺省回退 `requestId`）重复出现视为流式分块，保留四桶总量最大的一条（覆盖 usage/ts/model）；两者都缺的行不参与去重。实测格式反复出现的 `message.id` 由该规则消歧。
- 未过滤 `isSidechain`（子代理行带 usage 也计入，与总量对齐）；未解析 `type` 其它事件（summary 等忽略）。

### 3.2 Codex（`~/.codex/sessions/YYYY/MM/DD/rollout-*.jsonl`）

```jsonc
{"timestamp":"...","type":"session_meta","payload":{"id":"codex-1","cwd":"/p","model_provider":"openai"}}
{"timestamp":"...","type":"turn_context","payload":{"cwd":"/p","model":"deepseek-v4-flash"}}
{"timestamp":"...","type":"event_msg","payload":{"type":"token_count","info":
  {"total_token_usage":{"input_tokens":240,"cached_input_tokens":40,"output_tokens":20,"reasoning_output_tokens":0,"total_tokens":260}}}}
```

| 统一字段 | 取值 |
|---|---|
| 事件来源 | `event_msg` 且 `payload.type == "token_count"`，`info` 为对象；`info == null` 跳过 |
| 累计量 | `info.total_token_usage`（缺失时回退 `info` 本身）的 `input_tokens / cached_input_tokens / output_tokens` |
| 增量 | 与同文件上一条累计值逐字段相减；若任一字段回退（新会话 / 计数重置）则以当前值为新基线；增量全 0 跳过（重复累计行不重复计） |
| `uncached_in` | `max(0, Δinput − Δcached)`（`cached_input_tokens` 是 input 的子集） |
| `cache_read` | `Δcached_input_tokens` |
| `output` | `Δoutput_tokens`（`reasoning_output_tokens` 视为已含在 output 内，不另加） |
| `cache_write` | 0 |
| `ts_ms` | 顶层 `timestamp` ISO-8601 |
| `session_id` | `session_meta.payload.id`，缺省用文件名（去扩展名） |
| `cwd` | `session_meta.payload.cwd` / `turn_context.payload.cwd` |
| `model` | 最近一条 `turn_context.payload.model`；缺省 `—` |
| `provider` | `session_meta.payload.model_provider`，缺省 `openai`；编码后 `@codex/<provider>` |

- 其它 `type`（response_item / user_message 等）忽略；坏 JSON / 坏时间 → `bad_lines`。
- 不使用 `last_token_usage`；只靠累计差分，兼容重复写入的 token_count。

### 3.3 OpenCode（JSON storage）

```jsonc
// storage/message/<sessionID>/<messageID>.json
{"id":"msg_a","sessionID":"ses_1","role":"assistant","providerID":"anthropic","modelID":"claude-sonnet-4-5",
 "time":{"created":1797163738000,"completed":1797163739000},
 "tokens":{"input":30,"output":10,"reasoning":5,"cache":{"read":50,"write":5}}}
// storage/session/**/<id>.json（cwd 提示）
{"id":"ses_1","directory":"/p"}  // 或 {"id":"ses_1","path":{"cwd":"/p"}}
```

| 统一字段 | 取值 |
|---|---|
| 事件来源 | `role == "assistant"` 且 `tokens` 对象存在；其它角色 / 全 0 跳过 |
| `uncached_in` | `tokens.input` |
| `output` | `tokens.output + tokens.reasoning`（假设 reasoning 未含在 output 内；见未验证项） |
| `cache_read` / `cache_write` | `tokens.cache.read` / `tokens.cache.write` |
| `ts_ms` | `time.completed`，缺省 `time.created`（epoch 毫秒；数字或数字字符串） |
| `session_id` | `sessionID`，缺省父目录名 |
| `cwd` | 消息 `path.cwd` / `path.root`，缺省同 session 的 session JSON `directory` / `path.cwd` / `path.root`，再缺省空串 |
| `model` | `modelID`（缺省 `model.id`；再缺省 `—`） |
| `provider` | `providerID`（缺省 `unknown`）；编码后 `@opencode/<providerID>` |

- 整文件读取并一次 JSON 解析；坏 JSON → `bad_lines`。一个 message 文件最多 1 条事件。
- 新版 SQLite storage 不支持（见 §1）。

## 4 聚合（`crates/yilan-core/src/token/`）

`TokenSnapshot` 新增：

```ts
source?: string;              // "all" | "dsh" | "claude-code" | "codex" | "opencode"（当前筛选）
sources?: TokenSourceRow[];   // 窗口内各来源汇总；始终覆盖全量事件，不受 source 筛选影响
interface TokenSourceRow { source: string; label: string; totals: TokenTotals; sessions: number;
  cost: number | null;        // 该来源已定价事件的金额；全部未定价 → null
  unpriced_requests: number } // 该来源未命中定价表的事件数
```

- `snapshot_with_source(range, dimension, now, events, table, Option<TokenSource>)`：筛选后的事件进入 totals / previous / series / distro / cost / unpriced_models / blocks；`sources` 用全量事件算。`snapshot_with` / `snapshot` 等价于 `None`（全部）。
- `sources` 排序：窗口内 token 总量降序，同量按来源 id 升序；窗口内无事件的来源不出现。
- 分布 `Model` 维度的 key 使用 `provider_of(event)`（去标签后的真实 provider）+ model；`Session` / `Project` 维度不变（会话 id 在不同来源间可能撞 id，CLI 会话导出处用 `(source, session_id)` 分组，快照的 Session 维度键仍只用 session_id）。
- 二级页：桌面 `TokenState::detail` 先按同一 source 过滤事件再调用 core `detail`（core 签名不变）。
- **定价**：仍按 `model` 查 `pricing.json`（与来源无关）。命中按模型计价；未命中显式未定价：`TokenCostTotals.unpriced_events > 0`、`unpriced_models` 列出模型名、`TokenDistroRow.cost = null`、`TokenSourceRow.cost = null`、`cost = None`；UI `costValue` 显示「—」，不写 0。

## 5 Tauri 命令（可选参数，向后兼容）

| 命令 | 入参 | 说明 |
|---|---|---|
| `token_snapshot` | `{ range?, dimension?, source? }` | `source` 缺省 / `all` = 全部；未知值回落全部 |
| `token_detail` | `{ kind, range, bucket?, source? }` | 同 source 过滤；缺省全部 |

`TokenStatus` 不变。`available` 条件改为「数据库可用且至少一个来源根目录存在」；`total_files` 为四源发现文件总数；`error` 只报「数据库不可用 / 所有来源目录都不存在 / N 个文件解码失败」。

## 6 CLI（`--cli token --json` / `--csv`）

`TokenReport` 新增（字段只增不改）：

```jsonc
"sources": [{
  "source": "claude-code", "label": "Claude Code", "events": 2,
  "totals": { "today": TokenTotals, "days7": TokenTotals, "days30": TokenTotals },
  "cost": { "currency": "USD", "captured_at": ..., "today": TokenCostTotals, "days7": ..., "days30": ...,
             "unpriced_models": ["claude-sonnet-4-5", ...], "override_error": null }
}]
```

- `sources` 只列近 30 天加载窗口内有事件的来源，排序同快照；`events` 为近 30 天该来源事件数。
- `sessions[].source`（新增）与 `sessions[].providers`（现在是去标签后的真实 provider，如 `anthropic`）。会话分组键改为 `(source, session_id)`。
- CSV 表头在末尾追加 `source`（既有列顺序不变）：`...,last_ms,source`；`cost` 未定价仍为空白。
- **首次播种**：`token_report`（CLI 入口）在「DB 文件已存在 + `token_event` 0 条 + `token_scan` 无任何行 + 至少一个来源目录存在」时做一次索引；有上限：最多 `256` 个文件、墙钟 `8s`、单文件 ≤ `64 MB`（超限跳过）；结束后必写 `token_scan.path = "cli:source-seed"` 哨兵。**第二次调用一定只读缓存**（表非空 / 有 mark 直接跳过播种）。`token_report_with`（单测 / 内部）不播种。GUI `token_rebuild` 清空两表后，下次 CLI 可再播种一次。
- 播种超时/截断时可能只入库部分数据，仍写哨兵（不会每次 CLI 重试）；完整索引交给 GUI 后台线程。

## 7 UI（`ui/src/lib/token/`）

- `TokenPage` 共享页头新增来源切换条（位于「总览/分布」同一行右侧）：`全部 / DSH / Claude Code / Codex / OpenCode`（有数据的来源来自 `snapshot.sources`，当前选中若窗口内无数据仍保留 chip）。
- 点击 chip：`source` 状态切换 → `tokenSnapshot(range, dimension, source)`；若二级页打开则返回主屏；二级页 `tokenDetail(kind, range, bucket, source)` 同源过滤；切范围/维度保持当前 source。
- 页头 badge 显示当前来源（全部 → `全部来源`），`?source=<id>` 可在离屏截图直达；未知值回落 `all`。
- 概览 / 分布两屏的数字、图表、5h 卡、未定价提示全部来自筛选后快照；`source` 仅影响统计口径，不改样本数据（mock 按固定份额缩放，仅用于离屏验收）。
- mock：`mockSnapshot(range, dimension, source)` 返回 `sources` 汇总与筛选后的快照（DSH 设为已定价、其余来源演示未定价 → 成本「—」）。

## 8 测试清单（核心流程 / 关键分支）

| 层 | 文件 | 覆盖 |
|---|---|---|
| core 来源编解码 | `crates/yilan-core/src/token/source.rs` | 旧 DSH 归 dsh、`@claude-code/anthropic` 拆分、provider 自带 `@` 不误拆、未知命名空间归 dsh、filter 白名单、空 provider 回落 |
| core 解析 | `crates/yilan-core/src/token/sources.rs` | ISO 时间（Z/偏移/小数/非法/日期越界）、Claude 正常/去重取最大/坏行/缺字段/合成模型/零用量/坏时间、Codex 累计差分/cached 子是 input/重复行/计数重置/info=null/缺 turn_context、OpenCode 正常/user 跳过/坏 JSON/缺 time/零 tokens/created 回退 |
| core 聚合 | `crates/yilan-core/src/token/aggregate.rs` | 来源汇总行、按来源筛选、sources 不受筛选影响、Model key 去标签、未定价 `cost=None/unpriced_requests`、窗口外不计 |
| token crate 发现/扫描 | `crates/yilan-token/src/discover.rs`、`scan.rs`、`plan.rs` | DSH 原有测试保留；Claude/Codex 递归发现、OpenCode session cwd hint、缺失根静默、多源并行扫描 |
| token crate 端到端 | `crates/yilan-token/tests/sources.rs` | 隔离 HOME 四家夹具（含坏行/repeated id/累计两拍）→ 扫描 → Store → 快照；按源数字逐位断言；未定价/已定价；筛选后 sources 仍全量；二次扫描去重 0；旧库重开幂等 + 旧 DSH 行归 dsh |
| desktop 播种 | `apps/yilan-desktop/src/token/index.rs`（tests） | 隔离 HOME 首次播种一次→二次走缓存；0 事件也写哨兵；缺 DB/缺来源不播种 |
| desktop CLI | `apps/yilan-desktop/src/cli/report.rs`（tests） | sources 分组与 label、会话来源/providers 去标签、未定价透传、CSV 追加 source、空来源不出现 |
| 隔离 E2E | `docs/m13-sources/fixture.py` + `cli-token-sources.json` | 真二进制 `--cli token --json`：5 事件 / 5 请求 / 430 uncached / 120 output / 1950 cache_read / 35 cache_write；三家来源逐位相等；二次调用走缓存 |
| UI 截图 | `docs/m13-sources/01–04*.png` | 520×620@2x（1040×1240）离屏 mock：全部 / Claude Code 概览、Codex 分布 |

## 9 未验证 / 限制（不包装成通过）

1. **真实工具数据未验证**：本机没有 Claude Code / Codex / OpenCode 的会话数据（`~/.claude` 仅 `log`、`~/.codex` 不存在、`~/.local/share/opencode` 不存在），三家格式全部按公开文档/样例做夹具验证；未对真实版本产物回归。
2. **真实 Tauri 面板里的切换未点验**：来源切换条只在离屏 Vite + mock 下截图（1040×1240）；真面板 + 真后端未在用户实例（不抢焦点）里点过，只用单测覆盖命令/状态层。
3. **OpenCode 新版 SQLite storage** 未支持、未验证；`tokens.reasoning` 是否已含在 `output` 内未经真实数据确认（当前按另加计，口径见 §3.3）。
4. **Claude Code 的 sidechain / 多版本 message 去重策略**只按最小样例验证（同 message.id 取四桶总量最大）；真实流式写入顺序 / `<synthetic>` / compact 行未全量回归。
5. **Codex 累计差分**未对真实 rollout 的 `last_token_usage` / 多 model 切换 / 断点续写做端到端对账；假设同一文件累计只增或重置。
6. **CLI 播种上限内截断**只由常量与逻辑保证，未造 >256 文件或 >8s 的慢夹具实测墙钟；未验证超大文件（>64MB）跳过行为。
7. **Cursor** 未接（可选来源）。
8. 真实 DSH 2548 文件数据未在本轮重扫（不触碰用户真实 HOME / 实例）；DSH 扫描器与 model 编码未改，旧库回归见 `yilan-token` 既有测试与隔离夹具。
9. **增量重扫边界**：`token_event` 无 message id，`INSERT OR IGNORE` 只按 content_key 去重。Codex 的每条差值事件 key 稳定（累计差分可重放）、OpenCode 文件不可变、DSH 事件追加稳定；但 Claude 同一 `message.id` 若在两次扫描之间 usage 继续增长，旧行不会被替换（会出现两行）。当前假设 Claude 落盘的 usage 已是该消息最终值（重复行同为最终值，取最大仅作同文件兜底），未用真实流式写入过程验证。