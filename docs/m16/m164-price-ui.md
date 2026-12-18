# M16.4 · Token 定价来源与立即刷新（price-ui）契约

> 范围：`docs/29` §6 遗留的 S10 UI 部分 —— 在 M16.3 的 `PriceTable` / `pricing.rs` 之上补「定价来源状态」只读命令与「立即刷新」强制联网命令，并在 **设置-用量** 页显示来源 / 更新时间 / 快照模型数 / 内嵌快照日期 / 缓存路径，提供「立即刷新」按钮与中文成功 / 失败提示。
> 纯展示映射与时间格式化在 `ui/src/lib/token/pricing.ts`；刷新状态机在 `apps/yilan-desktop/src/token/pricing.rs`（`PricingState`）；Tauri 命令在 `apps/yilan-desktop/src/token/commands.rs`。**不改 store schema、不加设置键、不改 `docs/28` / `docs/29` / README / `docs/03` / `docs/20`**（由 lead 统一回写）。

## 1 语义定稿

- **来源（source）**：生效快照来源，沿用 `PriceTable::source()` 的取值：`embedded`（内嵌快照）| `cache`（联网缓存）。**本机钉值 / 用户覆盖是查表层，不是快照来源**：`pinned`→本机钉值、`override`→用户覆盖 只在 UI 标签函数中保留映射（当前后端不会发送这两个值），页面另用 `pinnedCount` / `overrideCount` 单独展示「本机钉值 / 用户覆盖」数量。
- **更新时间（updatedAt）**：`cache` = 缓存文件 mtime；`embedded` = 内嵌快照抓取时间 `EMBEDDED_CAPTURED_MS`（2026-12-16）。缺失 / 非法 → `null`，UI 显示「—」，绝不显示 0 或当前时间。
- **内嵌快照日期（embeddedCapturedAt）**：固定 `cost::EMBEDDED_SNAPSHOT_UPDATED_MS`（与当前表来源无关，始终可显示）。
- **手动刷新 `token_pricing_refresh`**：忽略 24h TTL，立即联网拉取 LiteLLM 快照；成功后校验（`PriceTable::load_layers` 必须得到 `source == "cache"`）→ 同目录临时文件 + rename 原子写缓存 → 替换内存表 → 清空上次错误 → 表变化时 emit `yilan://token-updated`（Token 面板随即重取，金额同步更新）。
- **失败语义**：网络失败 / 返回内容无效 / 缓存写盘失败 → **保留现有内存表与现有缓存文件**（现有是联网缓存就仍是联网缓存，是内嵌就仍是内嵌），把中文原因放进返回的 `error`，不写半成品（临时文件写失败 / rename 失败都清理临时文件；旧缓存文件不被截断）。
- **防重入**：`PricingState.refreshing: AtomicBool` 为手动刷新与启动后台刷新共用。刷新进行中再次调用 `token_pricing_refresh`：不再发起网络请求，返回当前状态（`refreshing=true`）+ `error="定价快照正在刷新，请稍候"`。命令为 async + `spawn_blocking`，不阻塞 Tauri 主线程。
- **后台刷新复用**：启动时 `refresh_if_stale` 仍走 `load_pricing`（新鲜缓存跳过网络；过期才拉取；失败回落内嵌 —— sys-price 既有契约），与手动刷新共用 `fetch_pricing`（拉取 + 校验）、`write_cache`、`PricingState` 与同一把刷新锁，不复制第二套。
- **mock 模式**：`token_pricing_status` / `token_pricing_refresh` 均返回固定状态（内嵌 2026-12-16 / 5152 模型 / 钉值 6 / 覆盖 0 / 无错误），不联网、不改变时间。
- **展示位置**：设置在 **设置 → Token 用量** 新增「定价快照」卡片（主 Token 面板内容预算 385pt 已满且是紧凑浮窗，故完整信息放设置-用量页）。

## 2 契约表

### 2.1 Tauri 命令（新增 2 个，均无参数）

| 命令 | 返回 | 语义 |
|---|---|---|
| `token_pricing_status` | `TokenPricingStatus` | 只读：读当前内存定价表 + 刷新标记 + 上次错误；不发网络、不改状态 |
| `token_pricing_refresh` | `Result<TokenPricingStatus, String>` | 强制联网刷新（async + `spawn_blocking`）。网络 / 校验 / 写盘失败以 `Ok(status)` 返回并在 `status.error` 给中文原因；仅阻塞任务 join 失败时 `Err`（`刷新定价快照任务失败：…`） |

### 2.2 `TokenPricingStatus`（serde `rename_all = "camelCase"`）

| 字段 | 类型 | 含义 |
|---|---|---|
| `source` | `string` | `embedded` / `cache`（快照来源，沿用 CLI 报告 `pricing_source`） |
| `updatedAt` | `number \| null` | 生效快照抓取时间（UTC epoch ms）：缓存 = 文件 mtime，内嵌 = `EMBEDDED_CAPTURED_MS` |
| `snapshotModels` | `number` | 生效快照模型数 `PriceTable::snapshot_model_count()`（不含钉值 / 用户覆盖） |
| `embeddedCapturedAt` | `number` | 内嵌快照抓取时间（UTC epoch ms）= `cost::EMBEDDED_SNAPSHOT_UPDATED_MS` |
| `cachePath` | `string \| null` | `<config_dir>/yilan/pricing.litellm.json` 的绝对路径；无配置目录 = `null` |
| `pinnedCount` | `number` | 本机钉值模型数 `PriceTable::pinned_count()`（当前 6） |
| `overrideCount` | `number` | 用户覆盖模型数 `PriceTable::overridden().len()` |
| `overrideError` | `string \| null` | 覆盖表读取 / 解析失败原话（`PriceTable::override_error()`） |
| `snapshotError` | `string \| null` | 缓存快照无效并回落内嵌的原因（`PriceTable::snapshot_error()`） |
| `refreshing` | `boolean` | 当前是否有刷新进行中（手动或启动后台共用标记） |
| `error` | `string \| null` | 最近一次手动刷新失败的中文原因；成功后清空；进行中被重入时临时返回「定价快照正在刷新，请稍候」 |

### 2.3 UI 纯函数（`ui/src/lib/token/pricing.ts`）

| 函数 | 输入 → 输出 |
|---|---|
| `pricingSourceLabel(source)` | `embedded`→内嵌快照 · `cache`→联网缓存 · `pinned`→本机钉值 · `override`→用户覆盖 · 空 / 未知→「—」 |
| `formatPricingTime(ms)` | 本地时区 `YYYY-MM-DD HH:mm`；`null` / 非有限 / `<= 0` / 非法日期 → 「—」 |
| `formatPricingDay(ms)` | 本地时区 `YYYY-MM-DD`；缺失同上 → 「—」 |

### 2.4 UI API / mock（`ui/src/lib/token/{api,types,mock}.ts`，`ui/src/lib/settings/token_api.ts` 转发）

| API | 真实环境 | mock |
|---|---|---|
| `tokenPricingStatus()` | `invoke<TokenPricingStatus>("token_pricing_status")` | 返回固定 `mockTokenPricingStatus` |
| `tokenPricingRefresh()` | `invoke<TokenPricingStatus>("token_pricing_refresh")`，失败原样抛出 | 返回同一固定状态（`refreshing=false`，无错误） |

mock 固定值：`source=embedded`、`updatedAt=1797425593016`、`snapshotModels=5152`、`embeddedCapturedAt=1797425593016`、`pinnedCount=6`、`overrideCount=0`、无错误。

### 2.5 设置页（`ui/src/lib/settings/pages/TokenPage.svelte` 新增「定价快照」卡片）

| 行 / 控件 | `data-testid` | 展示 |
|---|---|---|
| 定价来源 | `token-pricing-source` | `pricingSourceLabel(pricing?.source)`，读取中 / 失败显示「—」 |
| 快照更新时间 | `token-pricing-updated` | `formatPricingTime(pricing?.updatedAt)` |
| 快照模型数 | `token-pricing-models` | `toLocaleString("zh-CN")`；无状态「—」 |
| 内嵌快照日期 | `token-pricing-embedded` | `formatPricingDay(pricing?.embeddedCapturedAt)` |
| 本机钉值 / 用户覆盖 | `token-pricing-pins` | `钉值 N · 覆盖 M`（来自 `pinnedCount` / `overrideCount`） |
| 缓存文件 | `token-pricing-cache` | `cachePath` 单行省略 + `title` 全文；缺失「—」 |
| 立即刷新 | `token-pricing-refresh` | 按钮：`立即刷新` / `刷新中…`；进行中禁用 |
| 提示 | `token-pricing-note` | `role=status`：刷新中 / 成功「定价快照已更新 · 时间 · N 模型」/ 失败中文原因 / 覆盖表或快照无效诊断；无内容不渲染该节点 |

读取状态失败单独显示「读取定价状态失败：…」+ 行内「重试」；刷新期间若状态 `refreshing=true`，每 600ms 轮询 `token_pricing_status` 直到结束。

### 2.6 设置键 / store schema

| 项 | 变更 |
|---|---|
| 设置键 | **无新增 / 无改名**（`KEYS`、`rows.rs`、`table.rs` 不动） |
| store schema | **不变**（无迁移；分支基线 `LATEST_SCHEMA_VERSION=12` 来自其它并行任务合入，本任务不触碰） |
| 事件 | 复用 `yilan://token-updated`（手动刷新成功且表变化时 emit，UI 无需新增事件） |

## 3 实现落点

- **刷新状态机 / DTO / 共享抓取**（`apps/yilan-desktop/src/token/pricing.rs`）
  - `:53` `fetch_pricing`：拉取 + `PriceTable::load_layers` 校验；失败文案「联网刷新定价快照失败：…」「定价快照内容无效：…」。
  - `:69` `refresh_pricing`：强制刷新（忽略 TTL）+ 原子写缓存；写盘失败「定价快照缓存写入失败：…」。
  - `:85` `load_pricing`：后台 / CLI 路径（新鲜缓存跳过、失败回落内嵌），签名与既有调用点不变。
  - `:117` `TokenPricingStatus`（serde camelCase）、`:138` `from_table`。
  - `:162` `PricingState`、`:184` `status`（只读锁内取值，不 clone 整表）、`:200` `refresh_now`（返回 `(status, changed)`，失败保留旧表 / 旧缓存）、`:228` `refresh_if_stale`（与手动共用 `refreshing` 锁）。
  - `:298` `write_cache`：临时文件写失败也清理；rename 失败清理临时文件、旧缓存不动。
  - 单测 `:450-638` 共 7 条：字段映射（camelCase 契约）/ 覆盖统计与错误 / 强制忽略新鲜缓存 / 失败保留旧表旧缓存 / 无效快照不写 / 防重入且后台共用锁 / 写盘失败清理临时文件。
- **`TokenState` 接线**（`apps/yilan-desktop/src/token/mod.rs`）：`:56` 字段 `pricing: pricing::PricingState`；`:171` `pricing_status`；`:177` `refresh_pricing`（表变化时 `emit()` → `yilan://token-updated`）；`:193` `refresh_pricing_if_stale`；`:224` 初始化 `PricingState::new(load_cached(…))`；`:433` `spawn_pricing_refresh` 复用 `refresh_pricing_if_stale`。
- **Tauri 命令**：`apps/yilan-desktop/src/token/commands.rs:56` `token_pricing_status`；`:63` `token_pricing_refresh`（`async` + `spawn_blocking`，只有 join 失败才 `Err`）；注册于 `apps/yilan-desktop/src/lib.rs:108-109`。
- **UI 类型 / 纯函数**：`ui/src/lib/token/types.ts:278` `TokenPricingStatus`；`ui/src/lib/token/pricing.ts:11` `pricingSourceLabel`、`:27` `formatPricingTime`、`:34` `formatPricingDay`；单测 `ui/src/lib/token/pricing.test.ts` 2 条。
- **UI API / mock**：`ui/src/lib/token/api.ts:74` `tokenPricingStatus`、`:82` `tokenPricingRefresh`；`ui/src/lib/token/mock.ts:404` `mockTokenPricingStatus`、`:419` / `:423` mock 函数；`ui/src/lib/settings/token_api.ts:86` / `:90` 转发。
- **设置页**：`ui/src/lib/settings/pages/TokenPage.svelte:41-46` state、`:82-89` derived 提示、`:219-265` 状态读取（`refreshing` 时 600ms 轮询）与刷新、`:439-497` 「定价快照」卡片（7 行 + 提示 + 读取失败重试）、`:535-547` 样式（缓存路径单行省略、错误提示红色）。
- **设置搜索**：`ui/src/lib/settings/catalog.ts:142` 新条目 `["token", "定价快照", "tokenPricing"]`、`:182` 关键词；`ui/src/lib/settings/search.test.ts:63-64` 断言（`ITEMS` 97→98）。
- **未改**：store schema（无迁移）、`yilan-core`、设置键 / `keys/{table,rows}.rs` / `settings/defaults.ts` / `settings/mock.ts` / `docs/28` / `docs/29` / README / `docs/03` / `docs/20`。

## 4 验收命令与真实输出

全部在 worktree `/Users/bsfeng/IdeaProjects/look-wt-m164-price-ui`（分支 `m164/price-ui`）执行，日志 `/tmp/m164-price-ui-*.log`（不进仓库）。首次 UI 门禁前 `ui/node_modules` 不存在，已 `pnpm install --frozen-lockfile --offline`（exit 0，2.8s）。

| 命令 | 真实退出码 / 输出 |
|---|---|
| `cargo ck` | exit 0（`Finished dev profile … in 2.99s`） |
| `cargo test -p yilan-desktop token` | exit 0；lib `35 passed; 0 failed; 0 ignored; 148 filtered out`（M16.3 时 28 → 本任务 +7）；doc 0 passed |
| `cargo test -p yilan-desktop cli` | exit 0；`56 passed; 0 failed; 1 ignored; 126 filtered out`（共用 `load_pricing` 的 CLI 回归） |
| `cargo lint` | exit 0（`Finished dev profile …`，无 warning / error） |
| `cargo fmt --all -- --check` | exit 0 |
| `pnpm --dir ui check` | exit 0；`svelte-check found 0 errors and 0 warnings` |
| `pnpm --dir ui test` | exit 0；`tests 141 / pass 141 / fail 0`（新增 `pricing.test.ts` 2 条，search 断言扩展） |
| `pnpm --dir ui build` | exit 0；`✓ built in …`（有 3 条既有模式的 `INEFFECTIVE_DYNAMIC_IMPORT` 提示，非错误） |
| `git diff --check` | exit 0（提交前执行） |

### 4.1 真实联网刷新尝试（2026-12-18 23:09，代理 7890，临时 HOME）

先测连通性：`curl -x http://127.0.0.1:7890` 与直连 `https://raw.githubusercontent.com/BerriAI/litellm/main/model_prices_and_context_window.json` 均 `exit 35`（`LibreSSL SSL_connect: SSL_ERROR_SYSCALL` / `Recv failure: Connection reset by peer`）；镜像 `https://gh-proxy.com/https://raw.githubusercontent.com/...` 能拿 200 但 15s 只下到 340–408KB（超时），且 app 固定直连上游 + 8s 超时。

再用构建出的二进制走与手动刷新共用的 `fetch_snapshot` / `fetch_pricing`（隔离 HOME，不碰真实配置；该路径是 CLI 的 `load_pricing`，不是 Tauri 手动命令）：

```text
TMPHOME=$(mktemp -d /tmp/yilan-price-ui-home.XXXXXX)
HTTP_PROXY=http://127.0.0.1:7890 HTTPS_PROXY=http://127.0.0.1:7890 ALL_PROXY=http://127.0.0.1:7890 \
  HOME="$TMPHOME" ./target/debug/yilan-desktop --cli token --json
→ cli_exit=0
stderr: yilan: 定价快照刷新失败，回落内嵌：联网刷新定价快照失败：transport: 网络不可达（检查网络或代理）
cost: { pricing_source: embedded, pricing_updated_ms: 1797425593016, snapshot_models: 5152 }
临时 HOME 下无 pricing.litellm.json（失败不写缓存），随后删除 TMPHOME
```

**结论：本轮真实联网刷新未成功（网络受限），未验证成功写缓存分支；失败回落内嵌 + 旧缓存保留由注入 fetcher 单测覆盖。** 同时实测生效内嵌快照模型数为 **5152**（`snapshot_models`；mock / 文档已按 5152 对齐；M16.3 文档写的 5153 是快照条目数口径）。

### 4.2 UI mock 视觉验收（Vite + agent-browser，独立 session `price-ui`，view 780×1000 浅色）

- URL `http://127.0.0.1:1437/?window=settings&tab=token`；截图在仓库外 `../look-evidence/m16-price-ui/token-pricing-card.png`（点击前）与 `token-pricing-refreshed.png`（点击「立即刷新」后）。Vite 与浏览器 session 已关闭，未触碰真实 app。
- 改前 → 改后：设置-用量页无「定价快照」卡片（0 行，无来源 / 时间 / 模型数 / 刷新入口）→ 新增卡片 `height=342.5px`（top 528 → bottom 870.5，宽 576px），7 行 + 提示区；每行约 41–42px（双行 hint）。
- 渲染值：定价来源「内嵌快照」；快照更新时间 `2026-12-16 20:53`（本地时区）；快照模型数 `5,152`；内嵌快照日期 `2026-12-16`；本机钉值/用户覆盖「钉值 6 · 覆盖 0」；缓存文件 230px 容器内省略显示（scrollWidth 281 > clientWidth 230，`title` 给全文），无横向溢出。
- 交互：点击「立即刷新」→ 按钮 64×22 恢复可用，提示 `定价快照已更新 · 2026-12-16 20:53 · 5,152 模型`（574/574，无溢出）。mock 固定成功，不验证失败 / 刷新中 / 重试态。

## 5 未验证项

- **真实 Tauri webview 整链未验**：设置页点「立即刷新」→ IPC `token_pricing_refresh` → `spawn_blocking` → 写 `<config_dir>/yilan/pricing.litellm.json` → 替换 `PriceTable` → emit `yilan://token-updated` → Token 面板成本刷新，未启动 app / 未安装。
- **联网刷新成功分支未验**：见 §4.1，代理与直连均 TLS 失败；`source=cache`、`updatedAt` 取缓存文件 mtime、写盘成功后的 UI 显示仅由注入 fetcher 单测覆盖。
- **失败 / 刷新中 / 重试的真实 UI 路径**：mock 固定返回成功，浏览器未验证红字失败提示、按钮「刷新中…」禁用态、状态读取失败重试行；这些只在 Svelte 逻辑与后端单测层覆盖。
- **启动后台刷新与手动刷新并发时序**：仅用同一 `PricingState` 的闭包重入单测验证「共享锁跳过」，未在真实多线程 + Tauri runtime 下跑。
- **深色主题 / 其它窗口宽度 / 真机字体渲染** 未验（仅 780×1000 浅色 Chrome headless mock）。
- **真实设置搜索点击跳转**：catalog 命中「定价快照 / 立即刷新」由 `search.test.ts` 覆盖，未在设置页实际搜索并点击跳转到 `#row-tokenPricing`。

## 6 未做项

- 未在 Token 主面板（385pt 浮窗）加来源 / 刷新入口：完整信息与操作放在设置-用量页（任务允许二选一）；主面板金额自动随刷新事件重取。
- 未新增 CLI 子命令做强制刷新（例如 `--cli token --refresh`）：手动立即刷新只走 Tauri 命令；CLI 仍走既有 24h TTL 的 `load_pricing`。
- 未做用户覆盖文件的可视化编辑 / 导入；只显示 `overrideCount` 与 `overrideError`。
- 未改 `docs/28`、`docs/29`、README、`docs/03`、`docs/20`（lead 统一回写）；未新增设置键 / store 迁移。

## 7 共享文件冲突面（给 lead）

- 本分支改动：`apps/yilan-desktop/src/{lib.rs,token/{commands,mod,pricing}.rs}`、`ui/src/lib/token/{types,api,mock,pricing,pricing.test}.ts`、`ui/src/lib/settings/{token_api.ts,catalog.ts,search.test.ts,pages/TokenPage.svelte}`、`docs/m16/m164-price-ui.md`（新增）。
- 可能与并行任务冲突的共享文件：`apps/yilan-desktop/src/lib.rs`（命令注册表）、`ui/src/lib/token/types.ts` / `mock.ts`（其它 Token 任务）、`ui/src/lib/settings/catalog.ts` / `search.test.ts`（任何新增设置页行 / 搜索条目的任务，`ITEMS.length` 已 97→98）、`ui/src/lib/settings/pages/TokenPage.svelte`（设置-用量页其它任务）。未触碰 `apps/yilan-desktop/src/token/mod.rs` 之外的 token 索引逻辑、`keys/table.rs`、`rows.rs`、`defaults.ts`、`settings/mock.ts`、`yilan-store` / `yilan-core`。

