# M16.4 · 剪贴板置顶项位置 / 面板最后位置 / 只读 CLI（G13 剩余 + G10）契约

> 分支 `m164/clip-extra`，基线 `main@455f451`（worktree 开工时 main 已到 `fdcb3be`，含 M16.2 排序与 M16.4 链接预览/口令锁）。
> 规格来源：docs/research/05 §G13（pinTo / lastPosition）与 §G10（只读 CLI）。
> 字段名 / 命令名 / 设置键一经写进本表即冻结。

## 0. 范围与默认值

- **A · `clipboard.pinTo`**：`top`（默认，旧行为）→ 置顶项最前；`bottom` → 置顶项最后。仅影响列表排序（空 query 的列表与 `clipboard_search_mode` 的空 query 分支）；带 query 的搜索仍按 score。
- **B · `clipboard.panelPosition = lastPosition`**：新增第 4 档；拖动结束后把「面板中心相对所在屏」的比例（0..1）写入 `panel.lastPosition`（默认 `"0.5,0.5"`）。打开面板时按该比例还原，并整块夹进目标屏可视区。其它 3 档行为不变。
- **C · `--cli clipboard list|search`**：只读查询 `clipboard.db`，输出 JSON 数组；不写库、不迁移、不建目录；secret 条目 preview 掩码、永不输出正文；不读 `clipboard.lockEnabled`（口令锁屏是界面锁，不是加密），不提供 `--passcode/--reveal`。
- 不改 store schema（保持 `LATEST_SCHEMA_VERSION = 12`，无需迁移）；不改 docs/28、docs/29、README、docs/03/20。

## 1. 设置键（+2：182 → 184；CONTRACT_ROWS 84 → 85）

| 键 | 类型 | 默认 | 归一化 |
|---|---|---|---|
| `clipboard.pinTo` | Enum `top` / `bottom` | `top` | 未知值 → `top`（camelCase/snake_case 均接受：`top` / `bottom`） |
| `panel.lastPosition` | Text | `"0.5,0.5"` | 解析 `"x,y"` 两个有限数且都在 `0..=1`；非法/损坏 → `"0.5,0.5"`；输出规范化为去尾零形式（最多 4 位小数） |

- 新增顶层段 `panel: PanelSettings { last_position: String }`（serde camelCase `panel.lastPosition`）；`SettingsV2.panel`。
  `WRITABLE_ROOTS` 增至 16（含 `panel`）；`section_roots(Section::Clipboard)` 增加 `panel`（剪贴板页「恢复默认」一并重置最后位置）。
- `ClipboardSettings.pin_to`（camelCase `pinTo`）与旧 `ClipSettings.pin_to`；`ClipPinTo` 枚举（core `clipboard/sort.rs`，serde camelCase）。
- `PANEL_POSITIONS` 扩为 `cursorScreen | mainScreen | activeWindow | lastPosition`（core `settings2/features.rs` 与 `keys/table.rs` 同步）。
- 同步：`keys/table.rs`（CLIP 段 + `panel.lastPosition`）、`keys/rows.rs` 第 85 行「剪贴板置顶项位置 / 面板最后位置（M16.4）」、`keys/tests.rs`（KEYS.len=184、CONTRACT_ROWS.len=85）、
  `ui/src/lib/settings/{defaults,types,catalog}.ts` 与 `settings/search.test.ts`、`ui/src/lib/clipboard/{types,mock}.ts`。

## 2. A · 置顶项位置（pinTo）

- 口径：本仓「收藏 / 置顶」是同一个标记 `is_pinned`（没有第二个收藏位）。`pinTo` 只决定这一组的排序方向：
  - `top`（默认）：`is_pinned DESC` —— 旧行为；
  - `bottom`：`is_pinned ASC` —— 置顶项排最后。
- 组内次序沿用排序模式（`clipboard.sortMode`）：
  - `lastCopiedAt`（默认）：`(sort_order IS NULL) ASC, sort_order ASC, created_at DESC`（手动拖拽 `sort_order` 仅在该模式生效，旧口径不变）；
  - `firstCopiedAt`：`first_copied_at ASC, created_at DESC, id ASC`；
  - `numberOfCopies`：`copy_count DESC, created_at DESC, id ASC`。
- 最终优先级：`pinTo` 方向（收藏/置顶组在最前或最后）> 手动 `sort_order`（仅 lastCopiedAt）> `sortMode` > `created_at DESC`。
- 搜索有 query：仍走 core `search_rows` 按 score（pinTo 不参与评分）；候选预筛的 ORDER BY 维持默认置顶在前（同分 tie 序不变）。
- `order_by(sort: ClipSortMode, pin_to: ClipPinTo) -> &'static str`：6 个静态串白名单，绝不拼接输入。
- `Store::list_sorted(..., sort: ClipSortMode, pin_to: ClipPinTo, limit, offset)`；`Store::list(...)` 等价 `LastCopiedAt + Top`。桌面 `clipboard_list` 与 `clipboard_search_mode`（空 query 分支）读取 `clipboard.pin_to` 传入。
- 重复复制（upsert）不改 `is_pinned` / `sort_order`；收藏（`set_pinned`）保留旧行为，只影响方向位置。
- UI：设置-剪贴板「面板」卡片新增「置顶项位置」分段控件（置顶 / 置底），写 `clipboard.pinTo`。

## 3. B · 面板最后位置（lastPosition）

- 归一化位置定义（core 纯函数 `normalize_panel_position`）：面板**中心**在所在屏矩形中的比例
  `cx = (x + w/2 - screen.x) / screen.width`、`cy = (y + h/2 - screen.y) / screen.height`，各自 clamp 到 `0..=1`；非有限 / 屏幕尺寸 <=0 → `(0.5,0.5)`。
  （物理像素、左上原点，`PanelMonitor` 同 `clamp_panel_origin`）。
- 文本形式 `"x,y"`：`parse_panel_position(raw) -> Option<(f64,f64)>`（trim、两端必须有限且 0..=1）；`format_panel_position((x,y)) -> String`（去尾零、最多 4 位小数，默认即 `"0.5,0.5"`）；非法 → `None` → 用默认 `(0.5,0.5)`。
- 还原（core `panel_origin_from_ratio(nx, ny, panel_w, panel_h, screen)`）：`x = screen.x + nx*screen.width - panel_w/2`、`y` 同理，再经 `clamp_panel_origin` 整块夹进屏内（面板比屏大贴屏左上）。
- 目标屏选择：`panelPosition == "lastPosition"` 时优先「面板当前所在屏」（按窗口中心判定，仍存在才有效）→ 鼠标屏 → 主屏 → 托盘所在屏 → 0；core 新纯函数 `pick_last_position_monitor(current, cursor, main, fallback, count)`。其它 3 档沿用 `pick_panel_monitor`，行为不变。
- `lastPosition` 档不使用托盘 / 热键锚点（Tray/Bottom/Keep 都让位给保存的比例）；其它档不使用 `panel.lastPosition`。
- 持久化时机：用户按住面板顶部页签栏空白处拖动，前端调用 Tauri 命令 `panel_start_drag()`；桌面层调用 `window.start_dragging()`（同步阻塞到拖动结束），返回后读 `outer_position/outer_size` 与所在屏，计算比例，经 `SettingsStore::patch({"panel":{"lastPosition":"x,y"}})` 原子落盘并 emit `settings:changed`（sections=`["panel"]`）；返回 `bool`（落盘成功）。`start_dragging` 失败 / 读不到位置 → `false`，不写盘。程序化 `set_position`（打开面板时的摆位）**不**写 `lastPosition`。
- 多屏 / 分辨率变化：比例只相对所在屏，还原时整块夹进当前屏；原屏消失按目标屏回落链选择，不落回屏外。
- 设置页：面板位置下拉新增「上次位置」；新增「面板最后位置」行显示当前 `panel.lastPosition` 并附「重置位置」按钮 → `patch({panel:{lastPosition:"0.5,0.5"}})`（只重置位置，不切 `panelPosition`）。
- 拖动入口：`App.svelte` 的 `header.tabs` 上 `mousedown`（左键且目标不是页签按钮）→ `panelStartDrag()`（`ui/src/lib/panel.ts`，mock 模式 no-op）。不改页签按钮点击。

## 4. C · 只读 CLI（G10）

- 语法：
  - `yilan-desktop --cli clipboard list [--json] [--limit N]`
  - `yilan-desktop --cli clipboard search <query> [--json] [--mode fuzzy|exact|regex] [--limit N]`
  - 默认输出 JSON（`--json` 可写）；`--csv` 对 clipboard 是非法参数（exit 2）。
  - 默认：`--mode fuzzy`、`--limit 20`；`--limit` 必须是 `1..=500` 的整数；`search` 必须有且仅有一个 query 位置参数；`list` 不接受位置参数。
- 输出：JSON 数组（对象字段）：
  `{ id, kind, preview, source_app_name, source_bundle_id, created_at, copy_count, is_pinned, is_secret }`
  - `preview` 为存储的摘要；**永不输出** `text/rtf/html/ocr_text/image_path` 等正文或路径字段；
  - `is_secret = true` 的条目：`preview = "•••••• 已隐藏"`（core `SECRET_MASK`），`is_secret = true`；其余同普通条目；
  - 空结果输出 `[]`；数据库文件不存在 → `[]` + exit 0，且**不创建**文件 / 目录。
- 只读打开：`yilan-store::Store::open_read_only(path)` —— `SQLITE_OPEN_READ_ONLY` 连接，不跑 `configure`（不设 WAL 等写型 pragma）、不迁移、不建目录；仅调用 `list_sorted` / `search_candidates` / `get` 等 SELECT 方法。schema 版本过旧或文件损坏 → stderr 报错 + exit 1（需先启动应用完成迁移）。不 bump schema。
- 搜索口径与 UI 相同：`search_candidates` 预筛（`SEARCH_CANDIDATES=500`）；regex 模式并上最近 500 条；`search_rows(query, mode, candidates)`；truncate 到 limit。query 为空按 list 口径。非法正则 → stderr + exit 2。
- 排序：`list` 用默认 `LastCopiedAt + Top`（置顶在前 → 手动 sort_order → created_at 倒序），CLI 不读 `settings.json`；`search` 按 score。
- 锁定状态：`clipboard.lockEnabled` 为 true 时 CLI **仍可列出**（仅本地只读；口令锁屏只是界面遮罩，库内明文），但 secret 条目始终掩码、且任何条目都不下发正文；CLI 不接受 `--passcode` / `--reveal`，口令不会进入 argv / 日志。
- 退出码：0 成功；2 用法错误（缺/未知子命令、缺 query、多余位置参数、未知 flag、非法 `--mode` / `--limit`、非法正则）；1 运行期失败（数据库打开失败 / schema 过旧 / 锁冲突 / 序列化失败）。
- 实现落点：`apps/yilan-desktop/src/cli/clipboard.rs`（参数类型 + 查询 + 输出模型）与 `cli/mod.rs` 的 `Command::Clipboard` 解析分支；`cli/tests.rs` 覆盖解析、只读（mtime/内容不变 + 不建库）、掩码、空结果、非法参数 exit 2。

## 5. 测试范围（核心流程与关键分支）

- core：`ClipPinTo::parse`（top/bottom/未知）；`parse_panel_position` / `format_panel_position` / 归一化与还原 / 夹屏 / 多屏（`pick_last_position_monitor`）纯函数；`ClipboardSettings::normalize` 的 pinTo 与 `PanelSettings::normalize` 的 lastPosition（合法/越界/损坏/NaN/非数字/空白）。
- store：`list_sorted` 的 pinTo(top/bottom) × sortMode(3) × 收藏 / 手动 sort_order / 重复复制；`open_read_only` 不写库、不建库、缺失文件报错（由 CLI 层转 `[]`）、旧 schema 错误。
- desktop：`clipboard_list` 传 pinTo（store 单测直接覆盖 SQL）；CLI 参数解析（合法/非法）与 `clipboard_report`（list/search/mode/limit/secret 掩码/空库/missing db 不建文件/只读不写）。
- UI：`clipboard/pin.test.ts` 或新增 mock 排序 pinTo 断言（mock `sorted` 支持 pinTo）；`settings/search.test.ts` 的 ITEMS 计数；`types.ts` 类型由 `svelte-check` 校验。

## 6. 验收命令与真实输出（2026-12-18，本 worktree）

所有 Rust 命令在 `/Users/bsfeng/IdeaProjects/look-wt-m164-clip-extra` 执行，`CARGO_TARGET_DIR=/tmp/m164-clip-extra-target`（首轮曾用共享 target 造成 main 串味，已立即改为独立 target 并全部重跑）。
日志落 `/tmp/m164-clip-logs/`，均用 `(cmd > log 2>&1; echo exit=$?)` 取真实退出码。UI 因 worktree 无 `node_modules`，软链主仓 `ui/node_modules` 后加 `--config.verify-deps-before-run=false` 等价运行。

| 命令 | 真实结果 |
|---|---|
| `cargo fmt --all -- --check` | exit 0 |
| `cargo ck` | exit 0（独立 target 首次 51.89s；二次增量通过） |
| `cargo lint`（clippy -D warnings） | exit 0 |
| `cargo test -p yilan-core settings2` | 115 passed / 0 failed |
| `cargo test -p yilan-core clipboard::sort` | 2 passed / 0 failed |
| `cargo test -p yilan-store pin_to_bottom` | 1 passed / 0 failed |
| `cargo test -p yilan-store open_read_only` | 1 passed / 0 failed |
| `cargo test -p yilan-store sort_modes` | 1 passed / 0 failed |
| `cargo test -p yilan-desktop cli::` | 25 passed / 0 failed |
| `cargo test -p yilan-desktop settings::` | 24 passed / 0 failed |
| `cargo test -p yilan-desktop panel::` | 4 passed / 0 failed |
| `pnpm --dir ui --config.verify-deps-before-run=false check` | 0 errors / 0 warnings，exit 0 |
| `pnpm --dir ui --config.verify-deps-before-run=false test` | 151 passed / 0 failed，exit 0 |
| `pnpm --dir ui --config.verify-deps-before-run=false build` | exit 0（built，约 2.9s） |

### 6.1 CLI 真二进制冒烟（只读临时 HOME，不碰真实配置）

`cargo build -p yilan-desktop`（exit 0）后用 `/tmp/m164-clip-extra-target/debug/yilan-desktop`，`HOME=/tmp/m164-clip-e2e-home`；临时库由一次性 example（已删除）经 `Store::open` 写入 3 条（alpha pinned / beta / secret "hunter2 secret"），位于 `$HOME/Library/Application Support/yilan/clipboard.db`：

| 命令（前缀 `HOME=/tmp/m164-clip-e2e-home yilan-desktop --cli`） | 真实结果 |
|---|---|
| `clipboard list --json` | exit 0；3 条，顺序 pinned `alpha report` → secret（`"preview": "•••••• 已隐藏"`, `"is_secret": true`）→ `beta note`；字段 id/kind/preview/source_app_name/source_bundle_id/created_at/copy_count/is_pinned/is_secret，无 `text` 字段、无 "hunter2" |
| `clipboard search alpha --json` | exit 0；1 条 `alpha report` |
| `clipboard search '^hunter' --mode regex --json` | exit 0；1 条 secret 命中，preview 仍是掩码 |
| `clipboard list --limit 1 --json` | exit 0；1 条 |
| `clipboard search '(' --mode regex --json` | exit 2（stderr：`正则表达式无效：regex parse error … unclosed group`） |
| `clipboard list --limit 0 --json` | exit 2（stderr：`非法 --limit `0`（只接受 1..=500 的整数）` + USAGE） |
| `HOME=/tmp/m164-clip-e2e-empty … clipboard list --json` | exit 0；stdout `[]`；`/tmp/m164-clip-e2e-empty/Library` 未被创建 |

- 查询前后 `clipboard.db` 的 sha256 一致（`db-unchanged`），未产生写入。
- 空库 / 缺库都不建文件；损坏库（非 SQLite 字节）在单测中 exit 1。

## 7. 实现落点（file:line）

- 设置键：`crates/yilan-core/src/settings2/keys/table.rs:169-170`（`clipboard.pinTo`、`panel.lastPosition`）；`keys/rows.rs:428` 第 85 行；`keys/tests.rs`（184 / 85）；`PANEL_POSITIONS` 扩 4 档（`table.rs:20`、`settings2/features.rs` 顶部）。
- core 模型：`clipboard/sort.rs:42` `ClipPinTo`（`:50` parse 小写容忍）；`clipboard/model.rs:173` `ClipSettings.pin_to` + normalized；`settings2/features.rs:12-14` `PIN_TO` / 默认位置；`:248` `PanelSettings`；`:267` `parse_panel_position`；`:276` `format_panel_position`；`:286` `canonical_panel_position`；`:295` `normalize_panel_position`；`:324` `panel_origin_from_ratio`；`:344` `pick_last_position_monitor`；`settings2/mod.rs:109` `SettingsV2.panel`。
- store：`crates/yilan-store/src/lib.rs:48` `order_by(sort, pin_to)` 6 个静态串；`:413` `list_sorted(..., sort, pin_to, limit, offset)`；`:182` `open_read_only`（READ_ONLY 连接、无 configure / 无 migrate）；测试 `:2691`（pinTo×3 模式×收藏×手动×重复复制）、`:2757`（只读不写库、不建库、空 schema 报错）。
- desktop：`settings/mod.rs:31` `WRITABLE_ROOTS` 16 项含 `panel`、`:207` `section_roots(Clipboard)` 含 `panel`；`clipboard/commands.rs:92,215` 读取 `pin_to`；`panel.rs:271` lastPosition 分支、`:218` apply_geometry 还原、`:329` `panel_start_drag`、`:350` `remember_position`；`lib.rs:32` 注册命令；`cli/mod.rs:92` `Invocation.clip`、`:181` clipboard 拒 `--csv`、`:192` 收集 clipboard 参数、`:197` 解析、`:227` execute 分支；`cli/clipboard.rs:40` `parse`、`:97` `CliClipItem`、`:138` `execute`、`:161` `run`、`:220` `search`。
- desktop 测试：`cli/tests.rs:560`（解析）、`:595`（非法参数 exit 2）、`:618`（只读 / 掩码 / 搜索）、`:681`（缺库 / 损坏库）；`settings/mod.rs:410`（panel 写入 / 归一化 / 随剪贴板段重置）、`:529`（`pin_to` 适配回环）。
- UI：`ui/src/lib/settings/types.ts:28,98,114,322`；`defaults.ts:129,137,230`；`catalog.ts:90-91,172-173`；`search.test.ts` ITEMS 99；`ClipboardPage.svelte:35,39,176-185`（上次位置 / 置顶项位置 / 重置位置）；`ui/src/lib/panel.ts:6` `panelStartDrag`；`App.svelte:123,238` 页签栏拖动；`clipboard/sort.ts:6` 纯排序；`clipboard/mock.ts:284` `mockPinTo`；`clipboard/sort.test.ts`（pinTo bottom/top × 3 模式）。

## 8. 未验证项

- **真机 App / 面板拖动未做**：没有启动真实 Tauri 窗口；`panel_start_drag`（同步 `start_dragging()` → 返回后读 `outer_position/outer_size` → patch → emit）只过 `cargo ck` / `lint` 与纯函数单测，未在真实窗口验证拖动结束时机、坐标与 `settings:changed` 刷新。
- **多屏 / 分辨率变化真实环境未验**：`normalize_panel_position` / `panel_origin_from_ratio` / `pick_last_position_monitor` 的夹屏、负坐标副屏、屏尺寸 0 / NaN、比例往返有单测；真实显示器缩放、Retina 物理像素换算与窗口失焦自动隐藏的交互未验。
- **重启后多屏目标屏**：`lastPosition` 只存相对所在屏的比例、不存显示器标识；目标屏选择「窗口当前所在屏 → 鼠标屏 → 主屏 → 托盘屏 → 0」在重启后以窗口启动位置为准，未真机验证。
- **`pinTo` 的桌面命令端到端**：`clipboard_list` / `clipboard_search_mode` 空 query 传 `pin_to` 只做类型检查；排序仅由 store 单测 + mock 单测覆盖，未在真实 Tauri 命令层断言。
- **设置页新行未做视觉验收**：置顶项位置分段控件、面板最后位置行 + 重置位置按钮、面板位置下拉「上次位置」只过 svelte-check / UI 测试 / build，未在真实设置窗口逐屏读图（对齐 / 字号 / 截断未看）。
- **CLI 与运行中的 App 同时访问**：已在关闭后的 WAL 模式库上验证只读打开成功（store 测试 + 真二进制）；App 运行中（-wal/-shm 存在、并发写）时只读连接行为未验证。大库性能未测。
- **平台**：仅在 macOS 上编译 / 运行；Windows / Linux 未验证（`panel.rs` 中 `active_window_center_points` 的 non-macOS 分支未回归）。
- **`start_dragging` 失败**：只按返回 `Err` → `false` 不落盘处理，未构造失败场景验证。

## 9. 未做项 / 说明

- 菜单栏图标锚点位置（Maccy `statusItem`）不在本任务；G13 的该子项未做。
- `pinTo` 不改变带 query 的搜索排序（按契约仅按 score，候选预筛仍默认置顶在前）。
- CLI 不读 settings（不跟随 `clipboard.pinTo` / `sortMode`，固定 `LastCopiedAt + Top`）；无 `--mode mixed`；无写命令（export/import/delete）；不提供 `--passcode` / `--reveal`。
- CLI 不持久化显示器标识（同 §8）；不解决未来库加密后的打开问题（当前 schema 无加密）。
- 未改 docs/28、docs/29、README、docs/03、docs/20，未改 store schema（保持 12）。

## 10. 与并行任务可能冲突的共享文件

- `crates/yilan-core/src/settings2/keys/{table,rows,tests}.rs`：KEYS.len 182→184、CONTRACT_ROWS 84→85（合并时需统一重排行号/计数）。
- `crates/yilan-core/src/settings2/{features,mod}.rs`（新顶层段 `panel`、ClipboardSettings.pinTo）。
- `crates/yilan-core/src/clipboard/{model,sort,mod}.rs`。
- `crates/yilan-store/src/lib.rs`：`list_sorted` 签名新增 `pin_to` 参数（clip-encrypt 若改同函数需合并）、新增 `open_read_only`、`order_by` 签名变更。
- `apps/yilan-desktop/src/settings/{mod,compat}.rs`（WRITABLE_ROOTS 16、section_roots、ClipSettings 映射）、`clipboard/commands.rs`（list_sorted 调用）、`panel.rs`、`lib.rs`（generate_handler 注册 `panel::panel_start_drag`）、`cli/{mod,tests}.rs`。
- UI：`ui/src/lib/settings/{types,defaults,catalog,search.test}.ts`、`ui/src/lib/clipboard/{types,mock}.ts`、`ui/src/App.svelte`、`ui/src/lib/settings/pages/ClipboardPage.svelte`。
