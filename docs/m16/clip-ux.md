# M16.2 · 剪贴板体验包契约与交接

> 分支 `m16/clip-ux`，基线 `614fd5a`。来源：docs/research/05 §G2–G5、G7、G14。
> 只读调研结论不重复；本文件是跨层契约（字段/命令/键/行为/默认值），字段名冻结。

## 1. 新增设置键（settings2::ClipboardSettings，camelCase，`#[serde(default)]` 兼容旧设置文件）

| 键 | 类型 | 默认 | 归一化 |
|---|---|---|---|
| `clipboard.sortMode` | enum `lastCopiedAt` / `firstCopiedAt` / `numberOfCopies` | `lastCopiedAt` | 未知值回落默认 |
| `clipboard.ignoredPatterns` | string[] | `[]` | trim、去重、去空；**不**改大小写 |
| `clipboard.quickModeEnabled` | bool | `true` | — |
| `clipboard.showSpecialSymbols` | bool | `true` | — |

- 同步：`keys/table.rs`（CLIP 第 79 行）、`keys/rows.rs`（追加第 79 行「剪贴板体验包」）、
  `ui/src/lib/settings/defaults.ts`、`types.ts`；`ClipSettings`（M3 兼容结构）补同名字段（snake_case）。
- 计数：KEYS 143（139+4）、CONTRACT_ROWS 79（78+1）。

## 2. P1 · G3 排序（store schema 8→9）

- store：`clipboard_items.first_copied_at REAL`；迁移 v9 加列（`has_column` 幂等）并把 NULL 回填
  `created_at`。`upsert` INSERT 写 `first_copied_at = now`；`ON CONFLICT DO UPDATE` **不改**它。
- `ClipRow.first_copied_at: f64`（旧行 NULL 读出回落 `created_at`）；`ClipItem.first_copied_at: Option<f64>`。
- `ClipSortMode`（core `clipboard::sort`）：`parse` 接受 camelCase（`lastCopiedAt`）与 snake_case，未知 → 默认。
- `ORDER BY` 只做常量白名单（按模式选整条静态串，不拼接用户输入）：
  - `lastCopiedAt`：`is_pinned DESC, (sort_order IS NULL) ASC, sort_order ASC, created_at DESC`
  - `firstCopiedAt`：`is_pinned DESC, first_copied_at ASC, created_at DESC, id ASC`（首次最早在前）
  - `numberOfCopies`：`is_pinned DESC, copy_count DESC, created_at DESC, id ASC`
- 优先级：**收藏始终最前 > 手动 sort_order（仅 lastCopiedAt 生效）> 排序模式 > created_at DESC**。
- store 新增 `list_sorted(..., sort, limit, offset)`；`list(...)` = `list_sorted(..., LastCopiedAt, ...)` 不变。
- desktop `clipboard_list` 读 `settings.clipboard.sort_mode` 传给 store；搜索有 query 时评分排序不变
  （`search_rows`），仅同分稳定序与空 query 走当前排序。
- UI：筛选条右侧「排序」下拉（最近复制 / 首次复制 / 复制次数），写回设置并重载。
- 重启保持：设置持久化于 settings；`first_copied_at` 持久化于库。

## 3. P2 · G4 忽略正则

- core `clipboard::filter::matches_ignored(text, patterns) -> bool`：按顺序逐条 `Regex::new`
  （**区分大小写**，与 Maccy 相同，可用 `(?i)` 开启忽略大小写）；空串 / 非法正则跳过，不 panic；
  空 text 或不命中返回 false。
- `capture_once` 在 `store.upsert` 前用 `draft.text`（文本正文；富文本/HTML 派生的纯文本即 draft.text）
  判命中 → 直接返回 `Ok(None)`，不落库、不计数、不发 changed。图片/文件不扫；**不回溯删除**已有条目。
- UI 设置页「采集」卡片下加忽略内容正则 ListEditor（与忽略应用并列），添加前 `new RegExp()` 校验，
  非法提示「正则表达式无效」并拒加；core 仍对存量非法模式容错。

## 4. P3 · G7 图片另存

- 新 Tauri 命令 `clipboard_image_save(id: String, dir: String) -> Result<String, String>`；
  `dir` 由现有 `settings_pick_directory(kind=directory)` 取得（取消 = null，不调用命令）。
- core `clipboard::images::save_image_copy(kind, source: Option<&Path>, dir: &Path, hash: &str)`：
  - `kind != image` → Err「仅图片条目可以另存」；原文件缺失 → Err「原图文件不存在」；目录不存在/非目录 → Err。
  - 目标名 `yilan-clip-<hash前8>.<ext>`，ext 取原文件名小写白名单（png/jpg/jpeg/gif/webp/bmp/tif/tiff/heic/heif），
    不在白名单回落 `png`；`create_new` 逐字节复制；重名依次 `-2`、`-3` …（`-9999` 为止），**不覆盖**。
  - 返回目标路径字符串；写入失败删除半成品并返回中文错误；不改原图、不改导出目录。
- lib.rs 注册命令；UI `clipboardImageSave(id, dir)`；DetailStrip 图片态出现「另存」按钮（非图片无按钮），
  成功 toast「已另存到 …」，失败 toast 后端中文错误。

## 5. P4 · G5 搜索高亮

- core `search::highlight_ranges(query, mode, preview) -> Vec<[u32; 2]>`；下标统一为 **Unicode 标量**
  （Rust `chars().count()`，前端 `Array.from(str)`），左闭右开，针对 `ClipItem.preview`（卡片渲染的字段）。
  - `exact`：preview 整串（trim 后）大小写不敏感全等 → `[[0, preview.char数]]`，否则空。
  - `regex` / `mixed`：`RegexBuilder(case_insensitive).find_iter(preview)` 的全部范围（非法正则 → 空）。
  - `fuzzy` 与 `mixed` 的模糊部分：**留空**（不伪造位置；搜索命中仍正常）。
  - 空 query → 空。
- DTO：`ClipItem.ranges: Vec<[u32;2]>`（`#[serde(default)]`）；`ClipSearchResult.highlights: Vec<ClipHighlight{id,ranges}>`
  （`#[serde(default)]`，仅非空 ranges 的条目；`ok()` / `failed()` 初始为空）。desktop `search_with` 填两者。
- UI：`previewSegments(text, ranges, showSpecial)` 把 preview 切成 `{text, mark}` 段；卡片用 `<mark>` 渲染纯文本
  子节点（不用 `{@html}`，HTML 特殊字符原样显示）；无 query 时 ranges 空、无 mark。

## 6. P5 · G2 Quick Mode

- 纯状态机在 `ui/src/lib/clipboard/quick.ts`（`QuickModeState` / `quickConfigFromHotkey`）：键盘事件名
  （Meta/Alt/Control/Shift、repeat）属 UI 层，core 不感知 DOM；状态机不碰 DOM、可单测。
  输入 `keydown(config, key, pressedMods)` / `keyupModifier(config, modifier)` / `escape()` / `reset()`；
  配置 `{enabled, mainKey, modifiers}`（从 `clipboard.hotkey.*` 归一 cmd→meta、option→alt；
  修饰键集合匹配要求配置的修饰键全按下，额外修饰键不影响主键判定但任一配置修饰键松开即确认）。
- 行为：启用且面板聚焦时，主键按下且配置修饰键全按下：第 1 次进入 active 并把选中下移 1 位（到末项停住），
  active 期间每次主键按住重复/再按继续下移 1 位，不粘贴；松开任一配置修饰键 → 输出 `Confirm(下一选中索引)`，
  只确认一次（之后重复 KeyUp 无效果）；Esc → `Cancel` 回 inactive 且不粘贴；禁用 → `Ignored`。
- UI：ClipboardPage keydown 在原有处理前先喂状态机（含浏览器 repeat）；`Confirm` 时用状态机返回的
  `confirmedIndex` 对应条目调用一次 `pasteItem` 并 `api.closePanel()`；已确认后本次按键序列不再粘贴
  （防双粘贴）；Esc 在 quick active 时先 Cancel 并 preventDefault，不关其它浮层。
- 全局热键（Rust `hotkey::toggle_panel`）：`quickModeEnabled` 且剪贴板面板**已可见**时忽略主键 Pressed
  （交给面板内 Quick Mode；避免重复按主键把面板关掉 / 触发两次 toggle）。面板隐藏时照常打开。
  → 启用时在面板内单按一次完整热键不再 toggle 收起（Esc 仍可关闭），此取舍写入未验证/风险。
- 配置读取：设置 `clipboard.hotkey`（modifiers: alt/meta/ctrl/shift/fn 等 → 前端映射为 event.altKey 等；
  key 为单字符如 v）。

## 7. P6 · G14 特殊符号显示

- 仅显示层变换（不改 `item.preview/text`，不影响复制/粘贴）：换行 `\n`→`↵`、`\r`→`␍`、制表 `\t`→`⇥`、
  首尾空格（preview 首个/末个非空格字符之外的 `' '`）→`␣`。中间连续空格保持原样。
- `showSpecialSymbols=false` → 回旧渲染（原字符）；`true`（默认）启用。由 `previewSegments` 同一遍切段完成，
  mark 范围仍按原字符下标，符号替换只改段内显示文本不乱位。

## 8. 未完成 / 未验证

- G6 链接预览（联网/SSRF）、G8/G9 secret/加密：本轮不做。
- Quick Mode 的 WebView 焦点/全局热键交互、中文输入法、Windows/Linux 差异：仅纯函数与编译层验证，未真机验证。
- 图片另存仅验证 core 文件复制/命名/非图片错误与桌面命令编译；未走系统目录选择器真机验收。
- 高亮 fuzzy 无范围（有意留空）；`mixed` 的模糊命中无 mark。
