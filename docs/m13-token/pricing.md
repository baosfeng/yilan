# 13.1 定价表与成本口径

> 落地：`crates/yilan-core/src/token/pricing.json`（内嵌表）+ `crates/yilan-core/src/token/cost.rs`（纯函数 + 覆盖表）。
> 验收：`cargo test -p yilan-core token::cost` 11 条；成本对账见 [cost-compare.md](cost-compare.md)（今日 -0.26% / 7 天 -0.06% / 30 天 -0.08%）。

## 1 单位与四段价

- **USD / 百万 token**，与 LiteLLM `model_prices_and_context_window.json` 的 per-token 口径同义（×1e6）；结果直接是金额浮点，UI 默认显示 `$`。
- 四段：`input`（未缓存输入）、`output`、`cache_read`、`cache_write`；某段为 `null` 时**按 input 价计**（LiteLLM 的约定），避免缺价被当作 0 白送。
- 成本 = 四段分别乘价再求和；**缓存节省金额** = `cache_read token × (input 价 − cache_read 价)`，价目倒挂时取 0（不出负节省）。
- 本轮不做币种切换：面板与 CLI 都按定价表声明的币种显示（内嵌表 `USD`），与额度页的 CNY **不混排**。换算留到后续里程碑。

## 2 内嵌表（只留本机出现过的 9 个模型 id）

| 模型 | provider | input | output | cache_read | 来源 |
|---|---|---|---|---|---|
| `deepseek-v4.1-flash` | dashscope | 0.3 | 1.2 | 0.006 | `litellm:dashscope/deepseek-v4.1-flash` / `models.dev#dashscope`（两者同值） |
| `deepseek-flash` | deepseek | 0.15 | 0.6 | 0.003 | `models.dev#deepseek`（ccusage 实测取此值；LiteLLM 裸条目为 0.3/1.2/0.006） |
| `deepseek-v4-flash` | deepseek | 0.15 | 0.6 | 0.003 | `models.dev#deepseek`，30 天外、未对账 |
| `deepseek-v4-flash-vision-exp` | deepseek | 0.15 | 0.6 | 0.003 | 同上 |
| `mimo-v2.5-pro` | adzuki | 0.8571 | 1.7143 | 0.0071 | `models.dev#adzuki`（LiteLLM 只有 `novita/xiaomimimo/…` = 0.522/1.044/0.0043） |
| `beam` | edenai | 0.25 | 1.0 | 0.05 | `models.dev#edenai`（LiteLLM `nebius/reflection/beam` 同值） |

`cache_write` 六条全为 `null`（按 input 价计）：DSH 事件流的 `cacheWriteTokens` 目前恒为 0，写价不影响任何金额。

### 为什么表里的值不是「LiteLLM 裸 id 那一行」

- LiteLLM 里 DSH 托管的模型**几乎没有裸 id 条目**，只有带厂商前缀的（`dashscope/…`、`novita/…`、`nebius/reflection/…`），必须选一条；
- ccusage v20.1.3 自己取的是 models.dev（其二进制里同时嵌了 LiteLLM 与 models.dev 两个 URL），但**同一模型多 provider 报价时它的选择不稳定**：同一份数据间隔 17 分钟跑两次，`deepseek-v4.1-flash` 分别按 `liquid`(0.0868/0.21/0.007) 与 `dashscope`(0.3/1.2/0.006) 计，12-13 当天金额 6.937104 → 13.021863；
- 所以本表按「**官方 / 与 ccusage 实测一致**」取一条，并把出处写进每条 `source`，让「选哪条」这件事可复核，而不是随上游变化。实测证据：以 `dashscope` 价复算 12-14 当天金额 1.821491，与 ccusage 逐位相等。

## 3 未定价模型是显式状态（不是 0）

显式登记在 `pricing.json` 的 `unpriced` 里：

- `deepseek-v4.1-flash-eco`
- `deepseek-v4.1-flash:cloud`
- `deepseek-v4.1-flash-expires-on-0910`

行为：

- `PriceTable::cost()` 查不到 → 返回 `None`，事件计入 `unpriced_events`，**金额不计入合计**（绝不按 0 求和）；
- 窗口内全部事件都未定价时，`cost.total` 仍是 0 但 `priced_events == 0 && unpriced_events > 0`，UI 显示「—」而不是 `$0.00`；
- `TokenSnapshot.unpriced_models` 列出窗口内未定价的模型名，概览屏脚注单列「未定价 N 个模型」，`--cli token --json` 的 `cost.unpriced_models` 同源；
- ccusage 对这三个 id 也记 0，因此两边金额仍可比（对账里这三个模型的事件数计入 `unpriced_events`）。

## 4 本地覆盖表（优先级：文件命中即覆盖内嵌值）

路径：`<config_dir>/yilan/token-pricing.json`，macOS 即 `~/Library/Application Support/yilan/token-pricing.json`。**缺省不创建**（不写空文件、不建目录）。

格式与内嵌表同构，可只写要改的模型（逐模型覆盖，不整表替换）：

```json
{
  "currency": "CNY",
  "models": {
    "deepseek-v4.1-flash": { "input": 2.2, "output": 8.8, "cache_read": 0.22 },
    "deepseek-v4.1-flash-eco": { "input": 0.05, "output": 0.2 }
  }
}
```

- 覆盖表写了 `currency` 就换币种（如议价后用 CNY），没写则沿用内嵌的 `USD`；
- 命中覆盖表的模型从 `unpriced` 清单里移除（原本没定价的模型因此可以被定价）；
- 覆盖文件损坏（JSON 解析失败）→ **回落内嵌表**并把原因记进 `cost.override_error`，不静默把成本算成 0；
- 单测覆盖：`override_shadows_embedded_and_can_price_unknown_model`、`override_can_switch_currency_and_bad_json_is_error`、`load_reads_override_file_and_records_corruption`；CLI 端到端：`token_report_override_file_shadows_embedded_price`。

**GUI 接线（已生效）**：`apps/yilan-desktop/src/token/mod.rs` 启动时 `PriceTable::load(<config_dir>/yilan/token-pricing.json)` 读一次存进 `TokenState.pricing`，面板取数走 `snapshot_with(..., &self.pricing)`（不放进程内全局表，避免测试里的全局初始化顺序问题）。覆盖表损坏时打一行日志 `yilan: 定价覆盖表未生效 …` 并回落内嵌表。

验证（同一对函数即面板数据路径）：

- `cargo test -p yilan-desktop token::tests::override_file_doubles_snapshot_cost`：同一份 1M 未缓存输入事件，内嵌表成本 0.15 → 覆盖表（input 改成 0.3，2 倍）后 **0.30**，断言 `doubled == base * 2`；临时目录用完即删。
- `cargo test -p yilan-desktop token::tests::corrupt_override_falls_back_to_embedded`：覆盖文件写坏 → `override_error` 有值、金额回到内嵌表的 0.15。
- `cargo test -p yilan-desktop cli::tests::token_report_override_file_shadows_embedded_price`：CLI 端到端同样翻倍（0.15 → 1.0），并验证坏文件回落。

**未做**：真机面板截图证明（需要重启用户正在使用的 app 实例，按约定不动用户界面；用上面同一对函数的单测代替，覆盖表→成本翻倍的关系已在函数级证死）。

## 5 取不到价时怎么办（口径统一）

- 未定价模型：`null` + 计数（见第 3 节）；
- 定价表解析失败（内嵌表被改坏）：`PriceTable::embedded()` 回落空表 → 所有模型都变成未定价，UI 显示「—」并在 `override_error`/日志里能看出原因；
- 没有事件：`snapshot.cost` 为 `null`（不是 0），UI 显示「—」。
