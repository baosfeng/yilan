# M16.3 · Token 定价覆盖与刷新（sys-price）契约

> 范围：LiteLLM 全量价目快照内嵌 + 三层查表 + 24h 运行时缓存刷新 + `--cli token --offline`。
> 纯逻辑（解析 / 归一 / 合并 / 查表）在 `yilan-core::token::{cost,litellm}`；缓存落盘与 HTTP 在 `apps/yilan-desktop/src/token/pricing.rs`；未改 UI。

## 1 数据源与内嵌物

- 上游：LiteLLM `model_prices_and_context_window.json`（MIT），仓库 `BerriAI/litellm`。
- 内嵌：`crates/yilan-core/src/token/pricing.litellm.min.json.gz`（gzip，约 58KB；全量 7548 条中保留 5153 条有 input+output 数值价目的条目，字段仅 `input_cost_per_token / output_cost_per_token / cache_read_input_token_cost / cache_creation_input_token_cost / litellm_provider`）。
- 许可证：`crates/yilan-core/src/token/LITELLM_LICENSE.txt`（上游 LICENSE 原文：enterprise 目录另许可，其余 MIT）。
- 内嵌快照抓取时间常量：`litellm::EMBEDDED_CAPTURED_MS = 1797425593016`（2026-12-16，来自本机 ccusage HTTP 缓存的真实快照，ETag `W/"ec099410…"`）。本轮 7890 代理与直连均不可用，未能抓取 2026-12-18 最新；运行时刷新成功会以缓存最新价覆盖。
- 更新脚本：`scripts/update-litellm-pricing.py <raw.json> <out.gz>`（字段精简 + gzip -9 固定 mtime）；每次更新同步改 `EMBEDDED_CAPTURED_MS`。
- 旧 9 个本机模型口径固定在 `pricing.json` 的 `models`（6 个有价）与 `unpriced`（3 个显式无价），单位 USD / 百万 token。

## 2 查表优先级（单一规则，可复核）

1. **用户覆盖** `token-pricing.json`：模型全名（trim + 小写，不剥前缀）精确命中；可换币种、可给旧无价模型定价。
2. **本机钉值** `pricing.json`：旧 9 个 id 的旧口径固定（`deepseek-flash` 0.15 而非 LiteLLM 裸条目 0.3；`mimo-v2.5-pro` 0.8571 而非 novita 0.522）。钉值优先于远端/内嵌快照，保证旧成本逐位不变；用户覆盖仍可改写。
3. **显式 unpriced**：`pricing.json.unpriced` 的 id 查表返回 `None`（即使快照后缀可命中，也不定价）；被用户覆盖命中后移除。
4. **远端缓存快照**（`pricing.litellm.json`，来源 `cache`）> **内嵌快照**（来源 `embedded`）。

快照别名规则（`litellm::Snapshot::get`）：
- 键统一 trim + 小写，去掉开头的 `models/`；
- 先精确命中完整键；再对含 `/` 的查询逐段去掉左侧前缀后精确命中；
- 裸 id 无精确条目时查后缀索引：候选按「厂商直营 provider 优先（openai/anthropic/gemini/deepseek/dashscope/xai/mistral/cohere/groq）→ 层级少 → 键短 → 字典序小」选唯一一条；
- 没有可用价目 → `None`（调用方计 `unpriced_events`，不按 0 求和）。

`PriceTable` 元信息：`source() -> "embedded" | "cache"`、`last_updated_ms() -> Option<i64>`（内嵌 = 抓取时间常量，缓存 = 文件 mtime）、`snapshot_model_count()`、`pinned_count()`、`snapshot_error()`。

## 3 运行时缓存与刷新

- 缓存文件：`<config_dir>/yilan/pricing.litellm.json`（macOS `~/Library/Application Support/yilan/pricing.litellm.json`），内容为 LiteLLM 原始 JSON；先写同目录临时文件再 rename。
- TTL：`cost::SNAPSHOT_TTL_MS = 24h`。文件 mtime 距今 `< 24h` 且解析成功 → 直接用缓存（`source=cache`），不发请求。
- 缺失 / 过期 / 解析失败 → 拉取 `https://raw.githubusercontent.com/BerriAI/litellm/main/model_prices_and_context_window.json`（`yilan-billing` HTTP 客户端：rustls + 代理探测 + 单请求 8s 超时）；解析成功且非空 → 原子写缓存并使用；失败或非法 JSON → 回落内嵌快照（`source=embedded`）且不报错、不写坏缓存。
- 过期缓存 + 刷新失败 → 按契约回落内嵌（不采用过期缓存）；下次调用会再尝试刷新。
- CLI `--cli token --offline`：跳过缓存与网络，强制内嵌快照，用户覆盖仍生效。默认 `--cli token` 走缓存/刷新路径。
- GUI：启动先同步读「新鲜缓存或内嵌 + 覆盖」，再 `spawn_blocking` 按同一规则刷新；表发生变化时替换 `TokenState.pricing` 并发 `yilan://token-updated`。刷新失败只打一行 stderr 日志，不影响面板。
- CLI 报告 `cost` 新增 `pricing_source`、`pricing_updated_ms`、`snapshot_models`（serde default，旧 JSON 兼容）。

## 4 失败 / 边界

- 内嵌 gzip 解压失败：`embedded()` 回落空快照（仅钉值 + 覆盖可用），不 panic。
- 缓存 JSON 非对象 / 空 / 无有效条目：视为无效，`snapshot_error` 记录原因并回落内嵌。
- 价目字段非数值 / 负数 / 非有限：该条忽略；缺 input 或 output 的条目不进入快照。
- `cache_read` / `cache_write` 缺失 → `None`（按 input 同价，沿用旧口径）；显式 0 保留为 0。
- 覆盖表损坏：沿用旧行为回落钉值+内嵌快照，`override_error` 记录原话。

## 5 未做 / 未验证

- UI 展示（设置/关于显示来源与上次刷新时间、立即刷新按钮）：后置，未改任何 `.svelte` / `types.ts` / `defaults.ts`；CLI JSON 已可复核来源与时间。
- 未新增设置键 / store 迁移（不涉及 schema）。
- 实时联网刷新本轮未在真机验证（代理 7890 与直连均失败）；成功/失败/过期/离线分支由注入 fetcher 的桌面端单测覆盖。
- 内嵌快照不是 2026-12-18 最新（见 §1）；金额对照基于 2026-12-16 快照。

## 6 落地清单（本轮）

- 新增：`crates/yilan-core/src/token/litellm.rs`、`pricing.litellm.min.json.gz`、`LITELLM_LICENSE.txt`、`apps/yilan-desktop/src/token/pricing.rs`、`scripts/update-litellm-pricing.py`、`docs/m16/sys-price.md`。
- 修改：`crates/yilan-core/src/token/{cost.rs,mod.rs}`、`crates/yilan-core/Cargo.toml`（`flate2`）、`apps/yilan-desktop/src/token/mod.rs`、`apps/yilan-desktop/src/cli/{mod.rs,report.rs,tests.rs}`。
- 旧测试更新（行为变化，非放水）：全量快照生效后 `claude-sonnet-4-5` 由未定价变为可定价（10 in + 5 out = 0.000105 USD），`claude-opus-4-1` 仍无裸条目、保持未定价；相应更新 `token/aggregate.rs`、`yilan-token/tests/sources.rs`、`cli/report.rs` 的旧断言。`embedded_table_parses_*` 的 `model_count == 6` 改为 `pinned_count == 6` + `snapshot_model_count >= 5000`。
- 新增测试：core `legacy_local_model_prices_are_unchanged`、`embedded_snapshot_prices_three_non_local_models`、`override_beats_cache_and_cache_beats_embedded_but_pins_win`、`invalid_cached_snapshot_falls_back_to_embedded`、`litellm::tests::*`；desktop `token::pricing::tests::*` 6 条（新鲜缓存不拉取、过期刷新写缓存、offline 强制内嵌、失败回落、非法快照不缓存、缓存/回落下覆盖仍生效）；CLI `token_offline_flag_is_token_only_and_defaults_false` + 报告来源字段断言。
- 未改 UI / 设置键 / store schema；pnpm 门禁不适用。

## 7 验收命令


```
cargo ck
cargo test -p yilan-core token
cargo test -p yilan-token
cargo test -p yilan-desktop token
cargo lint
cargo fmt --all -- --check
```
