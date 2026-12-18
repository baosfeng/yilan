# M16.4 · 剪贴板链接预览 / 敏感掩码 / 口令锁屏（G6 + G8 + G9 阶段 A）契约

> 分支 `m164/clip-link-secret`，基线 `main@455f451`。规格来源：docs/research/05 §G6 / §G8 / §G9。
> **G9 B（库静态加密）不在本批**：SQLite 与图片目录仍是明文，口令锁屏只是界面遮罩；见 §8 未做项。
> 字段名 / 命令名 / 设置键一经写进本表即冻结。

## 0. 范围与默认值

- 链接预览：仅 `kind=text` 且 `text_kind=url`（trim 后以 http:// / https:// 开头、单 URL、无空白）的条目抓取；
  `clipboard.linkPreviewEnabled`（默认 `true`）关闭后不抓、不显示缓存卡片、不写新缓存。
- 敏感条目：手动标记（不自动 DLP）；掩码只影响展示与下发，**库内仍是明文**，复制/粘贴仍输出原文。
- 口令锁屏：阶段 A 只做界面锁（面板遮罩 + 重启锁定 + 空闲自动锁 + 错误口令退避）；
  `clipboard.lockEnabled` 默认 `false`，`clipboard.lockTimeoutSecs` 默认 `300`（clamp `30..=3600`）。
- 锁定时**继续采集但不展示**：采集线程照常 upsert；锁定期间列表/单条/搜索/缩略图/粘贴/导出/reveal 命令被桌面层拒绝或返回空，解锁后再读取。

## 1. 设置键（+3：173 → 176；CONTRACT_ROWS 80 → 81）

| 键 | 类型 | 默认 | 归一化 |
|---|---|---|---|
| `clipboard.linkPreviewEnabled` | bool | `true` | — |
| `clipboard.lockEnabled` | bool | `false` | — |
| `clipboard.lockTimeoutSecs` | Int | `300` | clamp `30..=3600`（越界夹紧） |

- `settings2::ClipboardSettings`（camelCase，serde default 兼容旧文件）：`link_preview_enabled` / `lock_enabled` / `lock_timeout_secs`。
- 旧 `ClipSettings`（`clipboard_settings_get/set`，snake_case）：补 `link_preview_enabled` / `lock_enabled` / `lock_timeout_secs`；
  `normalized()` 夹紧 timeout；`settings/compat.rs` 双向映射补齐。
- 同步：`keys/table.rs`（CLIP 第 81 行）、`keys/rows.rs` 追加第 81 行「剪贴板链接预览与口令锁（M16.4）」（3 键）、
  `keys/tests.rs`（KEYS.len=176、CONTRACT_ROWS.len=81）、`ui/src/lib/settings/{defaults,types,catalog}.ts`、
  `ui/src/lib/clipboard/types.ts` 的 `ClipSettings` 可选字段。

## 2. 存储 schema v11（`crates/yilan-store/src/lib.rs`）

- `LATEST_SCHEMA_VERSION: 10 → 11`；迁移 `if version < 11`：
  - `clipboard_items.is_secret INTEGER NOT NULL DEFAULT 0`（`has_column` 幂等）；
  - `CREATE TABLE IF NOT EXISTS clip_url_meta (content_hash TEXT PRIMARY KEY, url TEXT NOT NULL, title TEXT, site TEXT, icon TEXT, image TEXT, fetched_at REAL NOT NULL, status TEXT NOT NULL DEFAULT 'ok')`；
  - `user_version=11`；重复执行（半途重跑）幂等。
- `COLUMNS` 末尾 + `is_secret`；`row_from` 读；`upsert` INSERT 不写（默认 0），`ON CONFLICT` **不触碰** `is_secret`（重复复制保留敏感标记）。
- `ClipRow.is_secret: bool`；`ClipItem.secret: bool`（`#[serde(default)]`）；`ClipItem.link: Option<ClipLinkMeta>`（`#[serde(default)]`）。
- Store 新方法：
  - `set_secret(id, secret) -> Option<ClipRow>`：`UPDATE ... SET is_secret=?`（`deleted_at IS NULL`），返回更新后行（hydrate tags/collections）。
  - `get_url_meta(content_hash) -> Option<ClipLinkMeta>`：读缓存行（不存在 = None）。
  - `put_url_meta(&ClipLinkMeta)`：`INSERT ... ON CONFLICT(content_hash) DO UPDATE`（url/title/site/icon/image/fetched_at/status 全量替换）。
- `ClipLinkMeta { content_hash, url, title: Option<String>, site: Option<String>, icon: Option<String>, image: Option<String>, fetched_at: f64, status: String }`（core model，serde snake_case，`status` ∈ `ok` / `failed`）。

## 3. G6 链接视觉预览（纯逻辑在 core `clipboard/urlmeta.rs`）

- `previewable_url(text) -> Option<String>`：trim 后必须是单个 URL token（无空白），`url::Url::parse` 成功，scheme 仅 `http` / `https`，有 host，无 userinfo（拒绝 `user:pass@host`），host 通过 `is_public_host`；返回规范化 URL 字符串。
- `is_public_host(host) -> bool`：白名单式：
  - 拒绝 `localhost`、`*.localhost`、`*.local`、`*.internal`、`*.localdomain`、`*.home.arpa`、空 host；
  - IPv4 字面量拒绝：`0.0.0.0/8`、`10.0.0.0/8`、`100.64.0.0/10`、`127.0.0.0/8`、`169.254.0.0/16`、`172.16.0.0/12`、`192.0.0.0/24`、`192.0.2.0/24`、`192.168.0.0/16`、`198.18.0.0/15`、`198.51.100.0/24`、`203.0.113.0/24`、`224.0.0.0/4`、`240.0.0.0/4`（含广播）；
  - IPv6 仅放行 `2000::/3` 且去掉 `2001:db8::/32`；拒绝 `::`、`::1`、`fc00::/7`、`fe80::/10`、`ff00::/8`、IPv4-mapped（`::ffff:a.b.c.d` 按内嵌 v4 判定）；
  - 域名（非 IP 字面量）：先做上述后缀拒绝；真正连接前由 desktop 解析 DNS，**每个解析结果**都要过 `is_public_ip`，任一私网 → 失败不抓。
- `is_public_ip(IpAddr) -> bool` 复用上表；`domain_of(url) -> Option<String>`：host 小写、去尾点、去 `www.` 前缀（空则 None）。
- `is_fresh(status, fetched_at, now) -> bool`：`status == ok` → `now - fetched_at < 7 天`（`TTL_SECS=604800`）；`status == failed` → 1 小时内不重试（`FAILURE_TTL_SECS=3600`）；未来时间戳视为 fresh。
- `parse_page(html, base_url) -> ParsedPage { title, image, icon }`：
  - `<title>` 文本（大小写不敏感、属性可带）→ 实体解码 → 折叠空白 → 截断 140 字符；缺失回退 `og:title` / `twitter:title`（`property` 或 `name`）；
  - `og:image` / `og:image:url` / `twitter:image` / `twitter:image:src`：`content` 相对 base 解析；仅接受 `previewable_url` 能通过的 http/https 公共地址；
  - `<link rel="icon">`（rel 含 `icon`，`shortcut icon` / `apple-touch-icon` 亦可）→ `href` 相对解析；缺失回退 `<base>/favicon.ico`（仅当 base 公共 http/https）；同样只接受公共 http/https；
  - HTML 实体解码：`&amp; &lt; &gt; &quot; &apos; &nbsp;`、十进制 / 十六进制数字实体（`&#39;` / `&#x27;`），未知实体原样保留；
  - 不引入第三个 HTML 解析库：手写标签/属性扫描（白名单属性名，属性顺序与单/双/无引号均可）。
- 抓取（desktop `clipboard/linkpreview.rs`）：reqwest rustls；总超时 **2s**；响应体累计 **≤256KB**（超过即停读、截断后解析）；3xx 手动跟随 **≤3 跳**，每跳重新 `previewable_url` + DNS 校验（`redirect(Policy::none())`），拒绝跳到非 http/https/私网；只接受 2xx；连接前把校验过的解析地址用 `ClientBuilder::resolve` 钉住（防 DNS rebinding 的尽力措施）。
- 抓取成功写 `status=ok` 缓存（title/site/icon/image），失败写 `status=failed`（title/icon/image 为 NULL，不塞假数据；`site` 只在 ok 时写）；成功/失败都写 `fetched_at=now`；失败重试间隔见 `is_fresh`。
- 命中 fresh 缓存不发网；`status=ok` 且未过期 → `warm()` 跳过；抓取前 worker 再查一次缓存（并发去重：`link_inflight` 集合 + 有界队列容量 16，满则丢本次）。
- 日志不含 URL 正文（只写 content_hash 前 8 位 / 错误类别）。
- 触发：采集 upsert 后入队（开关开、文本 URL、非 secret）；`clipboard_list` 对返回行做 `warm()`（补历史条目 / 过期刷新）。`clipboard_get`/搜索不 warm。
- 下发：`ClipItem.link` 仅当 `status == ok` 且该行不是 secret；`state.item(row)` 从 store 读（每条 URL 一次索引查询）。
- UI `DetailStrip` 文本 URL 分支：`item.link` 存在且非掩码时渲染卡片：站点（favicon 14px + `site`，缺失显示「—」）、标题（1 行省略）、URL（1 行省略）、可选 `og:image`（左侧 44px 缩略，加载失败隐藏）；卡片点击不改变选中。加载失败 / 无缓存 / 开关关闭 → 原 `<pre class="text">` 纯 URL 回退。
- `ClipCard` 小徽标（可选）本批不做。

## 4. G8 敏感内容掩码

- 命令 `clipboard_set_secret(id: String, secret: bool) -> Option<ClipItem>`：`store.set_secret` 后 emit `clipboard:changed`（`reason::SECRET = "secret"`）；返回掩码后的 item（secret=true 时）。
- 命令 `clipboard_reveal_secret(id: String) -> Option<ClipItem>`：显式返回**原文**条目（`state.item_unmasked`）供 UI「显示」；锁定 / 不存在 → None。
- 下发规则（desktop `state.item(row)`）：`row.is_secret` → `preview = SECRET_MASK`（`"•••••• 已隐藏"`）、`text = None`、`ocr_text = None`、`link = None`、`ranges = []`、`secret = true`；其余照旧。搜索命中 secret 时 `search_with` 不产 highlight（不返回正文片段 / 高亮范围）。
- 复制 / 粘贴 / 导出（显式包含时）/ 编辑等后端路径直接读 store 行，输出原文；UI 的「复制」「粘贴」按钮对掩码条目保持可用（后端按 id 取原文）。
- 编辑：详情掩码态不显示「编辑」（`item.text` 为 None）；显示（reveal）后可按原文编辑。
- 导出：`clipboard_export(target_dir, include_secret: Option<bool>)`，默认 `false` 跳过 `is_secret` 条目（图片也不拷）；显式 `true` 才包含；结果 `items` 为实际导出条数，message 附「跳过敏感 N 条」。`ExportItem` 增 `#[serde(default)] is_secret`，`from_row` / `to_row` 往返保留，旧包缺省 false；`import_rows` 写入 `is_secret`。缓存表 `clip_url_meta` 不进导出包（缓存可重建）。
- UI：卡片与详情默认掩码；详情「显示」按钮 → 调 `clipboard_reveal_secret` 得原文 → 30s 后自动回掩码（`ui/src/lib/clipboard/secret.ts` 纯 TS 计时器：`REVEAL_MS = 30_000`，`createReveal()`：`reveal(id, now)` / `visible(id, now)` / `clear()`，到期返回 hidden）；切换选中条目 / 面板失焦 / 重新加载时立即清除；「隐藏」手动立即清除。卡片右上角加「敏感」小标。
- 掩码常量：core `clipboard::SECRET_MASK`；UI `secret.ts` 用同一字符串。

## 5. G9 阶段 A 口令锁屏

### 5.1 口令存储（yilan-store `lock.rs`）

- 独立文件：`<config_dir>/yilan/clipboard-lock.json`（`yilan_platform::paths::clipboard_lock_path()`），创建即 **0600**（unix `OpenOptionsExt::mode(0o600)`），写临时文件再 rename。
- KDF：**PBKDF2-HMAC-SHA256**（现有依赖 `hmac` + `sha2`，无新 crate），随机 16 字节 salt（getrandom），**600_000 次迭代**，32 字节输出；文件 JSON：`{version:1, kdf:"pbkdf2-hmac-sha256", iterations:600000, salt:<base64>, hash:<base64>}`；不存明文口令。
- `PasscodeStore { path, iterations }`：`new(path)`（600k）/ `with_iterations(path, n)`（测试用）；`exists()`、`set(passcode)`、`verify(passcode) -> Result<bool,String>`（常数时间比较）、`clear()`；口令长度白名单 4..=128 字符（core `passcode_problem`）。文件损坏 / 缺失：`verify` 返回 `Ok(false)` 或 Err 按实现，但绝不放行。
- 文件删除失败返回 Err；不写日志口令。

### 5.2 纯状态机（core `clipboard/lock.rs`）

- `clamp_timeout(secs) -> i64` = `secs.clamp(30, 3600)`；`LOCK_TIMEOUT_DEFAULT_SECS=300`。
- `passcode_problem(passcode) -> Option<&'static str>`：字符数 <4 / >128 → 中文原因；合法 → None。
- `LockGate { failures, blocked_until }`：`on_failure(now)` 失败数 +1，返回退避秒数：前 3 次 0；第 4 次起 `min(2^(failures-4), 60)` 秒（4→1s、5→2s、6→4s … 10→60s）；`retry_after(now)` 剩余秒（向上取整，最小 0）；`is_blocked(now)`；`on_success()` 清零。
- `should_auto_lock(locked, enabled, has_passcode, last_activity, now, timeout_secs) -> bool`：未锁 && 开启 && 有口令 && `now - last_activity >= clamp_timeout(timeout_secs)`。

### 5.3 桌面运行态（desktop `clipboard/lock.rs` + commands）

- `ClipboardState.lock: LockRuntime { store: Option<PasscodeStore>, locked: AtomicBool, last_activity: Mutex<f64>, gate: Mutex<LockGate> }`。
- 启动：`lock_enabled && has_passcode` → 初始 `locked=true`（重启即锁）；`last_activity=now`。
- `status(enabled, timeout_secs, now) -> ClipLockStatus { locked, enabled, has_passcode, timeout_secs, retry_after_secs }`：若 `!enabled || !has_passcode` → 强制解锁；否则若 `!locked && should_auto_lock(...)` → 置锁。
- 命令：
  - `clipboard_lock_status() -> ClipLockStatus`（面板每 1.5s 轮询 + 挂载时先查）；
  - `clipboard_lock_set_passcode(current: String, passcode: String) -> ClipLockResult`：已有口令先验 `current`（走退避）；新口令过 `passcode_problem`；成功写文件；不清 `lock_enabled`。
  - `clipboard_lock_clear_passcode(current: String) -> ClipLockResult`：验 `current` 成功后删文件、置 `locked=false`、设置 `lockEnabled=false`；失败原因中文。
  - `clipboard_lock() -> ClipLockStatus`：`enabled && has_passcode` 时立即置锁（否则无操作）；
  - `clipboard_lock_unlock(passcode: String) -> ClipLockResult`：未锁 → ok；退避期内 → `ok=false, retry_after_secs=N, message="请 N 秒后再试"`；验错 → `ok=false, message="口令错误"`（或带退避提示），走 `LockGate.on_failure`；验对 → 解锁、`on_success()`、`last_activity=now`。
  - `clipboard_lock_touch() -> ClipLockStatus`：未锁时刷新 `last_activity=now`；锁定不动。
  - `ClipLockResult { ok: bool, message: String, retry_after_secs: u64 }`；`ClipLockStatus` 见上（core model）。
- 锁定守卫：`clipboard_list` / `clipboard_get` / `clipboard_search` / `clipboard_search_mode`（search_with）/ `clipboard_paste` / `clipboard_thumbnail` / `clipboard_export` / `clipboard_import_preview` / `clipboard_import` / `clipboard_reveal_secret` / `clipboard_set_secret` 在锁定状态返回空 / 失败（`locked` 读取经 `status(...)` 同步自动锁）。
- 采集不受锁影响（继续采集）；UI 锁定态不请求列表、清空已加载 `items`。
- 锁屏 UI：`ClipboardPage` 挂载先查 `lockStatus`，`locked` 时不 `reload`，渲染全局面板遮罩（标题「已锁定」、口令输入框（type=password，唯一可交互控件）、解锁按钮、错误文案 / 退避倒计时）；`setInterval` 1.5s 轮询；解锁成功清空口令并 `reload()`；任何 keydown 在锁定态只允许 overlay 输入（不触发 Quick Mode / 粘贴 / 删除快捷键）；非锁定态 pointerdown / keydown 节流调用 `clipboard_lock_touch()`。
- 设置页「口令锁屏」卡片：状态（已设置口令 / 未设置）、启用开关（未设口令时禁用并提示）、超时自动锁定 Stepper（30–3600 秒，单位秒）、设置 / 修改口令（新口令 + 确认；已有口令时多一个「当前口令」输入）、清除口令（需当前口令与确认）；成功统一 toast 文案。首次设置口令成功后如 `lockEnabled=false` 自动 `patch({clipboard:{lockEnabled:true}})`。

## 6. 测试范围（只覆盖核心流程与关键分支）

- core `clipboard::urlmeta`：URL 白名单 / SSRF 边界（localhost、私网 v4/v6、mapped、file/ftp、userinfo、端口、合法公网）/ 域名提取 / TTL / HTML title、og:image、favicon 相对解析 / HTML 实体解码 / 非法值回退。
- core `clipboard::secret`：掩码文案、30s 到期纯函数（`reveal_expired`）、导出是否包含策略。
- core `clipboard::lock`：timeout clamp、口令长度、退避阶梯、自动锁边界。
- store：v10→v11 迁移幂等（列 / 表 / 二次迁移 schema 不变）、`set_secret` 幂等、`put_url_meta` 往返 + 覆盖、`import_rows` 保留 `is_secret`。
- store `lock`：设置口令 → verify 正确 / 错误 / 空串 / 损坏文件；文件 0600；`with_iterations` 低迭代测试。
- desktop：`backup::export` 默认跳过 secret / 显式包含 / 旧包缺省 false 导入；`LockRuntime` 开机锁、解锁、错误退避、空闲自动锁、清除口令；`state.item` 掩码规则（可选）。
- UI：`secret.ts` 30s 计时 / 切换条目清除 / 手动隐藏；`mock` 类型与新 API。

## 7. 验收命令与真实输出（2026-12-18，本 worktree）

命令均在 `/Users/bsfeng/IdeaProjects/look-wt-m164-clip-link-secret` 执行；Rust 用 `CARGO_TARGET_DIR=/Users/bsfeng/IdeaProjects/look/target` 复用共享编译缓存，日志落 `/tmp/m164-clip-logs/`，用 `(cmd > log 2>&1; echo exit=$?)` 取真实退出码。UI 因 worktree 缺 `node_modules`，软链主仓 `ui/node_modules` 后用 `pnpm --dir ui --config.verify-deps-before-run=false …` 等价运行。

| 命令 | 真实结果 |
|---|---|
| `cargo ck` | exit 0（无 warning） |
| `cargo lint`（clippy -D warnings） | exit 0 |
| `cargo fmt --all -- --check` | exit 0 |
| `cargo test -p yilan-core clipboard` | 83 passed / 0 failed |
| `cargo test -p yilan-store` | 77 passed / 0 failed |
| `cargo test -p yilan-desktop clipboard` | 33 passed / 0 failed / 1 ignored（live 冒烟） |
| `cargo test -p yilan-desktop settings` | 26 passed / 0 failed |
| `HTTPS_PROXY=http://127.0.0.1:7890 HTTP_PROXY=http://127.0.0.1:7890 cargo test -p yilan-desktop link_preview_live -- --ignored --nocapture` | 1 passed；`live title = Example Domain`（测试预算 8s；生产 2s 预算见未验证） |
| `pnpm --dir ui --config.verify-deps-before-run=false check` | 0 errors / 0 warnings，exit 0 |
| `pnpm --dir ui --config.verify-deps-before-run=false test` | 128 passed / 0 failed，exit 0 |
| `pnpm --dir ui --config.verify-deps-before-run=false build` | exit 0（built，约 4s） |

新增测试覆盖：core `urlmeta`（URL 白名单 / SSRF 边界 / 域名 / TTL / title+og:image+favicon / HTML 实体）、`secret`（掩码 / 30s 到期 / 导出策略）、`lock`（timeout clamp / 口令长度 / 退避阶梯 / auto-lock 边界）；store `v10_upgrades_to_v11_and_is_idempotent`、`set_secret_marks_and_survives_recopy`、`url_meta_cache_round_trips_and_overwrites`、`lock::tests`（PBKDF2 已知向量 / set-verify-clear / 盐变化 / 0600 / 损坏文件失败关闭）；desktop `LockRuntime` 5 例（开机锁、退避、空闲自动锁、关闭/无口令不锁、设置/清除需当前口令）、`export_skips_secret_unless_included_and_import_keeps_flag`、`redirect_targets_are_revalidated`；UI `secret.test.ts`（30s 边界、切换替换、清除）。

## 8. 实现落点（file:line）

- 设置键：`crates/yilan-core/src/settings2/keys/table.rs:160-162`；行登记 `keys/rows.rs:389`（第 81 行）；`keys/tests.rs`（176 / 81）；`settings2/features.rs`（ClipboardSettings 字段 / default / normalize）；旧 `ClipSettings` 与映射：`crates/yilan-core/src/clipboard/model.rs`、`apps/yilan-desktop/src/settings/compat.rs`；UI `ui/src/lib/settings/{defaults,types,catalog}.ts`、`settings/search.test.ts`（92 项）。
- 纯逻辑：`crates/yilan-core/src/clipboard/urlmeta.rs:35` previewable_url、`:55` is_public_host、`:83` is_public_ip、`:157` parse_page；`secret.rs:16` reveal_expired / `:21` include_in_export；`lock.rs:34` backoff_secs / `:43` should_auto_lock / `:59` LockGate。模型 `model.rs`（ClipLinkMeta / ClipLockStatus / ClipLockResult / ClipItem.secret+link / ClipRow.is_secret）；导出 `export.rs`（ExportItem.is_secret）。
- Store：`crates/yilan-store/src/lib.rs:31` schema 11、`:1282` v11 迁移（is_secret + clip_url_meta 幂等）、`:280` set_secret、`:298` get_url_meta、`:309` put_url_meta、`:1311` url_meta_from；`backup.rs:51` import_rows 写 is_secret；`lock.rs:36` PasscodeStore（PBKDF2-HMAC-SHA256 600k / salt 16B / 0600 原子写 / 常数时间比较）、`:140` pbkdf2_sha256。
- Desktop：`clipboard/mod.rs:121` item_with_mask（掩码 + 清 text/image/ocr/link/ranges）、`:190` link_meta、`:200` lock_status、`:209` is_locked；`clipboard/lock.rs:12` LockRuntime（`:63` status 含自动锁、`:135` set_passcode、`:162` clear_passcode、`:189` unlock）；`clipboard/linkpreview.rs:31` start worker、`:40` enqueue、`:45` warm、`:216` fetch_meta、`:283` build_client（DNS 全量公网校验 + resolve 钉住 + 复用 `yilan_billing::proxy::detect()`）；采集 `capture.rs:178` 入队；列表 `commands.rs:105` warm；搜索 `commands.rs:269` 跳过 secret highlight。
- 命令：`clipboard/commands.rs:466` clipboard_set_secret、`:489` clipboard_reveal_secret、`:505` clipboard_lock_status、`:511` clipboard_lock_set_passcode、`:521` clipboard_lock_clear_passcode、`:536` clipboard_lock、`:547` clipboard_lock_unlock、`:556` clipboard_lock_touch、`:606` clipboard_export（includeSecret）；注册在 `apps/yilan-desktop/src/lib.rs`。导出跳过：`clipboard/backup.rs:35` export。
- UI：`ui/src/lib/clipboard/DetailStrip.svelte:225` 掩码 / `:230` 链接卡片 / `:325` 显示 / `:334` 敏感切换；`ClipboardPage.svelte:1036` 锁屏层 / `:123` displayItem / `:263` beginReveal；`ClipCard.svelte` 敏感徽标；`secret.ts:17` beginReveal；`types.ts` / `api.ts`；`mock.ts`（secret / link / lock 状态与命令）；设置页 `ui/src/lib/settings/pages/ClipboardPage.svelte:279` 链接预览、`:288` 口令锁屏卡片。
- 代理 / 网络：链接预览走 `yilan-billing::proxy::detect()`（环境变量 → macOS 系统代理 → 直连），与额度抓取同一套代理探测。

### 未验证项

- **真机 App / 真实面板 UI 截图未做**：本轮只跑 `svelte-check` / `ui test` / `ui build`；未启动真实 Tauri 窗口，未逐屏读图（锁屏层居中、链接卡片与敏感掩码在 520×620 面板内的实际排版 / 中文字号 / og:image 加载、真实 WebView 焦点与 `tick` 聚焦）。
- **2s 生产超时下真实网页抓取未通过本机实测**：临时调试（已删）经 `127.0.0.1:7890` 显示 `build 10.28ms / send 1.91s status 200`；生产 `FETCH_TIMEOUT_MS=2000` 的本机代理环境首包会超时（2s 版本 live 测试返回「超时」）。同上改用 `fetch_meta_with_timeout(..., 8000)` 冒烟成功、`title = Example Domain`。生产 2s 预算下「抓取成功 → 写缓存 → emit → 卡片出现」的本机时序未实测。
- **真实剪贴板 → 采集 → 链接入队 → 抓取 → store → emit → 列表刷新**端到端未在真实 App 验证；只测了纯逻辑、worker 核心函数与 live parse。
- **DNS rebinding 防护为尽力而为**：解析后全部地址须公网并用首个地址 `ClientBuilder::resolve` 钉住；未做多 A 记录轮换 / CNAME 链路的动态复核测试。
- **口令锁屏真机交互**：锁定后输入焦点、Enter 解锁、错误退避倒计时、1.5s 轮询、重启即锁未在真实 Tauri 进程验证；只测了 `LockRuntime` 与 `PasscodeStore` 单测。
- **0600 文件权限**只断言了 unix；Windows / 非 unix 未验证。
- **通用设置写入未加口令校验**：`clipboard_settings_set` / `settings_patch` 仍可直接把 `lockEnabled` 置 false（本机已登录用户可改；口令锁是界面遮罩不是权限边界，见下）。

### 未做项 / 后续

- **G9 B 库静态加密不在本批**：SQLite（`clipboard.db`）与图片目录仍是明文；`strings clipboard.db` 仍能读到正文，敏感标记与口令锁屏只是展示层掩码 / 界面锁。清口令需当前口令或手动删 `<config_dir>/yilan/clipboard-lock.json`；忘记口令不会丢数据（因为数据未加密）。
- **自动 DLP / 自动识别敏感**未做（手动标记，PastePal 式）。
- **og:image / favicon 由 WebView 直接加载远程 URL**（不是后端代拉）；`img` onerror 隐藏。远程图片可达性 / CSP（当前 csp=null）/ 隐私影响未真机验证。
- **链接预览缓存不随导出包迁移**；导出只含条目（`clip_url_meta` 可重建）。
- **ClipCard 链接小徽标**（可选）未做；仅加了「敏感」徽标。
- **导出 / 导入 UI 流程**（含 `includeSecretExport` 勾选、消息里的「跳过敏感 N 条」）只过类型检查 / build，未真机点击。
- **图片敏感条目的 reveal**：后端 `clipboard_reveal_secret` 返回未掩码 item（含 image_path），详情「显示」可看图；未真机验证图片另存 / 缩略图在锁定与掩码态的边界表现。
- **口令强度**：仅 4..=128 字符长度规则，无复杂度要求；退避状态不持久化（重启清零）。
- **锁定期间未逐个加锁的命令**：`clipboard_sources/tags/collections/snippets/...` 等仅返回元数据或 UI 不可达；已守卫 list / get / search / paste / thumbnail / export / import_preview / import / reveal_secret / set_secret。
- **并发 / 时序**：链接抓取 worker 单线程、有界队列 16；队列满丢本次并在下次 `warm()` 重试；未做抓取失败的重试退避以外的降级队列持久化。
