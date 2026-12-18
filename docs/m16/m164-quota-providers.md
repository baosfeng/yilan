# M16.4 · 额度 provider 补齐（Amp / Antigravity 实时 / Devin / Muse Code）契约

> 范围：`docs/research/06-M16-监控深挖.md` S11。补 Amp、Devin、Muse Code 三家 HTTP provider + 把既有 `gemini`（Antigravity，`agy usage --json` 离线解码）升级为**实时执行本机 CLI**。
> 不变：凭据仍走 `enc:v1`；实例/合并卡/pace/告警沿用既有模型，不新增设置键、不改 store schema（LATEST_SCHEMA_VERSION 仍为 10）。
> provider 数：`KINDS` 13 → **16**。Antigravity 复用既有冻结 id `gemini`（标题仍为 `Gemini (Antigravity)`），**不新增 `antigravity` 重复 kind**——原来的 `gemini` 就是 OpenUsage 的 Antigravity provider（`agy usage --json` 五个 bucket），S11 的「实时」= 真正拉起 `agy`。

## 1 数据源与证据

上游：OpenUsage 菜单栏版 `robinebers/openusage` @ `main`（2026-12-18 通过本机 7890 代理用 GitHub contents API 读取；`raw.githubusercontent.com` 被 SSL 重置，改走 api.github.com）。

| provider | OpenUsage 源码（证据 URL） | 认证 / 请求 | 响应字段 → 我们的映射 |
|---|---|---|---|
| Amp | https://github.com/robinebers/openusage/blob/main/Sources/OpenUsage/Providers/Amp/AmpUsageClient.swift 、 `AmpUsageMapper.swift` | `POST https://ampcode.com/api/internal?userDisplayBalanceInfo`，`Authorization: Bearer <access token>`，`Accept: application/json`，body `{"method":"userDisplayBalanceInfo","params":{}}` | `result.displayText`（纯文本，去掉 `**`）：`Amp <plan> Tier: agent usage $<left> of $<limit> remaining ...` → `amp-agent`；`orb usage <left>h of <limit>h` → `amp-orb-hours`；`period YYYY-MM-DD to YYYY-MM-DD` → 重置日（UTC 00:00）与 window 时长；`Amp Free: <pct>% remaining` 或 `$<left>/$<limit> remaining` → `amp-free`；`Individual credits: $<n> remaining` → `Balance.purchased`（USD） |
| Antigravity | https://github.com/robinebers/openusage/blob/main/Sources/OpenUsage/Providers/Antigravity/AntigravityCLI.swift 、 `AntigravityUsageMapper.swift` | 本机 `agy usage --json`（30s 超时）；可执行文件按 OpenUsage 候选顺序查找：`$HOME/.local/bin/agy`、`/opt/homebrew/bin/agy`、`/usr/local/bin/agy`、`$HOME/.local/share/mise/installs/antigravity-cli/{global,latest}/agy`；环境加 `AGY_CLI_DISABLE_AUTO_UPDATE=true`，继承用户 HOME 以复用其登录态 | 既有 5 bucket 解码不变（`gemini.rs`）：`command.data.groups[].buckets[]` 的 `id/window/remaining_fraction/reset_time` |
| Devin | https://github.com/robinebers/openusage/blob/main/Sources/OpenUsage/Providers/Devin/DevinUsageClient.swift 、 `DevinUsageMapper.swift` 、 `DevinLogin.swift` | `POST https://server.codeium.com/exa.seat_management_pb.SeatManagementService/GetUserStatus`，`Connect-Protocol-Version: 1`，`Content-Type: application/json`；body `{"metadata":{"apiKey":"<token>","ideName":"devin","ideVersion":"1.108.2","extensionName":"devin","extensionVersion":"1.108.2","locale":"en"}}`；凭据未带 `devin-session-token$` 前缀时自动补（与 OpenUsage 登录一致） | `userStatus.planStatus.dailyQuotaRemainingPercent` / `dailyQuotaResetAtUnix`（epoch 秒）→ `devin-daily`；`weeklyQuotaRemainingPercent` / `weeklyQuotaResetAtUnix` → `devin-weekly`；`hideDailyQuota == true` 时只出 `devin-weekly`（有 weekly 用 weekly；否则用 daily 的比例、去掉 reset）；`overageBalanceMicros` → `Balance.purchased`（USD，`max(0,micros)/1e6`） |
| Muse Code | https://github.com/robinebers/openusage/blob/main/Sources/OpenUsage/Providers/Muse/MuseUsageClient.swift 、 `MuseUsageMapper.swift` | `POST https://api.meta.ai/muse-code/key`，`Authorization: Bearer <token>`，`Accept: application/json`，`x-api-version: 1.0.0`，body `{"onboard":false}` | `is_subs_active=false` → 无订阅；`subs_usage.window.{used_percent,resets_at,window_duration_mins}` → `muse-session`；`subs_usage.weekly.{used_percent,resets_at}` → `muse-weekly`；缺 `subs_usage` 或某个窗口 → 该窗口 remaining=1.0（已用 0%，Muse 首次使用前/窗口空闲的口径）。响应里的 `api_key`（推理 Key）**不反序列化、不入模型、不落盘、不写日志** |

凭据均通过既有 `enc:v1` 密文存储（`crates/yilan-store`），不进 URL、不进日志、不进错误文案。

## 2 契约表（冻结）

### 2.1 `KindSpec`（`crates/yilan-billing/src/kinds.rs`）

| kind_id | title | symbol | base_url | usage_path | supports_usage | supports_series | 刷新间隔 |
|---|---|---|---|---|---|---|---|
| `amp` | `Amp` | `amp` | `https://ampcode.com` | `/api/internal?userDisplayBalanceInfo` | false | false | 300s |
| `devin` | `Devin` | `devin` | `https://server.codeium.com` | `/exa.seat_management_pb.SeatManagementService/GetUserStatus` | false | false | 300s |
| `muse` | `Muse Code` | `muse` | `https://api.meta.ai` | `/muse-code/key` | false | false | 300s |
| `gemini`（既有，升级为实时） | `Gemini (Antigravity)` | `gemini` | `https://antigravity.google`（仅展示占位，不发 HTTP） | `None` | false | false | 300s |

顺序：原 13 家不变，追加 `amp`、`devin`、`muse` 在末尾（`KINDS` 第 14–16 项）。`request_for` 对 `amp/devin/muse` 走各自 POST 构造；`request_for("gemini", …)` 仍明确失败（无 HTTP 端点），`Fetcher::fetch("gemini")` 改为执行 CLI。

### 2.2 窗口 / 额度行（模型沿用 `Balance { currency:"USD", limits, purchased }`，`unit` 仍是单位类别字面量）

| provider | limit id | title | remaining 口径 | used / limit / unit | resets_at_ms 与 window |
|---|---|---|---|---|---|
| amp | `amp-agent` | `Agent Usage` | `left/limit`（clamp 0..1） | `used=limit-left`, `limit`, `unit="currency"` | 有 `period a to b` 时 `resets=b`（UTC 00:00），`window=QuotaWindow::new(from_secs(b-a), b-a, b)`；无 period → 无 reset / 无 window |
| amp | `amp-orb-hours` | `Orb Hours` | `orb_left/orb_limit` | `used=limit-left`, `limit`, `unit="count"` | 同 agent 的 period；仅当同行出现 `orb usage` |
| amp | `amp-free` | `Amp Free` | `pct%/100` 或 `left/limit` | 无（服务端只给比例） | 无 reset、无 window（OpenUsage 也明确不编造每日重置时刻；`QuotaWindow` 必须有 resets_at，故留空） |
| amp | （`Balance.purchased`） | — | — | USD 金额 `Individual credits` | 无 |
| devin | `devin-daily` | `每日` | `dailyQuotaRemainingPercent/100`；字段缺失但 reset 在 → 0 | 无（服务端只给比例） | `dailyQuotaResetAtUnix`（秒 → ms）；有 reset 时 `window=QuotaWindow(Daily, 86400, reset)`，无 reset → 无 window |
| devin | `devin-weekly` | `每周` | `weeklyQuotaRemainingPercent/100`；缺失但 reset 在 → 0 | 无 | `weeklyQuotaResetAtUnix`；`window=QuotaWindow(Weekly, 604800, reset)` |
| devin | （`Balance.purchased`） | — | — | USD `overageBalanceMicros / 1e6`（≥0，字段存在即写，含 0） | 无 |
| muse | `muse-session` | `5 小时` | `1 - used_percent/100`（clamp 0..1，允许 >100% 已用 → 0） | 无 | `resets_at`（秒 → ms）；有 reset 时 `window=QuotaWindow(Session, window_duration_mins*60 或 18000, reset)` |
| muse | `muse-weekly` | `每周` | `1 - used_percent/100` | 无 | `resets_at`（秒 → ms）；有 reset 时 `window=QuotaWindow(Weekly, 604800, reset)` |
| gemini | 既有 5 个 id | 既有 | 既有 `remaining_fraction` | 既有 | 既有 |

口径说明：
- `PercentLimit::new` 负责把 remaining clamp 到 0..1；**不把缺字段补成假 0**（拿不到就是 `None` / 无该行）。
- `Balance.currency` 统一 `USD`；`unit` 只用 `currency` / `count`（沿用 Z.ai 的 count 先例；不写币种代码）。
- `purchased` 是既有模型里唯一的「无窗口余额」车位：Amp 的 Individual credits、Devin 的 overage balance 都落这里，不伪造百分比行。
- Devin `hideDailyQuota=true`：`devin-weekly` 用 weekly 的数值；没有 weekly 时用 daily 的 remaining，reset 与 window 置空（口径同 OpenUsage `shown`）。
- Muse：`subs_usage` 缺失 → 两个窗口 remaining=1.0、无 reset/window；`subs_usage` 存在但缺一个窗口 → 该窗口 remaining=1.0。**不实现 OpenUsage 的 lastKnown 跨轮保留**（纯函数解码拿不到上一轮缓存；见 §6 未做）。

### 2.3 错误映射（沿用既有 `ErrorKind` / `error_kind`）

| 场景 | kind | 说明 |
|---|---|---|
| 凭据为空 | `unauthorized` | `未配置凭据`（既有 `auth_headers` / 请求构造） |
| HTTP 401 | `unauthorized` | 既有 `error_for_status_body` |
| HTTP 403 | `forbidden` | 同上 |
| HTTP 429 | `rate_limited` | 带 `Retry-After`，缺省 60s |
| 5xx | `unavailable` | 同上 |
| 其它 4xx / 响应形态不符 / 坏 JSON | `invalid` | 不把响应体拼进错误文案 |
| 超时 / 网络失败 | `transport` | reqwest 10s 超时 → `请求超时（10 秒）` |
| Devin 无任何额度且无 overage | `unavailable` | `当前账号没有可展示的 Devin 额度` |
| Muse `is_subs_active=false` | `unavailable` | `当前账号没有 Muse Code 订阅` |
| Amp `displayText` 里没有任何可识别额度 | `invalid` | 同 OpenUsage invalidResponse |
| Antigravity 找不到 agy | `invalid` | 可操作文案（安装 agy 1.5.22+ 并登录） |
| Antigravity 非零退出 / 要求登录 | `invalid` | 未登录文案（提示在终端运行 `agy` 登录；不用 `unauthorized`，避免 UI 误引导改凭据） |
| Antigravity 超过 30s | `transport` | `Antigravity CLI 超时（30 秒）` |

### 2.4 设置键 / schema

- 不新增设置键（`billing.instances` / `billing.enabled` / 凭据键沿用既有 per-instance 规则；`env_keys` 对 `amp/devin/muse` 自动生成 `BILLING_AMP_API_KEY` 等）。
- 不改 store schema（`LATEST_SCHEMA_VERSION` 仍 10）。
- 实例种子来自 `kinds::KINDS`：启动时 `seed_instances` 自动为 3 家新 provider 建默认实例（未启用）；既有库升级后新 kind 也会被 seed。

### 2.5 UI（不换肤、不新造风格）

- `ui/src/lib/billing/providers.ts` 追加 3 条 `ProviderMeta`（name/symbol/credentialHint/credentialNote）；`gemini` 文案改为实时 CLI。
- `ui/src/lib/billing/icons.ts` 追加 `amp` / `devin` / `muse` 三个 16×16 线性 symbol；`gemini` 既有图标复用为 Antigravity。
- `ui/src/lib/settings/defaults.ts::BILLING_KINDS` 追加 3 家（设置页实例列表 / mock 的来源）。
- `ui/src/lib/billing/mock-data.ts` 追加 3 条 mock 实例（DEV 预览用；不影响真实数据）。
- `InstanceRow / InstancesScreen / CredentialDialog` 无需改结构（表单字段由 `ProviderMeta` 驱动；额度卡 / 合并卡 / pace 走统一 `WindowView`，对新 provider 自动生效）。

## 3 实现落点

| 落点 | 位置 | 说明 |
|---|---|---|
| 注册表 | `crates/yilan-billing/src/kinds.rs:41`（`KINDS: [KindSpec; 16]`）；新条目 `:163` / `:172` / `:181` | 追加 `amp` / `devin` / `muse`；`gemini` 条目不改（仅升级 fetch 行为） |
| 解码分发 | `crates/yilan-billing/src/providers/mod.rs:27` / `:32` / `:34` | `amp` / `devin` / `muse` 分发；`:3` `:10` `:14` 声明模块 |
| Amp 解码 | `crates/yilan-billing/src/providers/amp.rs:22`；`amount_limit :103`；`parse_free :126`；`parse_orb :145`；`parse_period :158`；`leading_number :167`；测试 `:179` | 纯函数：`displayText` → 3 窗口 + `purchased` |
| Devin 解码 | `crates/yilan-billing/src/providers/devin.rs:18`；`quota :98`；`percent_limit :121`；测试 `:137` | 纯函数：`userStatus.planStatus` → daily/weekly + `purchased` |
| Muse 解码 | `crates/yilan-billing/src/providers/muse.rs:45`；`AccountDto :38`；`window_limit :72`；测试 `:103` | DTO 故意不含 `api_key`；两窗口 |
| Antigravity 解码（既有） | `crates/yilan-billing/src/providers/gemini.rs:73` | 5 bucket 离线解码未改 |
| Antigravity 实时 CLI | `crates/yilan-billing/src/providers/gemini.rs:180`（30s 常量）、`:190`（候选路径）、`:201`（查找）、`:217`（拉起进程 + 超时 + 退出码映射）；测试 `:442` / `:459` / `:475` | `std::process::Command` + 读线程 + 20ms 轮询；`AGY_CLI_DISABLE_AUTO_UPDATE=true`；不写 `#[cfg(target_os)]` |
| HTTP | `crates/yilan-billing/src/http.rs:51`（`HttpRequest.body`）、`:118`（`Client::send` 有 body 走 POST）、`:264`/`:268`（`auth_headers` amp/muse）、`:300`（`request_for`）、`:332`（`amp_request`）、`:354`（`devin_request`）、`:392`（`muse_request`）；测试 `:488` 起 | Amp/Devin/Muse 请求装配；401/403/429/5xx 仍走 `error_for_status_body` |
| Fetcher | `crates/yilan-billing/src/fetcher.rs:37`（`agy_path`）、`:53`（`with_agy_path` 测试注入）、`:85`（`gemini` → `tokio::task::spawn_blocking`） | 构造时探测 `agy`；找不到时 fetch 返回可操作 `invalid` |
| 依赖 | `crates/yilan-billing/Cargo.toml:17` | 新增 `tokio`（`rt`，仅 `spawn_blocking`） |
| 错误构造 | `crates/yilan-billing/src/error.rs:74` | 新增 `DecodeError::unavailable`（Devin 无额度 / Muse 无订阅） |
| UI 元数据 | `ui/src/lib/billing/providers.ts:122` / `:130` / `:138`（新 3 家）；`:98-103`（gemini 文案改实时 CLI） | `InstanceRow` / `InstancesScreen` / `CredentialDialog` 由 `ProviderMeta` 驱动，未改结构 |
| UI 图标 | `ui/src/lib/billing/icons.ts:31` / `:33` / `:35` | `amp` / `devin` / `muse` 三个 16×16 线性 symbol |
| 设置 kind 清单 | `ui/src/lib/settings/defaults.ts:53-55` | `BILLING_KINDS` 追加 3 家（16 家） |
| DEV mock | `ui/src/lib/billing/mock-data.ts:487` / `:512` / `:536` | 3 条 mock 实例（真实形状、合成值） |
| 既有测试计数 | `apps/yilan-desktop/src/billing/tests.rs:71` / `:84` / `:136` | 13→16、12→15（种子实例来自 `KINDS`） |

说明：`InstanceRow / InstancesScreen / CredentialDialog`、`InstanceCard / CardExpanded / MergedCard / QuotaCell / pace.ts` 未改；新 provider 走既有 `WindowView`（`remaining/used/limit/unit/resets_at_ms/window_kind/duration_secs/cycle_id`），因此额度卡、合并卡、pace 自动生效。**未做 UI 截图级视觉验收**（见 §6）。

## 4 Fixture 对应

| provider | Fixture | 来源 / 形状 | 测试 |
|---|---|---|---|
| Amp | `amp.rs` `FIXTURE`（Megawatt 行 + 追加一行 `Amp Free: 61% ...` + `Individual credits: $57.45`）；`FIXTURE` 邮箱/用户名已脱敏 | OpenUsage `Tests/OpenUsageTests/AmpProviderTests.swift` 的 `megawatt`（真实响应形状，`displayText` 纯文本） | `decodes_tier_windows_orb_hours_free_and_credits`；`free_dollar_form_and_zero_credits_are_kept`（`$7.50/$10.00` 与 `$0`）；`strips_markdown_bold_and_accepts_credits_only`；`malformed_or_unrecognized_text_is_invalid`；集成 `amp_refresh_posts_json_rpc_and_decodes_windows`（`synthetic_refresh.rs:385`） |
| Devin | `devin.rs` 内联 JSON（字符串数字 `"1774080000"` / `"964220000"`、`planInfo`、`hideDailyQuota`、缺 share 有 reset） | OpenUsage `Tests/OpenUsageTests/DevinUsageMapperTests.swift` 的 6 条用例形状（proto3 JSON + 字符串数字） | `maps_daily_weekly_remaining_and_overage_balance`；`zero_or_negative_overage_is_zero_and_zero_fields_are_kept_as_absent`；`hidden_daily_quota_uses_weekly_or_daily_without_reset`；`omitted_share_with_reset_is_used_up_but_unreadable_share_is_invalid`；`no_quota_no_balance_is_unavailable_and_missing_user_status_is_invalid`；集成 `devin_refresh_posts_connect_metadata_and_decodes_daily_weekly`（`:418`） |
| Muse Code | `muse.rs` 内联 JSON（`api_key` 为合成 `LLM|1234|SYNTHETIC-inference-key`；`used_percent` 42/18；`window_duration_mins:300`；缺 `subs_usage` / 部分窗口 / >100% / 无订阅） | OpenUsage `Tests/OpenUsageTests/MuseProviderTests.swift` 的 `active` / `body()` / `testUsageOverTheLimitIsKept` / `testAPlanNotUsedYetShowsSessionAndWeeklyAtZero` 形状 | `decodes_session_and_weekly_used_percent_into_remaining`；`missing_usage_reads_zero_used_and_partial_usage_keeps_nothing_it_left_out`；`usage_over_the_limit_is_clamped_to_zero_remaining`；`no_subscription_is_unavailable_and_malformed_is_invalid`；`decoded_model_never_carries_the_inference_key`；集成 `muse_refresh_posts_key_request_and_drops_inference_key`（`:462`） |
| Antigravity | `gemini.rs` 既有 `FIXTURE`（OpenUsage `AntigravityUsageMapperTests`）+ 测试里临时生成的假 `agy` 脚本（`cli_usage_runs_with_expected_args_and_decodes_stdout`）；集成 `gemini_runs_injected_agy_cli_and_missing_cli_is_actionable`（`:324`）用 `Fetcher::with_agy_path` 注入假脚本 | OpenUsage `AntigravityCLI.swift` / `AntigravityUsageMapper.swift` | CLI 参数 `usage --json`、退出码 0 解码、非零 + `Please sign in` → `invalid` + 登录提示、缺失可执行文件 → `invalid`、`exec sleep 5` + 150ms → `transport` 超时 |

## 5 验收命令与真实输出

均为本 worktree（`/Users/bsfeng/IdeaProjects/look-wt-m164-quota-providers`，分支 `m164/quota-providers`）2026-12-18 实跑：

```text
$ cargo test -p yilan-billing
test result: ok. 122 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.18s   # lib
test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.08s     # tests/synthetic_refresh.rs
exit=0

$ cargo ck        → ck=0
$ cargo lint      → lint=0（clippy -D warnings 无告警）
$ cargo test -p yilan-desktop --lib billing
test result: ok. 17 passed; 0 failed; 2 ignored; 0 measured; 133 filtered out; finished in 0.09s  # 2 ignored 为既有联网真机用例
desktop_test=0
$ cargo fmt --all -- --check → fmt=0

$ pnpm --dir ui check → svelte-check found 0 errors and 0 warnings（check_exit=0）
$ pnpm --dir ui test  → tests 125 / pass 125 / fail 0（test_exit=0）
$ pnpm --dir ui build → ✓ built in 801ms（build_exit=0）
```

备注：一次 `cargo test -p yilan-billing` 全量并发跑时，`synthetic_refresh` 的 2 条既有用例（copilot 401 / amp 429）出现 `transport` 抖动；隔离运行与随后整包复跑全绿（122 + 9），未改业务代码。该现象与本地 `MockServer`（127.0.0.1 临时端口）并发下的连接时序有关，非本次 provider 逻辑差异。

未运行 `scripts/package.sh`、未安装 /Applications、未跑全量 `cargo test`；未改 `docs/28` / `docs/29` / README / `docs/03` / `docs/20`。

## 6 未验证 / 未做

### 未验证（没有证据就不算通过）

- **真实凭据拉通 0 家**：本机没有 Amp / Devin / Muse 的凭据（环境变量、配置目录均无），也没有 `amp` / `devin` / `muse` CLI；三家只通过本机 127.0.0.1 MockServer 的合成响应验证了 URL / 方法 / 头 / body / 解码 / 401 / 429 / 连接失败路径。验收卡里「至少 2 家真实凭据/CLI 拉通」**未达成**。
- **Antigravity 真实 `agy` 未验证**：本机 `command -v agy` 为空、`~/.gemini` 不存在、`~/.local/bin` 无 `agy`、`/opt/homebrew/bin/agy` 与 `/usr/local/bin/agy` 均不存在；实时链路只用假 `agy` 脚本验证了进程调用、参数、超时、退出码文案与既有 JSON 解码。`agy` 1.5.22+ 的实际输出 / 登录态 / 超时行为未验证。
- **实际 10s HTTP 超时未测**：`transport` 只测了「连接被拒」与 CLI 超时；reqwest 超时映射沿用既有 `transport_error`，未在集成里真实等满 10s。
- **UI 截图级验收未做**：只跑 svelte-check / 125 条前端单测 / vite build；未启动桌面 app 逐屏读图（按任务纪律不安装、不打包）。
- **非公开端点易变**：Amp/Devin/Muse 的端点与字段来自 OpenUsage 源码，无官方公开文档；真实账号可能已有变化。

### 未做（范围外或需额外产品决定）

- **设备码 / 浏览器 OAuth 登录流**：OpenUsage 为 Amp（WorkOS device code + refresh_token 轮换）、Devin（PKCE loopback）、Muse（Meta device code）、Antigravity（`agy acp --login`）各做了登录 UI；我们只接受用户粘贴的 token（Antigravity 仍是占位凭据以启用实例）。
- **Amp access token 自动续期**：OpenUsage 用 WorkOS `refresh_token` 每次刷新前续期（access token 约 5 分钟有效）；我们没拿到可靠的 `authenticateURL` / `client_id` 证据（GitHub API 限流后未能取到 `AmpLogin` 定义），不编造，所以只接 access token，过期请重新粘贴。
- **Muse `lastKnown` 跨轮保留**：OpenUsage 在 `subs_usage` 缺失（空闲窗口）时沿用上一轮缓存值、reset 过期才归 0；纯函数解码拿不到上一轮，本期缺 usage 时按已用 0%（remaining=1.0）返回。如需完全对齐，需要在 store 侧把旧 balance 传给解码层。
- **Antigravity 每账户独立 CLI profile**：OpenUsage 把每个账户放在私有 HOME 下（`AGY_CLI_FORCE_FILE_TOKEN_STORAGE=1`），我们继承用户默认 HOME（复用其 `agy` 登录），因此多账号隔离未做。
- **CLIProxyAPI hub 多实例导入 / Grok Build**：不在本次 4 家范围（S11 剩余项）。
- **`Balance.purchased` 的 UI 呈现**：Amp Individual credits / Devin overage balance 落到既有无窗口余额字段；当实例同时有窗口时，收起卡不显示 `purchased`（`InstanceCard` 只在 `cells.length === 0` 时显示 hero；展开态 `已购` 仅在无隐藏窗口时出现）。未改卡片布局，未伪造百分比行。
