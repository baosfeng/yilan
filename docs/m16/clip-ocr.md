# M16.1 · 剪贴板图片 OCR 入库（G1）契约

基线：分支 `m16/clip-ocr`，起点 `e609507`。规格来源：`docs/research/05-M16-剪贴板深挖.md` §G1。

## 1. 范围与默认值
- 本地 macOS Vision 识别（复用 `yilan-platform::ocr::recognize_png`），不上传、不新增外部依赖。
- 开关复用既有键 `clipboard.imageOCREnabled`（默认 `true`，`keys/table.rs:151`），不新增设置键。
- 仅 `kind=image` 的条目参与 OCR；文本 / 文件条目恒为 `ocr_state=none`、`ocr_text=null`。
- 开关关闭：新图片不入队、不 OCR；已有 `ocr_text` 仍参与搜索、仍在详情展示。
- 不回溯：升级后历史图片不自动补跑 OCR（状态仍 `none`），只有之后新采集 / 再复制的图片才入队。

## 2. 存储 schema v8（`crates/yilan-store/src/lib.rs`）
- `LATEST_SCHEMA_VERSION: 7 → 8`；迁移 `if version < 8`：
  - `ALTER TABLE clipboard_items ADD COLUMN ocr_text TEXT;`（历史行 NULL）
  - `ALTER TABLE clipboard_items ADD COLUMN ocr_state TEXT NOT NULL DEFAULT 'none';`
  - 每条均先 `has_column` 检查，重复执行 / 半途重跑幂等；`user_version=8`。
- `COLUMNS` 末尾追加 `ocr_text, ocr_state`；`row_from` 读取，未知状态归一 `none`。
- `upsert` 插入不写 OCR 字段（默认 NULL / none）；`ON CONFLICT` 更新**不触碰** `ocr_text/ocr_state`，同图再复制不丢已识别文本、不重复 OCR。
- 新增 Store 方法（均单条 SQL、参数绑定）：
  - `claim_ocr(id, now) -> bool`：仅 `kind='image' AND ocr_state IN ('none','failed')` 时置 `pending`，返回是否抢到（原子去重：done/pending 返回 false）。
  - `finish_ocr(id, ocr_text: Option<&str>)`：置 `ocr_text`、`ocr_state='done'`。
  - `fail_ocr(id)`：置 `ocr_state='failed'`，不清空既有 `ocr_text`、不写伪造文本。
  - `reset_stale_ocr()`：启动时把所有 `pending` 复位为 `none`（pending 是进程内队列态，崩溃遗留不得永久卡死）。

## 3. 领域模型（`crates/yilan-core/src/clipboard/model.rs`）
- 枚举 `OcrState { None, Pending, Done, Failed }`，`#[serde(rename_all="snake_case")]`，`Default = None`；`as_str()/parse()`。
- `ClipRow` 增 `ocr_text: Option<String>`、`ocr_state: OcrState`（内部结构，无 serde）。
- `ClipItem` 增 `#[serde(default)] ocr_text: Option<String>`、`#[serde(default)] ocr_state: OcrState`；旧 JSON 缺省 = `null` / `none`。
- `ClipDraft` 不变：OCR 字段只由后台回写。

## 4. OCR 纯逻辑（`crates/yilan-core/src/clipboard/ocr.rs`）
- `OCR_MAX_CHARS: usize = 10_000`（按 Unicode 标量计数）。
- `normalize_ocr_text(&str) -> Option<String>`：`trim()` 后为空 → `None`；否则取前 10000 字（不切坏多字节）。
- `should_enqueue(state: OcrState, enabled: bool) -> bool`：`enabled && matches!(state, None | Failed)`；`Pending` / `Done` 不重跑。
- `MAX_OCR_ATTEMPTS: u32 = 2`（首次 + 最多重试 1 次）；`retry_allowed(attempts_done) -> bool`：`attempts_done < MAX_OCR_ATTEMPTS`。
- 这些纯函数由 `cargo test -p yilan-core clipboard` 覆盖：去重状态、截断 / 空白、重试次数。

## 5. 搜索（`crates/yilan-core/src/clipboard/search.rs`）
- 模糊：`best_score` 增 `ocr` 候选，取 `ocr_text` 前 500 字参与分档（与正文一致）。
- 精确 / 正则：`targets` 由 3 项扩为 4 项，含完整 `ocr_text`；空串 / 仅空白不命中任何 query（沿用 `score` / 精确过滤的空白保护）。
- 无 OCR 文本（NULL / 空串）的条目与之前行为一致。

## 6. Desktop 采集编排（`apps/yilan-desktop/src/clipboard/`）
- 新模块 `ocr.rs`：单后台 worker 线程 + `sync_channel` 有界队列（容量 32），`try_send` 非阻塞；队列满则放弃本次并回滚状态为入队前值（不阻塞采集）。
- `ClipboardState` 增 `ocr_tx: OnceLock<SyncSender<OcrJob>>`；`init()` 先 `reset_stale_ocr()` 再启动 worker。
- `capture_once` upsert 成功后：`kind == Image` 且 `state.settings.current().clipboard.image_ocr_enabled` 且 `should_enqueue(row.ocr_state, true)` → `claim_ocr` 成功才 `try_send`。同 content_hash 的 done/pending 不会重复入队。
- worker：读取 `images_dir/<image_file>`（隔离 HOME 下的真实文件）→ `recognize_png`；`Err` 时最多重试 1 次（短退避 150ms）；成功 → `finish_ocr(id, normalize_ocr_text(&out.text))`（空文本写 NULL + done）；两次均失败 → `fail_ocr(id)`。
- 每次回写后 `emit_changed(app, "ocr", count)` 触发现有 `clipboard:changed` 事件刷新 UI；core `reason` 增 `OCR = "ocr"`。
- 条目若在识别期间被删除：`UPDATE ... WHERE id=?` 影响 0 行，不报错、不复活条目。
- 不写 `cfg(target_os)`：OCR 平台差异全部经 `yilan_platform::ocr`。

## 7. 导出 / 导入兼容
- `ExportItem` 增 `#[serde(default)] ocr_text: Option<String>`、`#[serde(default)] ocr_state: OcrState`；`from_row` / `to_row` 往返保留；旧包缺字段 = `null` / `none`；`SCHEMA_VERSION` 不变（向后兼容加法）。
- store `import_rows` 写入 `ocr_text/ocr_state`；其余既有行字段逻辑不变。

## 8. UI
- `ui/src/lib/settings/pages/ClipboardPage.svelte`：移除 `imageOCREnabled` 的 `disabled` 与「暂未接入」文案；说明改为本地识别、可搜索、关闭后新图不识别、已有文本仍可搜。
- `ui/src/lib/clipboard/types.ts`：`ClipItem` 增可选字段 `ocr_text?: string | null`、`ocr_state?: "none"|"pending"|"done"|"failed"`（旧 mock / 旧数据兼容）。
- `DetailStrip.svelte` 图片态：`item.ocr_text` 非空时显示「图片文字」区（可滚动，位于原缩略图信息之下）+「复制文字」按钮；复制走 `navigator.clipboard.writeText`，失败回退 `execCommand`，按钮短暂显示「已复制」。无文本不显示该区。
- 不改 settings defaults.ts/types.ts：键已存在。

## 9. 测试与验收
- store：v7→v8 迁移幂等（旧行 ocr_state=none、ocr_text NULL、schema 指纹二次不变）、claim/finish/fail 去重与状态流转、导入导出回环保留 OCR 字段。
- core：search 中文 / 英文命中 `ocr_text`、无 OCR 不命中、空串不命中；ocr 纯函数去重 / 截断 / 重试。
- desktop：`capture` 相关既有测试保持绿；队列入队判定（开关 / 状态 / kind）纯逻辑测试。
- 命令：`cargo ck`、`cargo test -p yilan-store`、`cargo test -p yilan-core clipboard`、`cargo test -p yilan-desktop clipboard`、`cargo lint`、`cargo fmt --all -- --check`、`cd ui && pnpm check && pnpm test && pnpm build`。

## 10. 验证结果与未验证项
- 已验证：真实 Vision 对 Chrome headless 合成带字 PNG（640×300：`发票 INV-2026` / `Invoice Number 42` / `金额 ¥128.00`）冒烟通过，三条全部识别；命令 `HOME=/tmp/m16-home RUSTUP_HOME=… CARGO_HOME=… YILAN_OCR_PNG=/tmp/m16-ocr-fixture.png cargo test -p yilan-platform ocr_selftest -- --ignored --nocapture` → 1 passed。冷启动 test 耗时 29.69s，二次运行总耗时 0.5s。
- 已验证：定向测试（core clipboard 60、store 64、desktop clipboard 25）全绿；fmt/lint exit 0；ui check（0 errors/0 warnings）、test（109 pass）、build（built）exit 0。ui 命令加 `--config.verify-deps-before-run=false`：worktree 的 node_modules 是指向主仓的软链，pnpm 11 运行前校验会尝试重装，禁用它以免改动共享依赖。
- 未验证：完整「真实剪贴板复制 → 采集 → 队列 → Vision → DB 回写 → emit → UI 刷新 → 搜索命中」端到端（本轮未启动真实 App / 未碰真实 HOME）；「5s 内按字搜中」时序未测；冷启动 29.69s 是本轮实测风险点。
- 未验证：真机面板 UI 截图视觉验收（仅 svelte-check / build / 逻辑测试）；大图 / 连续多图时的 Vision CPU 耗时与队列背压行为。
