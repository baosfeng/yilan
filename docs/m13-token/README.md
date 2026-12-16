# M13.1–13.3 · Token 成本 / 5 小时窗口 / 会话维度与导出

> 交付范围：[20-对标差距与新里程碑](../20-对标差距与新里程碑.md) 的 M13 表 13.1 / 13.2 / 13.3。
> 竞品依据：[03-监控竞品](../research/03-监控竞品.md) P0-2（无成本）、P0-3（无 5h 窗口/burn rate）、P1-8（无会话维度）、P1-9（无导出）。

## 1 三件事各自落在哪

| 任务 | 实现 | 证据 |
|---|---|---|
| 13.1 成本 | `crates/yilan-core/src/token/cost.rs` + `pricing.json` | [pricing.md](pricing.md)、[cost-compare.md](cost-compare.md)（今日 -0.26% / 7 天 -0.06% / 30 天 -0.08%） |
| 13.2 5h 窗口 | `crates/yilan-core/src/token/blocks.rs` | [blocks.md](blocks.md)（手算逐位一致）、[02-5h-block.png](02-5h-block.png) |
| 13.3 会话维度 + 导出 | `TokenDimension::Session`、`--cli token --json/--csv`、分布屏会话维度 | [03-session-export.png](03-session-export.png) |

### 改动文件（全部在 write scope 内）

| 文件 | 改动 |
|---|---|
| `crates/yilan-core/src/token/cost.rs`（新） | 定价表加载 / 合并覆盖 / 四段价计算 / 缓存节省 / 未定价计数 + 11 条单测 |
| `crates/yilan-core/src/token/pricing.json`（新） | 内嵌定价子集（9 个本机模型，6 定价 + 3 显式未定价） |
| `crates/yilan-core/src/token/blocks.rs`（新） | 5h 块 / 逐小时 / burn rate / 预测 + 9 条单测 |
| `crates/yilan-core/src/token/model.rs` | `TokenDimension::Session`；`TokenSnapshot` 加 `cost` / `cost_previous` / `cost_currency` / `unpriced_models` / `blocks`；`TokenDistroRow.cost` |
| `crates/yilan-core/src/token/aggregate.rs` | `snapshot_with(table)`、distro 每行成本、会话维度 key/label、成本与块写入快照 |
| `crates/yilan-core/src/token/detail.rs` | distro 调用传表 |
| `crates/yilan-core/src/token/mod.rs` | 导出新模块与类型 |
| `apps/yilan-desktop/src/cli/report.rs` | `TokenReport` 加 `cost` / `blocks` / `sessions` / `daily`；`token_csv`；覆盖表加载 |
| `apps/yilan-desktop/src/cli/mod.rs` | `--json` / `--csv` flag（lead 授权） |
| `apps/yilan-desktop/src/cli/tests.rs` | 追加 5 条测试，既有断言未改（lead 授权） |
| `apps/yilan-desktop/src/token/mod.rs` | `pricing` 字段 + `load_pricing` + `snapshot_with`（lead 授权 3 行，实际 10 行含测试） |
| `ui/src/lib/token/{types.ts,format.ts,mock.ts,OverviewScreen.svelte,DistroScreen.svelte}` | 成本 / 5h 卡 / 会话维度 / 金额格式化 / mock |
| `ui/src/lib/token/detail/{TrendDetail,HourlyDetail}.svelte` | 修 `.hint` 与 `snip/overlay.css` 全局样式撞名（见第 5 节） |
| `ui/src/lib/token/format.test.ts`（新） | 比率 / 金额 / 时长纯函数单测 7 条（`node --test`） |
| `ui/package.json` | `test` 脚本 glob 从 `src/lib/snip/*.test.ts` 扩到 `src/lib/**/*.test.ts`，`pnpm test` 一把跑 snip + settings + token（39 passed） |

## 2 契约字段（前端 TS 与 Rust 逐字对齐）

`TokenSnapshot` 新增：

```ts
cost: TokenCostTotals | null;        // 窗口成本；无事件 = null，全未定价 = null 由 priced_events/unpriced_events 判别
cost_previous: TokenCostTotals | null;
cost_currency: string;               // "USD"（覆盖表可改成 CNY，本轮不做 UI 切换）
unpriced_models: string[];           // 窗口内没有定价的模型名
blocks: TokenBlockReport;            // 当前 5h 窗口：totals / hours[5] / burn / projected / previous
```

```ts
interface TokenCostTotals { input; output; cache_read; cache_write; total; cache_saved; priced_events; unpriced_events }
interface TokenBlockReport { start_ms; end_ms; label; elapsed_ms; remaining_ms; totals; previous;
  hours: { label; start_ms; usage|null; cost|null }[]; burn_window_ms;
  burn_tokens_per_min|null; burn_cost_per_hour|null; projected_tokens|null; projected_cost|null; unpriced_events }
```

`TokenDimension` 加 `"session"`；`TokenDistroRow` 加 `cost: number | null`。

## 3 CLI

```bash
# 默认输出与 --json 相同：totals / cost / blocks / sessions / daily
./target/debug/yilan-desktop --cli token --json
# 会话维度导出（570 行 + 表头，字段顺序冻结）
./target/debug/yilan-desktop --cli token --csv
```

CSV 表头（`TOKEN_CSV_HEADER`，新增列只能追加在末尾）：

```
session_id,project,cwd,providers,models,requests,uncached_in,output,cache_read,cache_write,total_tokens,cost,currency,unpriced_requests,first_ms,last_ms
```

- 含逗号 / 引号 / 换行的字段加双引号、内部引号翻倍（有单测）；
- `cost` 未定价时为**空白**（不写 0），`currency` 跟定价表走；
- 行序：窗口内用量降序，同量按 `session_id` 升序，保证可复算。

验收脚本：`jq` 或 `python3 -c` 可对 `sessions[].usage` 求和后与 `totals` 对齐（`--json` 的 `sessions` 是近 30 天，`totals.days30` 与之同源）。

## 4 验收命令与结果

| 命令 | 结果 |
|---|---|
| `cargo ck` | exit 0 |
| `cargo t` | exit 0：16 个测试目标全 ok（core 83 passed / desktop 45 / 其余见第 6 节），0 failed |
| `cargo lint` | **exit 0**（曾因 `token/mod.rs` 的 `items after a test module` 红了 1 条，已把 `mod tests` 挪到文件末尾） |
| `cargo fmt --all -- --check` | 本任务的 7 个 Rust 文件已 rustfmt 干净；workspace 仍有其它子任务（ocr / snip / system_alert）的 diff，不属本 scope |
| `cd ui && pnpm test` | exit 0，**39 passed / 0 failed**（snip 3 文件 + settings 2 文件 + token 1 文件全被执行） |
| `cd ui && pnpm check` | exit 0（0 errors / 0 warnings） |
| `cd ui && pnpm build` | exit 0 |
| `cargo run -p yilan-desktop -- --cli token --json` | exit 0，字段齐全（见 [yilan-token-cost.json](yilan-token-cost.json)） |
| `cargo run -p yilan-desktop -- --cli token --csv` | exit 0，570 行 + 表头 |
| 成本对账（ccusage 基准） | 今日 -0.26% / 7 天 -0.06% / 30 天 -0.08%，已闭合日 12-14、12-15 逐位相等 → [cost-compare.md](cost-compare.md) |
| 5h 块手算 | 742 请求 / 1,007,524 输入 / 718,065 输出 / 87,629,824 缓存读 / 11 会话，与 CLI 逐位一致 → [blocks.md](blocks.md) |

## 5 顺带修掉的既有缺陷（会影响本页读数）

`ui/src/lib/snip/overlay.css` 是全局样式（由 `Overlay.svelte` 引入，打进同一份包），里面 `.hint` 是「顶部深色药丸浮条（position:absolute）」、`.stage` 是「覆盖层全屏 absolute 容器」。Token 页的 `.hint`（图表脚注）因此被渲染成挡在页头前的深色药丸，`settings/Row.svelte:61` 早有一行注释记录过这个同名坑。本轮把 token 侧的 `.hint` 改名为 `.foot-hint`（概览 / 趋势 / 按小时三段三处），面板截图里不再有浮条遮挡。

**未动** `.stage` 同名（Token 页的 `.stage` 仍会被 overlay.css 的 absolute 规则命中）；它影响的是 Token 页内容预算与面板留白的取用方式，属于既有布局问题，不在本轮范围，见第 7 节。

## 6 测试

| 层 | 数量 | 内容 |
|---|---|---|
| `yilan-core::token::cost` | 10 | 内嵌表解析、四段价、缓存节省、价目倒挂、未定价计数、覆盖优先 / 换币种 / 坏文件回落、窗口与模型分组 |
| `yilan-core::token::blocks` | 9 | 5h 网格、跨零点标签、块内逐小时、空块、30 分钟 burn、截断、未定价、块衔接 |
| `yilan-desktop::cli` | 12（含新增 5） | flag 解析、cost/blocks/sessions/daily 字段、CSV 表头与转义、覆盖表翻倍、坏覆盖表回落 |
| `yilan-desktop::token` | 2（新） | 覆盖表翻倍 → 面板同款 `snapshot_with` 成本翻倍；坏文件回落内嵌表 |
| `ui/src/lib/token/format.test.ts` | 7（新） | `deltaText` 四档（0→新增 / 0→0「—」/ 正常百分比 / 下降）、零头给倍率、`formatCost` 币种与小额精度、`formatDuration` |

`pnpm test` 的 glob 已扩成 `src/lib/**/*.test.ts`（本次改动 `ui/package.json` 一行），snip / settings / token 三处前端单测一起跑：39 passed / 0 failed。

### 比率显示失真（本轮修）

真机 `docs/m10-overlay/08-panel-token.png` 出现过「较上一周期 ↑ 725195.0%」：上一周期只有 12.4k token、本周期 3.0M，百分比没意义。`deltaText` 现在四档：两边都 0 →「—」；上一周期 0、本周期 > 0 →「新增」；上一周期 > 0 且放大 ≥ 10 倍 → `↑ 242×`（倍率）；其余给百分比。截图 `01-overview-cost.png` 里是正常的「↓ 42.2%」。

## 7 已知限制 / 未验证

| 项 | 状态 |
|---|---|
| GUI 覆盖表生效的**真机面板截图** | 未做：要重启用户正在用的 app 实例才能加载新二进制，按约定不动用户界面；用 `token::tests::override_file_doubles_snapshot_cost`（同一对 `load_pricing_from` + `snapshot_with` 函数）证明翻倍关系 |
| Token 页面板下方留白 | 既有问题：Token 页内容预算 385pt、面板 620pt，`snip/overlay.css` 的 `.stage` 全局规则又叠加影响；本轮未动布局骨架（截图里下半部空白即此，不是新引入） |
| `--csv` 对非 token 命令 | 按「不新增行为」处理：`--csv` 只对 `token` 有语义，其它命令仍输出 JSON（m11-ocr 加子命令时需自行定义） |
| `mimo-v2.5-pro` / `beam` / `deepseek-v4-flash*` 的价目 | 落在 30 天窗外，只有反解价目吻合，**未做当日金额对账**（见 cost-compare.md 第 6 节） |
| 未定价模型真实价目 | 没找到：`deepseek-v4.1-flash-eco` / `…:cloud` / `…expires-on-0910`；按「未定价」显式处理，用户可用覆盖表自补 |
| 币种切换 | 未做（本轮约定只显示 USD `$`，与额度页 CNY 不混排） |

## 8 截图

| 文件 | 内容 |
|---|---|
| [01-overview-cost.png](01-overview-cost.png) | 概览屏：hero「成本 $4.14 · 较上一周期 ↓ 42.2%」、缓存条「节省 $73.48 78.6×」、5h 卡、脚注「未定价 1 个模型」 |
| [02-5h-block.png](02-5h-block.png) | 5h 卡裁切：区间（如 `18:00–23:00`）/ 剩余时长 / 已用（token + $）/ burn（tok·min⁻¹ + $·h⁻¹）/ 预测（token + $）/ 逐小时 18–22 微柱 |
| [03-session-export.png](03-session-export.png) | 分布屏「会话」维度（每行带成本）+ 下方 CLI `--csv` 真实输出前 3 行 |

截图口径：`http://127.0.0.1:1420/?tab=token`（Vite dev + mock 数据，面板 520×620 @2x = 1040×1240，与真机同尺寸）。mock 只替换数据来源，字段形状与后端契约逐字一致（`ui/src/lib/token/mock.ts`）；真实数字见 `--cli token --json` 的落盘 JSON 与 cost-compare.md。
