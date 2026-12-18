# M16.4 · 剪贴板静态加密（G9 阶段 B）契约与验收证据

> 分支 `m164/clip-encrypt`，worktree `/Users/bsfeng/IdeaProjects/look-wt-m164-clip-encrypt`。
> 规格来源：docs/research/05 §G9 B。前置：`docs/m16/m164-clip-link-secret.md`（G9 阶段 A 口令锁屏）。
> 本轮**只**补静态加密；阶段 A 的链接预览 / 敏感掩码 / 口令锁屏语义除下文列出的改动外不变。

## 0. 语义定稿（不变量）

- **口令存在 ⇔ 静态加密**：设置口令即把 `clipboard.db`（SQLCipher 整库）与图片目录的原图 / 缩略图
  （AES-256-GCM 单文件）转成密文；清除口令前先解密回明文；改口令 = 用新 key 整库重封装 + 图片重新封口。
- **没有「以为加密其实没有」**：`ClipboardState::lock_status().encrypted` 由 Store 本身（`is_encrypted()`）给出；
  `clipboard.lockEnabled` 在设置口令时由后端自动置 true；存在口令时通用设置写入（`settings_patch` /
  `clipboard_settings_set` / `settings_reset_section`）不能把 `lockEnabled` 关掉，必须走 `clipboard_lock_clear_passcode`。
- **锁定 = 丢 key + 丢连接**：锁定时（手动 / 空闲超时 / 启动即锁）`Store::close()` 先
  `PRAGMA wal_checkpoint(TRUNCATE)` 再丢弃 `Connection`，`ClipboardState.keys` 清空；解锁用口令派生 key 重建连接。
- **锁定期间不采集**（相对阶段 A 的行为变更）：采集循环 / 按需采集 / 手动 `clipboard_capture_now` 在锁定态直接跳过
  （此时没有可写的连接与 key）；解锁后轮询模式按 change_count 重新捕获一次。已存条目锁定不可读（守卫同阶段 A）。
- **重启即锁**：启动时库文件头不是 SQLite 明文头 → `Store::open_locked`（无连接、无 key），即便设置里
  `lockEnabled=false` 也按 `enabled = lockEnabled || encrypted` 强制锁定；口令文件缺失时仍返回 `locked=true`
  （但无法解锁——忘口令 / 删口令文件 = 丢数据，见 §11 恢复路径）。
- **明文备份**：每次重封装前把旧库改名为同目录备份（见 §3 命名），**备份是明文**（启用时是旧明文库），
  返回路径给 UI / 命令；确认数据无误后用户可自行删除。导入前的 `VACUUM INTO` 备份在加密库上仍是密文（测试证实）。
- **导出包始终明文**（仅解锁态可导出）：`items.json` + `images/` 解密后的图片；导出前 UI/命令已由 `is_locked` 守卫。
  导入包是明文；导入到加密库时图片直接落密文、缩略图也封口。加密包导出 / 口令保护导出未做（见 §11）。

## 1. 设置键 / 命令 / Schema

### 1.1 设置键（无新增）

- `KEYS` / `CONTRACT_ROWS` / `table.rs` / `rows.rs` **不变**（不新增键）。
- `clipboard.lockEnabled` 语义收紧：口令存在时恒为 true（后端自动置位 / 通用设置写入拒绝关掉 / 清除口令时置 false）；
  `clipboard.lockTimeoutSecs` 不变（30–3600，默认 300）。

### 1.2 命令（既有命令语义变化，无新增 Tauri 命令）

| 命令 | 加密后的行为 |
|---|---|
| `clipboard_lock_set_passcode(current, passcode)` | 首次：验新口令 → 库 / 图片加密 → 写口令文件 → `lockEnabled=true`。已有口令：验 current（走退避）→ 用新口令重加密库 / 图片 → 原子替换口令文件。任一步失败回退（见 §3）。锁定态改口令也可：先验 current 得到旧 key，用旧 key 打开连接后再重封装（没有旧口令的首次设置库本为明文）。 |
| `clipboard_lock_clear_passcode(current)` | 验 current → 图片 / 库解密回明文 → 删除口令文件 → `lockEnabled=false`。失败回滚到加密态。锁定态也可（先验 current → 用旧 key 打开连接再解密）。 |
| `clipboard_lock_unlock(passcode)` | 口令校验 + 退避（同阶段 A）→ 派生的 db key 重开加密库 → 补加密迁移中断遗留的明文图片；打开失败回到锁定态并返回中文错误。 |
| `clipboard_lock()` | 立即锁定并丢弃连接 / key（`lock_status()` 收尾）。 |
| `clipboard_lock_status()` | 返回值新增字段（见 1.3）；结算自动锁时顺带关库丢 key。 |
| `clipboard_thumbnail(id)` | 加密态返回 `data:image/png;base64,...`（解密 → PNG data URI，不写明文文件）；明文态仍返回缩略图绝对路径。 |
| `clipboard_image_save(id, dir)` | 加密态先解到 0600 临时文件再走既有 `save_image_copy`，落盘后立即删除临时文件。 |
| `clipboard_export` | 仅解锁态；包内为明文（`items.json` + 明文图片）；加密态导出时逐张解密写包。 |
| `clipboard_import_preview / import` | 仅解锁态；包内明文图片导入加密库时立即封口 + 生成封口缩略图；导入前备份为密文库（VACUUM INTO）。 |
| `clipboard_paste` | 图片分支读 `images::read_plain`（按 key 解密）；文本 / 富文本 / 文件不变。 |
| OCR worker | 密文图片先解到 0600 临时文件再 `recognize_png`，识别后立即删除。 |
| `clipboard_list / get / search…` | 不下发加密图片的密文文件路径（`image_path` / `thumb_path` = null）；`ClipCard` 按 id 懒取 `clipboard_thumbnail` 的 data URI。 |

### 1.3 模型字段（`yilan-core` `ClipLockStatus`，serde 兼容旧前端）

| 字段 | 类型 | 含义 |
|---|---|---|
| `encrypted` | bool（`#[serde(default)]`） | 库文件是加密模式（口令存在即 true，锁定态也为 true） |
| `backup_path` | `Option<String>`（`#[serde(default)]`） | 最近一次「启用加密前」的明文库备份路径；没有则 null |

- `ui/src/lib/clipboard/types.ts` 的 `ClipLockStatus` 同步；`mock.ts` 的 `mockLockStatus()` 同步
  （`encrypted = mockPasscode !== null`，`backup_path: null`）。

### 1.4 Store schema

- **无变更**：`LATEST_SCHEMA_VERSION` 保持本分支合入后的 12；没有新表 / 新列（SQLCipher 是页级加密）。
- `rusqlite` 依赖特征从 `bundled` 改为 `bundled-sqlcipher`（SQLCipher 4.21.0 / SQLite 3.54.1，
  `sqlcipher-src 421.0.0` 来自 lockfile；macOS 走 CommonCrypto / Security / CoreFoundation，不引入 OpenSSL）。
- 已加密的库文件头 16 字节是 SQLCipher 随机 salt（不是 SQLite 明文头）：`yilan_store::cipher::is_encrypted_db`
  据此识别；`Store::open` 遇到加密库返回「剪贴板数据库已加密，需要口令解锁」而不是覆盖 / 迁移。

## 2. 密钥与算法（`yilan-store`）

- 口令 verifier 仍为 PBKDF2-HMAC-SHA256 · 随机 16B salt · 600_000 次（`clipboard-lock.json`，0600）。
- **加密密钥另走域分隔**：`master = PBKDF2-HMAC-SHA256(passcode, "yilan-clipboard-file-key-v1\0" + salt)`，
  `db_key = HMAC-SHA256(master, "db")`、`image_key = HMAC-SHA256(master, "image")`。**不复用 verifier 哈希**
  （否则拿到口令文件即可解密）。口令文件不存 key；`ClipKey` 的 Debug 输出 redacted。
- 加解密：SQLCipher 原始 key 用 `PRAGMA key = "x'<64 hex>'"`（不走 SQLCipher 自带 PBKDF2）；
  SQLCipher 4 默认页加密（AES-256-CBC + HMAC-SHA512）。图片文件：`magic "YLANE001"(8) || nonce(12) || ciphertext || tag(16)`，
  AES-256-GCM、随机 nonce、AAD = magic；每次写入 nonce 不同。
- 迭代次数测试用 `PasscodeStore::with_iterations` / `ClipboardState::from_paths(..., iterations)` 降为 100–200；
  生产 600_000。

## 3. 迁移 / 回退状态机

### 3.1 Store::rewrap(new_key: Option<&[u8;32]>)

1. 对当前连接（明文或已解锁密文）导出到同目录临时库：`ATTACH DATABASE ? AS rewrap_target KEY ?` +
   `SELECT sqlcipher_export('rewrap_target')` + 手动带 `PRAGMA rewrap_target.user_version = N`（sqlcipher_export 不搬 user_version）。
2. 用目标 key 重新打开临时库校验 `user_version` 与原库一致、且文件头与目标形态（密文 / 明文）一致；不符删临时库返回错误，旧库未动。
3. `close()`（checkpoint TRUNCATE）→ 删除旧 `-wal` / `-shm` → 旧库 **rename** 为
   `<config_dir>/yilan/clipboard-pre-encrypt-<epoch>.db`（重名追加序号；改口令 = `pre-rekey`；清除口令 = `pre-decrypt`）。
4. 临时库 rename 为 `clipboard.db` → 用目标 key 重开 + configure/migrate；任一步失败：恢复备份、用旧 key 重开旧连接并返回错误。
5. 返回备份路径（`ClipboardState.encryption_backup()` 取最新一份 `pre-encrypt` 给 UI）。

### 3.2 口令生命周期（desktop `clipboard/cipher.rs`，`cipher_op` 串行）

- **设置 / 修改**：验 current（已有口令）→ `images::decrypt_existing(old_key)` → `store.rewrap(Some(new_key.db()))`
  → `PasscodeStore::stage(next)` 已生成的记录 `commit()`（原子写新 salt 的 verifier）→ `images::encrypt_existing(new_key)`。
  - rewrap 失败：图片用旧 key 重新加密封回，口令文件未动，旧连接仍可用。
  - commit 失败：库 rewrap 回旧 key（首次则回明文），图片回旧 key 封口，返回错误。
  - 图片加密半途失败：仍返回 ok 但 message 带「部分图片将在下次解锁时补加密」；下次 unlock / 启动补加密
    `encrypt_existing`（只处理明文文件，幂等）。
- **清除**：验 current → 图片解密为明文 → `store.rewrap(None)` → 删除口令文件 → `lockEnabled=false`。
  - rewrap 失败：图片用旧 key 重新封口，库仍是密文。
  - 删口令文件失败：库 rewrap 回旧密文 key + 图片重新封口。
- **图片加密格式兼容**：读路径识别 `YLANE001` 头才解密，否则按明文（迁移中断 / 崩溃遗留的明文图片仍可读，
  下次 unlock 补加密）。`encrypt_existing` 跳过已封口文件并清理 `.tmp` 遗留；`decrypt_existing` 用旧 key 解开密文。
- **启用前 / 导入前备份**：启用时旧库明文备份保留在 `<config_dir>/yilan/`；UI 设置页显示路径与「确认后可删」提示。

## 4. 图片 / 缩略图 / 其它落盘面

- `images::prepare(bytes, dir, Some(key))`：原图与缩略图都封口；`ensure_thumbnail` 读明文（必要时解密）→ 生成 PNG → 封口写盘。
- `ClipItem.image_path` / `thumb_path` 在加密态为 null（磁盘上是密文，不暴露给 WebView）；
  `ClipCard` 对 `kind=image && thumb_path 为空` 的条目调 `clipboard_thumbnail` 获取 data URI（详情区既有逻辑不变）。
- 另存图片（`clipboard_image_save`）与 OCR 会短暂写 0600 临时明文文件，用完立即删除（见 §10 未验证项）。
- **不落明文**：db / wal / shm 与图片目录在启用加密后都不含可搜索明文（store 集成测试有 `strings` 取证）。

## 5. CLI（`--cli`）

- `token` / `billing` / `metrics` 读剪贴板库：加密库要求环境变量 `YILAN_CLIP_PASSCODE`；
  - 缺失：stderr `yilan: 剪贴板数据库已加密：请设置环境变量 YILAN_CLIP_PASSCODE 后重试`，退出码 **1**；
  - 口令错：stderr `yilan: 口令错误：无法解锁已加密的剪贴板数据库`，退出码 **1**；
  - 正确：按 `clipboard-lock.json` 的 salt 派生 key 用 `Store::open_encrypted` 打开，输出与明文库同口径。
  - 加密库的 token 首次播种跳过（`seed_if_needed` 只对明文库；不写库）。
- `status` / `version` / `help` / `ocr` 不读剪贴板库，不需要口令（`status` 的 `clipboard_db` 仍是文件摘要）。
- 明文库行为不变（`Store::open`）。

## 6. UI

- 设置 → 剪贴板 → 口令锁屏卡片：
  - meta 显示「静态加密已启用 / 已设置口令 / 未设置口令」；
  - 口令 hint 说明 PBKDF2 verifier + 派生数据库 / 图片密钥、忘口令无法解密、恢复路径；
  - 加密态显示说明（SQLCipher 整库 + 图片 AES-256-GCM、锁定 / 退出后内存不留密钥、锁定时暂停采集）与
    「启用前的明文库备份：<path>（确认数据无误后可自行删除）」（`lockStatus.backup_path` 非空时）；
  - 「启用口令锁屏」开关在加密态禁用（关闭需走清除口令 → 验口令 → 解密为明文）；文案同步；
  - 保存 / 清除口令成功的 notice 改用后端 `result.message`（含加密 / 回退状态）。
- 面板锁屏层沿用阶段 A（`ClipboardPage.svelte`）；加密态锁定同样走 `locked` 遮罩。

## 7. 测试范围（新增）

- store `cipher::tests`：封口 round-trip / 明文不出现 / 随机 nonce；错 key、篡改、短输入拒绝；SQLite 头识别；
  `db_key_expr`。
- store `tests/clipboard_crypto.rs`（真实文件取证）：
  - 启用加密：`strings clipboard.db` 与 db/wal/shm 扫描搜不到正文 / RTF / HTML；明文备份可读；错 key 打开失败且文件字节不变；
    `open_locked` → `unlock_with_key` → `close` → 再解锁；进程内当前连接仍可读。
  - 改口令（旧 key 打不开新库，旧 key 的 `pre-rekey` 备份仍可读）→ 清除口令（`pre-decrypt` 加密备份、明文库 `Store::open` 可读）。
  - `backup_to`（VACUUM INTO）在加密库上仍是密文且可读。
  - 只读目录导致 rewrap 失败：旧库字节未变、连接仍可用、无 `.rewrap-` 临时文件。
  - 密钥派生稳定 / db 与 image 不同 / 不等于 verifier 十六进制 / 换 salt 后全变。
  - `#[ignore]` 1 万条性能：debug 下明文全表扫描 6.1ms vs 加密 8.8ms；宽查询（limit 100）32.3ms → 35.6ms；
    加密列表页 100 条 33.1ms；重开加密库首次查询 8.8ms。插 1 万条明文 2.46s（debug）。
- desktop `clipboard::cipher::tests`（`from_paths` 临时目录 + 低迭代，完整生命周期）：
  - 文本 + 真 PNG 种子 → `set_passcode` → db / 图片密文取证（含 `image::load_from_memory` 失败）→ 明文备份可读；
    加密态 `state.item` 不下发 image_path / thumb_path、`thumbnail_data_uri` 返回 data URI；
    锁定后连接 / key 丢弃、错口令拒绝且库字节不变、正口令恢复文本 + 图片；重启（新 `ClipboardState`）仍锁、解锁可读。
  - 改口令 → 旧口令解锁失败 / 新口令可读 → 错口令清除被拒 → 正口令清除后库 / 图片回到明文可被 `Store::open` / 图片解码器读。
  - 模拟中断遗留的明文图片在解锁时补加密。
  - 加密态导出包为明文（items.json 含正文、图片可解码）；导入另一加密库后原图 / 缩略图都是密文；导入前备份是密文。
- desktop `clipboard::images::tests`：加密 prepare 后原图 / 缩略图封口且普通解码失败；`read_plain` 错 key / 无 key 失败；
  data URI 可解码；decrypt → encrypt 回到明文 / 密文；幂等；混合态（明文 + 密文）可读并在补加密时补齐。
- desktop `cli::tests`：加密库缺口令 / 错口令的中文错误；正口令打开后可读 token 事件、`billing_report_with_store` available；
  旧明文入口给 error 不 panic。
- desktop `clipboard::backup` / `paste` / `lock` 既有测试按新签名更新并全部通过（secret 标记 / 导入 / 退避等回归）。

## 8. 验收命令与真实输出（2026-12-18，本 worktree）

Rust 用 `CARGO_TARGET_DIR=/tmp/m164-clip-encrypt-target`（**独立 target，不写主仓**；首次编译独立缓存），
日志落 `/tmp/m164-clip-encrypt-*.log`，统一 `(cmd > log 2>&1; echo exit=$? >> log)` 取真实退出码。
UI 因 worktree 缺 `node_modules`，软链主仓 `ui/node_modules` 后 `pnpm --dir ui --config.verify-deps-before-run=false …`。

| 命令 | 真实结果 |
|---|---|
| `cargo test -p yilan-store` | 83 passed / 0 failed（lib）+ 5 passed / 0 failed + 1 ignored（crypto 集成，含 perf） |
| `cargo test -p yilan-store --test clipboard_crypto ten_thousand -- --ignored --nocapture` | 1 passed；数字见 §7 |
| `cargo test -p yilan-desktop clipboard` | 40 passed / 0 failed / 1 ignored（live 冒烟） |
| `cargo test -p yilan-desktop cli` | 63 passed / 0 failed / 1 ignored |
| `cargo test -p yilan-desktop settings` | 27 passed / 0 failed |
| `cargo test -p yilan-core clipboard` | 83 passed / 0 failed（既有，未改口径） |
| `cargo ck` | exit 0（workspace --all-targets） |
| `cargo lint` | exit 0（clippy -D warnings） |
| `cargo fmt --all -- --check` | exit 0 |
| `pnpm --dir ui --config.verify-deps-before-run=false check` | 0 errors / 0 warnings，exit 0 |
| `pnpm --dir ui --config.verify-deps-before-run=false test` | 139 passed / 0 failed，exit 0 |
| `pnpm --dir ui --config.verify-deps-before-run=false build` | exit 0（built in 2.46s） |

## 9. 实现落点（file:line）

- 存储加密：`crates/yilan-store/Cargo.toml`（`rusqlite features = ["bundled-sqlcipher"]`）；
  `crates/yilan-store/src/cipher.rs:23` is_encrypted_db、`:51` seal、`:72` open、`:96` backup_path、`:121` latest_backup；
  `crates/yilan-store/src/lib.rs:219` open、`:229` open_encrypted、`:236` open_locked、`:271` is_encrypted、`:289` unlock_with_key、
  `:306` close、`:324` rewrap、`:276` path；连接守卫 `ConnGuard` 在 `:137`。
- 密钥派生 / 口令文件：`crates/yilan-store/src/lock.rs:39` ClipKey、`:61` PendingPasscode（`:69` commit）、`:110` stage、
  `:132` unlock、`:201` KEY_DOMAIN、`:204` derive_keys。
- 桌面状态：`apps/yilan-desktop/src/clipboard/mod.rs:38` ClipboardState（`:75` from_paths、`:130` image_key、`:139` open_storage、
  `:165` close_storage、`:289` lock_status、`:314` encryption_backup、`:204` item_with_mask 不再下发密文路径）；
  `clipboard/cipher.rs:13` set_passcode、`:93` clear_passcode、`:136` unlock；
  `clipboard/lock.rs:101` passcode_store、`:106` verify_current_key、`:206` unlock_with_key、`:259` accept_unlocked、`:268` relock。
- 图片：`apps/yilan-desktop/src/clipboard/images.rs:29` prepare、`:104` write_sealed_atomic、`:131` read_plain、
  `:148` ensure_thumbnail、`:170` thumbnail_data_uri、`:180` encrypt_existing、`:230` decrypt_existing；
  采集 `capture.rs`（锁定跳过 + prepare key）；粘贴 `paste.rs:103` write_row_with；OCR `ocr.rs:88` run_job；
  命令 `commands.rs:568` clipboard_thumbnail（data URI）、`:593` clipboard_image_save（临时明文 0600）、
  锁命令 `commands.rs:511-567` 调 `cipher::*`；导出 / 导入 `backup.rs:21` BackupEnv.image_key、`:37` export、`:159` import。
- 设置守卫：`apps/yilan-desktop/src/settings/commands.rs` settings_patch / settings_reset_section（口令存在时拒绝关
  `lockEnabled` / 重置 clipboard）；`clipboard/commands.rs` clipboard_settings_set 强制 lockEnabled=true；
  `settings/migrate.rs` 遇到加密库不读旧设置行。
- CLI：`apps/yilan-desktop/src/cli/mod.rs:244` open_cli_store（`:251` open_cli_store_from）；
  `cli/report.rs` token_report_with_store / billing_report_with_store；`cli/metrics.rs` metrics_report_with_store。
- 模型 / UI：`crates/yilan-core/src/clipboard/model.rs:387` encrypted、`:390` backup_path；
  `ui/src/lib/clipboard/types.ts:203`、`mock.ts:255`；`ClipCard.svelte` 懒取缩略图 data URI；
  `ui/src/lib/settings/pages/ClipboardPage.svelte:288` 卡片、`:320` 加密说明 / 备份路径、`:471` 样式。

## 10. 未验证项

- **真实 Tauri 窗口 / 面板截屏未做**：本轮只跑 `svelte-check` / UI test / build；未启动真实 App 逐屏看设置页加密说明、
  备份路径折行、锁屏遮罩、`ClipCard` 加密 data URI 缩略图在真实 WebView 的渲染。
- **真实 App 进程的完整重启解锁 / 自动锁** 未做：用新的 `ClipboardState` / `Store` 实例模拟重启（同一套 `from_paths` / 文件头识别），
  不是 Tauri 事件循环里的真进程。
- **1 万条性能是 debug 构建、本机单次测量**（不是 release / 冷盘 / 其它机器）；数字见 §7。
- **非 macOS 平台**：`bundled-sqlcipher` 在 Linux / Windows 走系统 OpenSSL，未在本机验证；CommonCrypto 路径只在 macOS 测了。
- **真实大库（>1 万条 / 大图片）迁移耗时与磁盘空间峰值** 未测；rewrap 需要临时库 + 旧库备份两份空间。
- **崩溃窗口**：设置 / 改口令时「DB 已换入新 key、新口令文件尚未 commit」的极短窗口内进程被杀，旧口令打不开新库
  （旧库备份还在但需手工恢复）；未做崩溃注入验证。
- **并发**：令牌 / 额度 / 历史采样线程在锁定时访问 Store 会得到「已锁定」错误并自行降级；未在真实 App 中验证
  解锁后这些线程（token / billing / 历史）完全恢复，只测了同一 `Arc<Store>` 解锁后可读。
- **图片另存 / OCR 临时明文**：只测了逻辑与 0600 写入代码路径，未做进程崩溃时临时文件残留的实测清理；未验证
  第三方查看器无法在 0600 临时文件存在瞬间打开它（系统级风险）。
- **真实 `strings` 取证**在 store 集成测试（db 当前 + wal/shm）做了 macOS 版；UI / App 进程未跑。

## 11. 未做项 / 已知限制

- **口令强度**：仍仅 4..=128 字符长度校验（阶段 A 口径），无复杂度要求；600k PBKDF2（verifier + 两把 key 同一 master）
  解锁一次约两次 PBKDF2 量级。
- **忘记口令 = 数据不可解密**：保留的 `clipboard-pre-encrypt-*.db` 是启用时明文备份，可用 SQLite 工具 / 明文 Store 直接读；
  除此之外没有恢复途径；删除 `clipboard-lock.json` 只会让加密库永久锁定（不会变回明文）。
- **明文备份仍在盘上**：`pre-encrypt` 备份不会自动删除（UI 给路径 + 提示）；用户不删就是明文副本。
  `pre-rekey` / `pre-decrypt` 备份是旧 key 的密文，清除口令后旧 key 不再可得，可删除。
- **导出包不加密**：明文导出（解锁态）沿用既有格式，没有「口令保护 / 加密包」导出；导入只接受明文包。
- **加密库下图片贴图（Pin）不可用**：`image_path` 在加密态为 null，UI `clipPinTargets` 对图片返回空（不能从加密条目贴图）；
  文本 / 文件条目不受影响。未做「按 id 解密到临时文件再贴」的命令。
- **未做内存清零（zeroize）**：`ClipKey` 复制到栈 / 命令返回值后由普通 drop 释放，不保证内存擦除；锁定时只保证不再持有。
- **key 轮换不重写旧备份**：`pre-encrypt` / `pre-rekey` / `pre-decrypt` 备份按当时 key 保留。
- **SQLCipher 库内临时表**：`libsqlite3-sys` 在 bundled-sqlcipher 下设 `SQLITE_TEMP_STORE=2`（内存），未落盘；
  未验证复杂排序 / 超大查询的 temp 行为。
- **CLI 不解密导出数据**：CLI 只有只读报告；导出 / 导入仍走 GUI 命令。
- **没有逐条加锁的新命令**：`clipboard_sources/tags/collections/snippets/` 等元数据命令仍不查锁（阶段 A 已记录），
  它们读 Store 在锁定态返回空 / 默认值。
