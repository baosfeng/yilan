# M14.1 / M14.2 / M13.8 / M14.4 · 设置页接线、菜单栏密度布局与 sparkline

> 日期：2026-12-16 · 范围：14.1 三页接线、14.2 密度/布局、13.8 菜单栏 sparkline、14.4 本地发布验证（CI 无 remote，另列未验证）。
> 纪律：未触碰用户运行的 `/Applications/一览.app`、DSH、Chrome；未改真实 HOME 的 yilan 设置/数据库/剪贴板；截图全部为离屏 Vite mock + headless Chrome。

## 1 交付一句话

- Token / 系统 / 权限三个 P1 空态页改为真实页面，搜索索引 77 → 83 条，phase 全部 P0。
- `menuBar.density` 三档（compact / comfortable / spacious）+ `menuBar.layout`（singleLine / twoLine）真正被 `render_title_styled` 消费；改设置经 `settings:changed` 即时唤醒采样线程。
- `systemMonitor.sampleInterval` 真正驱动采样循环；`systemMonitor.panel.*` 过滤面板系统页的卡片与读数。
- 菜单栏 sparkline：24 点历史（CPU / 内存 / 下载）→ 24×18 RGBA 模板火花线；失败降级为标题趋势箭头 ↑↓→。
- `permissions_snapshot` / `permissions_open_settings` / `token_settings_overview` 三条命令接入现有权限、自启、Token 索引线程。
- 本地 release 打包通过：`一览.app` 10MB、`一览_0.1.0_aarch64.dmg` 4.7MB，版本自检全绿。

## 2 改动文件（本轮范围）

| 层 | 文件 | 改动 |
|---|---|---|
| core | `crates/yilan-core/src/menubar.rs` | DENSITIES/LAYOUTS 常量、`render_title_styled`、sparkline RGBA/合成图标/趋势箭头、单测 |
| core | `crates/yilan-core/src/settings2/general.rs` | DENSITIES 三档（接 menubar 常量）+ 三档/两布局归一化测试 |
| core | `crates/yilan-core/src/settings2/keys/table.rs` | `menuBar.density` 白名单加 `spacious`（键数不变） |
| core | `crates/yilan-core/src/settings2/permissions.rs`（新） | 五类权限快照归一 + 深链 + 4 单测 |
| core | `crates/yilan-core/src/settings2/mod.rs` | 只加 `pub mod permissions;` |
| desktop | `apps/yilan-desktop/src/settings/commands.rs` | 新增 permissions_snapshot / permissions_open_settings / token_settings_overview + 2 单测 |
| desktop | `apps/yilan-desktop/src/state.rs` | 采样周期 / settings:changed 唤醒 / 历史 ring / 火花线图标 / 回退箭头 |
| desktop | `apps/yilan-desktop/src/lib.rs` | 只插入 3 条命令注册 |
| ui | `ui/src/lib/settings/pages/{TokenPage,SystemPage,PermissionsPage}.svelte`（新） | 三页真实页面 |
| ui | `ui/src/lib/settings/{catalog,api,types,mock,defaults,SettingsWindow}.ts/svelte`、`search.test.ts` | 接线、mock、83 条索引、13 provider 同步 |
| ui | `ui/src/lib/settings/pages/{GeneralPage,CapturePage}.svelte` | 密度/布局控件；热键 note 消费后端 implemented/note（不含静态 M11 文案） |
| ui | `ui/src/App.svelte`、`ui/src/lib/system/{SystemPage,SystemOverview}.svelte` | 面板显示项过滤 + 采样周期页头文案 |
| docs | `docs/16-M8契约.md` | 三档密度语义、新命令、M14 接线注；键数/行数仍 135/77 |
| docs | `docs/m14-menu/*` | 本文 + 6 张截图 + mock HTML |

未改 provider 注册 / billing 其它文件；`BILLING_KINDS` 只同步 id/title（13 家，顺序同 `crates/yilan-billing/src/kinds.rs`）。

## 3 M14.1 三页逐字段来源（真实数据，不是静态展示）

### 3.1 Token 用量（`ui/src/lib/settings/pages/TokenPage.svelte`）

| 页面行 | 字段 | 来源命令 / 实现 |
|---|---|---|
| 四类来源目录 | `sources[]`（`id` / `label` / `dir` / `present`） | `token_settings_overview` → `token_source_dirs()`：取 `crate::token::index::roots_from_env()` 同一份 `SourceRoots`，按 `TokenSource::ALL` 列 DSH / Claude Code / Codex / OpenCode 的目录并用 `roots.present()` 标「已发现 / 未发现」；HOME 前缀显示为 `~` |
| 状态（索引中 / 已索引 / 数据源不可用） | `available`, `error`, `indexing`, `indexedFiles`, `totalFiles` | 同一命令读 `TokenState::status()`（由真实后台索引线程更新）；事件 `yilan://token-updated` 250ms 合并刷新 |
| 事件数 | `eventCount` | 同一命令；来自 SQLite `token_event_count()` 的索引线程状态 |
| 已索引文件 | `indexedFiles / totalFiles` | 同一命令 |
| 最近扫描 | `lastScanMs` | 同一命令（Unix ms，界面本地化时间） |
| 重建索引按钮 | — | 现有 `token_rebuild` 命令（`IndexRequest::Rebuild`：清空索引后重扫，不动原始会话文件）；按钮只在 `available && !indexing` 时可点 |
| 解压工具 | `decompressor.{name,available,detail}` | 同一命令 → `decompressor_status()`：用真实的 `yilan_token::scan_reader` 解一个 19 字节内嵌 zstd 帧做探针；通过则显示「就绪」，否则「—」 |

说明：多源索引（M13.4，其他 agent 本轮并发落盘）已经按 HOME 扫四类来源，所以会话目录跟着真实 `SourceRoots` 展示；但 `token.autoIndex.*`、`token.source.*`、`harness.sessionsRootPath` 仍未被索引线程消费（轮询固定 60s），因此本页不展示这些假开关。

### 3.2 系统（`ui/src/lib/settings/pages/SystemPage.svelte`）

| 页面行 | 字段 | 来源命令 / 键 |
|---|---|---|
| 采样周期 | `systemMonitor.sampleInterval`（ms，默认 1000，夹紧 500–5000） | `settings_patch` 写设置 → `state.rs` 采样线程每拍 `sleep(clamp(500,5000))`；`settings:changed` 经 `app.listen` 唤醒，改后下一次采样立即用新间隔。控件 0.5s / 1s / 2s / 5s（保留旧的非标准值选项） |
| 面板显示项 · CPU | `systemMonitor.panel.cpu` | `settings_patch` → `App.svelte` 的 `settingsGet()` + `settings:changed` → `SystemPage` → `SystemOverview` 隐藏 CPU 卡与顶部 CPU 读数 |
| 面板显示项 · GPU | `systemMonitor.panel.gpu` | 同上；隐藏 GPU 卡与顶部 GPU 读数 |
| 面板显示项 · 内存 | `systemMonitor.panel.memory` | 同上；隐藏内存卡与顶部内存读数 |
| 面板显示项 · 磁盘 | `systemMonitor.panel.disk` | 同上；隐藏磁盘卡 |
| 面板显示项 · 温度 | `systemMonitor.panel.thermal` | 同上；隐藏传感器卡与状态带温度读数 |

面板系统页的 `.duo` / `.quad` / `.status` 由固定两/四列改成 `grid-auto-flow: column`，隐藏某项后不会留半格空洞；系统页头「采样 Xs」也改为读 `sampleInterval`。`systemMonitor.menuBar.showsCPU` 是老键，仍未消费，未在本页放开关。

### 3.3 系统权限（`ui/src/lib/settings/pages/PermissionsPage.svelte`）

命令 `permissions_snapshot`（`apps/yilan-desktop/src/settings/commands.rs:163`）逐行组装后交给 core 纯函数 `settings2::permissions::normalize`：

| 类别（固定顺序） | 状态来源 | 说明 |
|---|---|---|
| 屏幕录制 `screen_recording` | `yilan_platform::permission::snapshot()` → `snip::permission::screen_recording_granted()` | 深链 `Privacy_ScreenCapture`；未拿到状态 → `unknown` → 界面「—」 |
| 辅助功能 `accessibility` | 同快照 → `AXIsProcessTrusted()` | 深链 `Privacy_Accessibility` |
| 通知 `notifications` | `yilan_platform::permission::snapshot()` 的 kind 占位 + desktop 用 `tauri_plugin_notification::permission_state()` 覆盖 | 插件 `Granted`/`Denied` → `granted`/`denied`，其余 `unknown` |
| 剪贴板 `clipboard` | core 归一强制 `not_applicable` | `actionable=false`、无深链；界面写「无需授权」 |
| 开机自启 `autostart` | `yilan_platform::autostart::status()`（LaunchAgent 登记态） | `reason` 非空（读失败/降级）→ `unknown` + `detail=reason`，界面「—」+原因；正常 on/off → granted/denied；深链 `LoginItems-Settings.extension` |

- 深链命令 `permissions_open_settings(kind)`：走 core 的 `deep_link`（未知 kind 返回 false 且不启动进程），macOS 用 `/usr/bin/open <url>`；本轮未实际打开（会弹系统设置、干扰用户界面）。
- 旧 `system_permission_status` 保留；设置窗口的通知权限现在统一从 `permissions_snapshot` 取 notifications 行。

## 4 M14.2 菜单栏三档密度 / 单行双行

| 档 | 值 | 项间分隔 | 实测 title（快照：↓12.5 K/s ↑800 B/s CPU 12% MEM 50%） |
|---|---|---|---|
| 紧凑 | `compact`（默认） | 1 空格 | `↓12.5 K/s ↑800 B/s CPU 12% MEM 50%` |
| 舒适 | `comfortable` | 2 空格 | `↓12.5 K/s  ↑800 B/s  CPU 12%  MEM 50%` |
| 宽松 | `spacious` | ` · ` | `↓12.5 K/s · ↑800 B/s · CPU 12% · MEM 50%` |
| 双行 | `layout = twoLine`（与任意密度组合） | 均衡拆两行（4 项→2+2，3 项→2+1） | `↓12.5 K/s ↑800 B/s\nCPU 12% MEM 50%` |

- 实现：`crates/yilan-core/src/menubar.rs:214` `render_title_styled(config, density, layout, snap)`；`render_title` 保留为 compact / singleLine 兼容入口。`MenubarConfig` 结构未加字段（序列化形状保持 `{"enabled","unitCompact"}`）。
- 设置页：`GeneralPage.svelte` 菜单栏卡新增「密度」三档、「布局」两档，锚点 `menubarDensity` / `menubarLayout`；`settings_patch` → `settings:changed` → 采样线程 `app.listen` 唤醒即时刷新 `set_tray_title`。
- 归一化：`DENSITIES = [compact, comfortable, spacious]`；未知值回落 `compact`（`settings2/general.rs` 单测），`menuBar.density` 键默认与契约不变。
- 单测：`three_density_tiers_render_distinct_titles`（三档输出互不相等 + 未知档回落）、`two_line_layout_splits_balanced_and_differs_from_single_line`、`menu_bar_accepts_three_densities_and_two_layouts`。
- 截图：`02-menubar-title-mock.png`（三档 + 双行，标题字符串由真实 core 函数离屏生成；菜单栏外观是 mock）。

## 5 M13.8 菜单栏 sparkline

- 历史：`state.rs` 采样线程维护 24 点 ring（`HISTORY_LEN`）——CPU 比例、内存比例、下载速率（network `rx_rate`；拿不到 network 不 push，不造 0）。
- 选择：`sparkline_metric(config)` 在已勾选指标里按 CPU → 内存 → 下载 的优先级取一个；没勾选这三个则不出火花线。
- 生成：`sparkline_rgba(samples, 24, 18)` 返回 24×18 RGBA（白 RGB + alpha，模板图只看 alpha）；空样本全透明，常数画中线，首尾不同结果不同。
- 图标：`compose_sparkline_icon` 把原托盘模板图（`tray@2x.png` 36×36 最近邻缩到 18 高）+ 2px gap + 24×18 火花线合成 44×18，`TrayIcon::set_icon_templated` 每拍更新。
- 降级：`set_icon_templated` 返回 Err（或托盘不可用）时只记一次日志并停止尝试，标题末尾追加 `trend_arrow`（↑ / ↓ / →，首尾相对变化 ±5% 内算平稳）；取消勾选 / 历史不足时恢复原托盘图标。
- 单测：`sparkline_rgba_is_transparent_for_empty_and_distinguishes_direction`、`compose_icon_keeps_logo_and_appends_sparkline`、`trend_arrow_reports_direction_with_deadband`、`sparkline_metric_prefers_cpu_then_memory_then_downlink`。
- 截图：`03-sparkline-24x18.png` 为真实 `sparkline_rgba` 输出（放大展示在 mock 页），见 `02-menubar-title-mock.png`。
- **未验证**：真实 NSStatusItem 是否接受 `set_icon_templated` 的 44×18 尺寸 / 模板着色、1Hz 刷新是否顺滑、以及 `twoLine` 标题换行是否在系统菜单栏生效。未启动 GUI（会占用用户菜单栏），所以这里不写「通过」。

## 6 M14.4 发布验证

| 命令 | exit | 结果 |
|---|---|---|
| `actionlint`（`.github/workflows/*.yml`） | 0 | 无输出 |
| `bash scripts/sync-version.sh --check` | 0 | 五处清单一致 = 0.1.0 |
| `pnpm package`（后台 job，最终版代码再跑一次） | 0 | release 编译 2m02s；`target/release/bundle/macos/一览.app`（10MB / 9.54 MiB）、`target/release/bundle/dmg/一览_0.1.0_aarch64.dmg`（4.73 MiB）；自检 5/5 通过：Info.plist 0.1.0、dmg 命名、app 大小 |

产物：
- [/Users/bsfeng/IdeaProjects/look/target/release/bundle/macos/一览.app](/Users/bsfeng/IdeaProjects/look/target/release/bundle/macos/一览.app)
- [/Users/bsfeng/IdeaProjects/look/target/release/bundle/dmg/一览_0.1.0_aarch64.dmg](/Users/bsfeng/IdeaProjects/look/target/release/bundle/dmg/一览_0.1.0_aarch64.dmg)
- `/Applications/一览.app` 未触碰（修改时间仍为 Dec 13 22:04:06）。

**未验证**：GitHub CI / release workflow 真实运行——仓库无 `git remote`，无法 push 到远端触发；只做了 actionlint 静态校验 + 本地打包。M9 遗留项在这轮仍未闭环。

## 7 验收命令结果

| 命令 | exit | 结果 |
|---|---|---|
| `cargo ck` | 0 | 只剩他人 snip/token 既有 dead_code warnings |
| `cargo t`（输出 `/tmp/m14-menu.log`） | 0 | **988 passed / 0 failed / 4 ignored** |
| `cd ui && pnpm check` | 0 | 0 errors / 0 warnings |
| `cd ui && pnpm test` | 0 | 76 passed / 0 failed |
| `cd ui && pnpm build` | 0 | 335 modules，685ms |
| `rustfmt --check`（本轮 Rust 文件） | 0 | 见上文件范围 |
| `actionlint` | 0 | — |
| `pnpm package` | 0 | 见 §6 |

新增单测明细（都出现在 `/tmp/m14-menu.log`）：menubar 三档 / 双行 / sparkline RGBA / 合成图标 / 趋势箭头 / 指标选择；settings2 permissions 4 条；general 三档两布局 1 条；keys 三档白名单 1 条；desktop zstd 探针 / Token 总览 camelCase 2 条。

补充：`cargo lint`（全仓 clippy -D warnings）exit 101，报错全在 `crates/yilan-store/src/lib.rs`（`:116` `large_enum_variant` 的 `EditOutcome`，以及 `:1918` 起的 `cloned_ref_to_slice_refs` 测试，均来自其他 agent 本轮新增，未触碰）；本轮文件在 `/tmp/m14-lint.log` 中零命中。单独 `cargo clippy -p yilan-core --all-targets -- -D warnings` exit 0；desktop clippy 同样被 yilan-store 依赖错误挡住。

### 7.1 既有测试断言改动（逐条原因）

- `ui/src/lib/settings/search.test.ts` 原「77 行设置项全部登记」→ 83 行：Token 6→4 条、系统 4→7 条、权限 1→6 条（三个空态页的占位索引换成真实页面的行 / 锚点，其余分类未动）。同一测试文件新增三页 P0、无 pending、锚点命中三条断言；原「保留 / 额度 / 深色 / limit / 11 分类 / 互传 hidden」断言未改。
- `crates/yilan-core/src/menubar.rs` 原 `config_defaults_and_serializes_contract_shape` 断言 JSON 不变（未给 MenubarConfig 加字段）；原有 `menu_bar_unknown_style_falls_back` / `sample_interval_is_clamped` 未改，新增三档 / 双行 / sparkline 测试。
- 契约 `docs/16-M8契约.md` 键数 135 / 行数 77 未变；只追加 M14.2 三档语义与新命令说明。

## 8 未验证项（不包装成通过）

1. **真实托盘行为**：sparkline 图标（set_icon_templated 44×18）与 twoLine 换行没有在真实菜单栏截图；未启动隔离 GUI（会占用用户菜单栏）。生成函数与降级路径只有单测 + 代码路径。
2. **真实设置窗口里的三页**：截图是离屏 Vite mock（headless Chrome），不是 Tauri webview 里跑真实命令的截图。命令层自己做了解析测试与 `cargo ck`/`cargo t`，但三页真实点按未在隔离 app 里走查。
3. **权限深链**：`permissions_open_settings` 未实际调用打开系统设置（会切到系统设置 app，属于用户界面动作）；只验证纯函数深链与注册。真实 TCC 授权态 / 通知插件 / LaunchAgent 读取只在单测输入层 + 平台既有测试覆盖。
4. **Token 重建**：未在真实数据上点「重建索引」（会清空真实索引，需隔离 HOME）；复用的是此前已验收的 `token_rebuild` 命令。zstd 探针单测通过（实际解一个 zstd 帧）。
5. **采样周期实时计时**：没有用隔离 GUI 测 500ms / 5000ms 的实际 tick 间隔；代码只做 clamp + sleep(interval)，由 settings:changed 唤醒。
6. **面板显示项真实隐藏截图**：过滤逻辑已接 `App.svelte` → `SystemPage` → `SystemOverview`，`pnpm check/build` 过；没有把面板 mock 的开关态逐项点过截图。
7. **CI / Release 真跑**：无 remote，未触发；见 §6。
8. **`systemMonitor.menuBar.showsCPU`**、**`menuBar.labelStyle` / `customLabels` / `template`**、**`token.autoIndex.*` / `token.source.*` / `harness.sessionsRootPath`** 仍是未消费键；不在本轮任务范围，本页没有放假控件。

## 9 截图索引

| 文件 | 内容 |
|---|---|
| `01-token.png` | Token 用量页（会话目录 / 索引状态 / 重建索引 / 解压工具） |
| `01-system.png` | 系统页（采样周期 / 面板显示项 5 开关） |
| `01-permissions.png` | 系统权限页（五类 + 深链按钮 + 刷新快照） |
| `01-general.png` | 通用页菜单栏卡（单位档 / 密度三档 / 布局两档） |
| `02-menubar-title-mock.png` / `.html` | 三档密度 + 双行标题 mock（字符串取自真实 core 渲染输出）+ sparkline 放大预览 |
| `03-sparkline-24x18.png` | 真实 `sparkline_rgba` 输出的 24×18 透明 PNG |

离屏环境：Vite 8.4.4 dev（独立端口 1436，`--bypass-lock`，因别的 agent 已占用 1432–1435）；headless Chrome (`--user-data-dir=/tmp/m14-chrome*`)，760×540（Token 页因内容滚到卡外，用 760×820 视口展示完整内容）。命令与服务均为本任务自建，未复用 / 停止他人进程。
