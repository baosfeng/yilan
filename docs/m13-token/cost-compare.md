# 13.1 成本对照（ccusage 基准，2026-12-16 实测）

> 结论：**今日 / 7 天 / 30 天成本误差全部 < 1%**（-0.26% / -0.06% / -0.08%），已闭合日 12-14、12-15 金额逐位相等。
> 采样口径：先等本机索引把 `token_scan.scanned_at` 追到 4s 内（实测落后 1.7s），再跑 ccusage（ccusage 起止 21:21:38.699 → 21:21:46.529），随后跑我们的 CLI（21:21:47.088）。

## 1 命令（可直接复现）

```bash
# 基准：ccusage 读的是 ~/.dsh/sessions 原始会话文件
HTTPS_PROXY=http://127.0.0.1:7890 CCUSAGE_TELEMETRY_DISABLED=1 npx -y ccusage@latest dsh daily --json > /tmp/ccusage-doc.json

# 我们的：CLI 读 SQLite 索引（GUI 每 60s 扫一次，采样前先等扫描追平）
./target/debug/yilan-desktop --cli token --json > /tmp/yilan-doc.json

# 逐项对比（脚本即本文档生成器）
python3 docs/m13-token/compare.py
```

原始 JSON 已落盘：`ccusage-daily-7d.json`（ccusage 最近 7 天切片，含 modelBreakdowns）、`yilan-token-cost.json`（我们的 totals / cost / blocks / daily 切片）。

## 2 逐日对照

| 日期 | ccusage 成本 (USD) | 我们的成本 | 金额差 | ccusage tokens | 我们的 tokens | token 差 |
|---|---|---|---|---|---|---|
| 2026-12-10 | 0.000000 | — | — | 0 | 0 | 0.000% |
| 2026-12-11 | 0.000000 | — | — | 0 | 0 | 0.000% |
| 2026-12-12 | 0.000000 | — | — | 0 | 0 | 0.000% |
| 2026-12-13 | 13.021863 | 13.016924 | -0.038% | 738394001 | 738036314 | -0.048% |
| 2026-12-14 | 1.821491 | 1.821491 | +0.000% | 173428552 | 173428552 | 0.000% |
| 2026-12-15 | 0.007148 | 0.007148 | +0.000% | 23256 | 23256 | 0.000% |
| 2026-12-16 | 2.227070 | 2.221299 | -0.259% | 132225922 | 131540180 | -0.519% |

## 3 三个窗口

| 窗口 | ccusage | 我们的 | 误差 |
|---|---|---|---|
| 今日 | 2.227070 | 2.221299 | -0.259% |
| 近 7 天 | 17.077572 | 17.066862 | -0.063% |
| 近 30 天 | 199.947991 | 199.789307 | -0.079% |

**单位价一致性**（排除实时增量后的定价核对）：今日每百万 token 成本 ccusage 0.01684 USD、我们 0.01689 USD，差 +0.261%。

## 4 差额来源（都验过，不是定价错）

1. **今日 token 差 -0.519%**：ccusage 直读会话文件，我们的 SQLite 索引每 60s 才追一次；采样时索引落后约 1.7s、ccusage 又跑了 8s，期间本机 5 个并行 agent 会话还在写入（实测这条差值是纯增量）。
2. **12-13 差 -0.048% token**：索引按 `content_key`（session+ts+provider+model+四桶）去重，同一会话的 v3/v4 两代文件重复行会被合掉；ccusage 按消息计。金额差 -0.038% 同源。
3. **12-14 / 12-15 逐位相等**（0.000000）：闭合日没有增量与去重差异，说明定价与聚合口径完全一致。

## 5 定价来源与一个坑

ccusage v20.1.3 对 DSH 会话的取价**不稳定**：同一份数据、间隔 17 分钟的两次运行，`deepseek-v4.1-flash` 分别按 models.dev 的 `liquid`(0.0868/0.21/0.007) 与 `dashscope`(0.3/1.2/0.006) 计算，12-13 当天金额从 6.937104 变成 13.021863。
原因：models.dev 同一模型 id 有多家 provider 报价，ccusage 的选择随运行变化（它没有钉住 provider）。

我们的处理：定价表取**官方条目**（`dashscope/deepseek-v4.1-flash` = LiteLLM 同值、`models.dev#deepseek` = deepseek-flash），并在 `pricing.md` 里逐条写明 source；这样与 ccusage 的那次 `dashscope` 解析完全对齐（12-14 逐位相等就是证据）。

## 6 未验证

- `mimo-v2.5-pro`（最近出现 2026-09-15，30 天窗外）与 `beam`（2026-11-09）没有落在可对照窗口内，只有反解出来的价目吻合，**没做当日金额对账**。
- `deepseek-v4-flash` / `deepseek-v4-flash-vision-exp` 同样在窗外，按 LiteLLM/models.dev 官方条目落价，未对账。
- 未定价模型（`deepseek-v4.1-flash-eco`、`…:cloud`、`…expires-on-0910`）在 ccusage 侧记 0、我们记「未定价不计入」，两边金额因此一致，但**没有找到它们的真实价目**。
