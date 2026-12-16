# 13.2 5 小时滚动窗口 / burn rate / 预测

> 落地：`crates/yilan-core/src/token/blocks.rs`（纯函数 + 8 条单测）；UI 是概览屏的「5h 窗口」卡；CLI 在 `--cli token --json` 的 `blocks` 字段。

## 1 口径

| 项 | 口径 |
|---|---|
| 块边界 | 本地时间（UTC+8）**整点对齐的固定 5h 网格**：`floor((ts + 8h) / 5h) * 5h − 8h` |
| 每块长度 | 5 小时（`BLOCK_MS = 5 * 3600_000`） |
| 无数据 | 一律 `null`（小时格无事件、整块无事件、无 burn rate），不补 0 |
| 已用 | 块内（半开区间 `[start, end)`）四桶合计 + 请求数 + 去重会话数 + 金额 |
| burn rate | `近 30 分钟 token / 覆盖分钟数`；块刚开始不足 30 分钟时窗口**截断到块起点**，分母用实际覆盖时长 |
| 每小时金额 | `近 30 分钟金额 / 覆盖小时数`（窗口内无可定价事件 → `null`） |
| 预测 | `已用 + burn 速率 × 剩余分钟数`（剩余 = `end − now`，到 0 为止） |
| 预测金额 | `块内已定价金额 + $/h × 剩余小时数`（块内无可定价事件 → `null`） |

**块起点为什么逐日漂移**：24h 不是 5h 的整数倍，固定网格必然每天错位（实测 2026-12-13 20:08 落在 `20:00–次日 01:00`，次日同一时刻就是另一组边界）。这是「整点对齐 + 每块 5h」的必然结果，卡片上直接写全 `18:00–23:00` 这种区间，不留歧义。

## 2 与 ccusage `blocks` 的区别（不要照着对标）

实测 `npx ccusage@latest dsh blocks --json` **对 DSH 直接不支持**：

```
$ npx -y ccusage@latest dsh blocks --json ; echo exit=$?
The "blocks" report is only available for Claude Code usage.
Use "ccusage dsh daily" for DeepSeek Harness usage reports.
exit=2
```

原因：ccusage 的 5h 块是 **Claude 订阅的计费窗口**（从首条消息起算的会话计费块）。DSH 是 API 计费、没有这个窗口，所以我们做的是**通用的滚动 5h 观察窗**：固定网格、只用于「这一刻 5 小时内我用了多少 / 还能不能用多久」，不代表任何计费口径。

## 3 手算对照（2026-12-16 21:12 实测，与页面 / CLI 逐位一致）

块：`18:00–23:00`（start_ms=1797415200000, end_ms=1797433200000）。手算命令：

```bash
sqlite3 ~/Library/Application\ Support/yilan/clipboard.db \
  'select count(*), sum(uncached_in), sum(output), sum(cache_read), sum(cache_write), count(distinct session_id)
   from token_event where ts_ms>=1797415200000 and ts_ms<1797433200000;'
```

| 项 | SQLite 手算 | CLI / 页面 `blocks` | 一致 |
|---|---|---|---|
| 请求数 | 742 | 742 | ✅ |
| 未缓存输入 | 1,007,524 | 1,007,524 | ✅ |
| 输出 | 718,065 | 718,065 | ✅ |
| 缓存读 | 87,629,824 | 87,629,824 | ✅ |
| 缓存写 | 0 | 0 | ✅ |
| 去重会话 | 11 | 11 | ✅ |

逐小时（`select count(*), sum(uncached_in), sum(output), sum(cache_read) ... and ts_ms>=小时起点`）：

| 小时格 | SQLite 手算（req/未缓存/输出/缓存读） | CLI |
|---|---|---|
| 18:00 | 空 | `null` |
| 19:00 | 空 | `null` |
| 20:00 | 523 / 820,178 / 496,947 / 48,042,240 | 同左 |
| 21:00 | 219 / 187,346 / 221,118 / 39,587,584 | 同左 |
| 22:00 | 空 | `null` |

### burn rate 与预测

同一时刻 `burn_window_ms = 1,800,000`（整 30 分钟，块已过 3h10m）：

```bash
sqlite3 ... 'select sum(uncached_in+output+cache_read+cache_write) from token_event
  where ts_ms>=<now-1800000> and ts_ms<<now>;'
```

- 手算：84,442,217 token ÷ 30 min = **2,814,740.567 token/min**，CLI 输出 `2814740.567` —— 逐位一致；
- 预测：`已用 115,377,375 + 2,814,740.567 × 剩余 109.7 min = 398,237,302.2`，与 CLI `projected_tokens` 一致（这条数据里 burn 速率被打满，是因为采样时本机有 5 个并行 agent 会话在写）。

## 4 边界单测（`cargo test -p yilan-core token::blocks`）

| 用例 | 断言 |
|---|---|
| `block_start_is_local_five_hour_grid` | 起点整点对齐、能被 5h 整除、同一块内任意时刻起点一致 |
| `block_label_marks_next_day_when_crossing_midnight` | 跨零点标「次日」，`20:00–次日 01:00` / `05:00–10:00` |
| `report_sums_current_block_and_each_hour` | 块内合计 + 逐小时分桶；上一块只进 `previous`，下一块完全不计 |
| `empty_block_keeps_none_for_rates_and_projection` | 空块：合计 0、成本 `null`、burn / 预测全 `null` |
| `burn_rate_only_covers_last_thirty_minutes` | 35 分钟前的事件计入块合计但**不进** burn rate；$/h 与预测公式逐项对数 |
| `block_with_data_but_no_recent_traffic_has_no_burn_rate` | 块内有数据但近 30 分钟无流量 → burn 与预测 None（不补 0） |
| `burn_window_is_clipped_to_block_start` | 块开始 5 分钟时，取样窗口截断为 5 分钟，分母跟着变 |
| `unpriced_models_do_not_inflate_block_cost` | 未定价事件只计 token / 请求数，不进成本 |
| `blocks_tile_without_gaps_and_drift_by_day` | 相邻块首尾相接；块起点逐日漂移（口径说明） |
