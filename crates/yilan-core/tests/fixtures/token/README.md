# Token 新来源 fixtures（M16.4）

来源：ccusage 仓库 `https://github.com/ccusage/ccusage` 的 main 分支源码（经 7890 代理，2026-12-18 抓取；npm `ccusage@20.1.3`）。
对应适配器：`rust/adapters/gemini/src/parser.rs`（loader.rs 中的 JSONL 用例）、`rust/adapters/copilot/src/parser/session_state.rs`、`rust/adapters/openclaw/src/parser.rs`（loader.rs 中的 JSONL 用例）。
格式本身没有 version 字段：以抓取日期的 ccusage main 为准；若上游格式演进，以适配器源码为准并更新此目录与 `docs/m16/m164-token-sources.md`。

| 文件 | 模拟的上游形态 | 关键断言 |
|---|---|---|
| `gemini/session-2026-12-13.json` | Gemini CLI 整文件会话 JSON（`messages[]`，`type:"gemini"`） | 两条用量；cached 与 total 的 overlap 归一；thoughts 并入 output；tool 并入 input；非 gemini 消息跳过 |
| `gemini/session-2026-12-13.jsonl` | Gemini CLI JSONL（会话头 + 逐条 `type:"gemini"`） | 同 id 后一条替换前一条；缺 model 沿用当前 model；缺 token 桶为 0 |
| `copilot/events.jsonl` | Copilot CLI `session-state/<id>/events.jsonl` | `session.usage_record` 收据；`accounting.sourceSessionId+sequence` 跨文件去重；模型去 `-1m`/`-1m-internal`；shutdown 累计快照不消费 |
| `openclaw/abc.jsonl` | OpenClaw `agents/main/sessions/abc.jsonl` | `model_change` 更新 model/provider；message usage 四桶；重复 id 只计一次；缺 usage 的 user 消息跳过 |

数据均为按上游字段结构自造的 fixture，**不是真实用户数据**。