# DeepSeek 平台用量接入 · 验收

> 验收人：lead · 触发：用户提供真实凭据与两个端点

## 端点实测

| 端点 | 结果 |
|---|---|
| `/usage/by_api_key/amount` | 200；`bucket=86400`（天桶）；`models=[deepseek-flash]`；两个 api_key（company / home） |
| `/usage/by_api_key/cost` | 200；`data[].currency=CNY`；`cost` 是字符串金额 |
| 7 天跨度 | `biz_code=1 INVALID_PARAM`；6 天可用 |
| 今天 | `{"detail":[{"loc":"query.end"}]}` —— 只能查已结算的历史日 |
| 连续请求 | 429 + HTML「Request Blocked」（WAF 风控，非接口限流） |
| `/api/v0/users|user|account/balance` | 全 404 —— 平台没有余额端点 |
| `api.deepseek.com/user/balance` | 401 —— 该 token 不是 API Key |

## 用量键（实测）

| 平台字段 | 我们的字段 |
|---|---|
| `PROMPT_CACHE_MISS_TOKEN` | `uncached_in` |
| `PROMPT_CACHE_HIT_TOKEN` | `cache_read` |
| `RESPONSE_TOKEN` | `output` |
| `REQUEST` | `requests` |
| `FUNCTION_CALL`（tool-fetch / tool-search） | `other`（工具调用，绝不混进请求数） |
| `cost.biz_data.data[].series[].buckets[].cost` | `balance.purchased`（按币种，不跨币种相加） |

## 真机验收（真实凭据）

窗口 `1796572800 → 1797177600`（近 7 天，不含今日）：

```
未缓存输入 48,161   缓存读 534,912   输出 12,008   请求 30
工具调用 417（FUNCTION_CALL）
合计 token 595,081   缓存命中率 91.74%
花费 CNY 0.18962548
按 key：company 28 请求（缓存读 534,912）  home 2 请求（缓存读 0）
```

`cargo test -p yilan-desktop --lib deepseek_platform_matches_real_baseline -- --ignored` **exit 0**，与独立 Python 基线逐项一致（0 误差）。

## 实现

- `crates/yilan-billing/src/providers/deepseek_platform.rs`：amount + cost 纯函数解码。
- `providers/deepseek.rs`：`sk-` → 余额模式；其它 → 平台模式；凭据支持 `token=…; cookie=…` 两段。
- `http.rs`：平台请求 15s + 必需 header；429 且响应为 HTML → `rate_limited`（文案提示补 cookie）。
- `kinds.rs`：`supports_usage` 按认证类型动态给；平台模式刷新间隔 ≥300s。
- 窗口 `platform-usage`：`remaining=None`（用量不是额度，不编造百分比），`badge` 写调用数，标题「近 7 天（不含今日）」。

## 未验证

1. **UI 截图**：取证时屏幕已锁定（`screencapture` 全黑，`extrema (0,0)`），未能取到真实数据下的额度页画面。数据链路已由真机测试证明，UI 渲染沿用 M5 已验证的五态组件。
2. **cookie 过期 / 单段 token 被 WAF 拦**：无长期观察，按单测构造的 429 HTML 分支覆盖。
3. **多币种**：只有 CNY 样本，USD 分支按单测覆盖。

## 安全

真实 token / cookie 只用于本次实测，**未写入代码、测试、文档、打包产物**；测试从环境变量读取，打印时只输出长度。
