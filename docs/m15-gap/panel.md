# gap-panel：剪贴板面板位置 / 高度设置键对齐（M15 gap）

> tree=tree-d32856759ad7c3c6 · task=gap-panel · 基线 HEAD aad5ee2 · 状态：实现 + 定向门禁完成，待 lead 验收（未 commit / 未 push）

## 1. 任务契约

让 `clipboard.panelPosition`（cursorScreen / mainScreen / activeWindow）、`clipboard.panelHeight`（数值）、`clipboard.panelHeightLayout`（standard / compact / tall）真实生效，补 UI 与单测；默认值必须等于现状（620 / cursorScreen / standard）。

## 2. 已确认事实（开工读码）

- 原 `apps/yilan-desktop/src/panel.rs:8-9` 固定 520×620、`:39` inner_size、`:68-93` show 只摆 tray 下方；不读任何设置。
- `tray.rs:119-121` 托盘「剪贴板…」→ `panel::show(app, None, Some("clipboard"))`；`tray.rs:137` 左键 toggle → `show(app, Some(rect), None)`；热键走 `clipboard/hotkey.rs::toggle_panel`（原 `position_at_bottom` 鼠标屏底部），不经过 `panel::show`。
- `ui/src/lib/settings/pages/ClipboardPage.svelte:61-89` 三组控件**在 HEAD 已存在**（Select×2 + Stepper，已 patch 对应键），缺 anchor/说明；`catalog.ts:89-90` 两行无锚点。
- 面板默认页是 `network`（`ui/src/App.svelte:42`）；只有 URL `?tab=clipboard` 才是剪贴板页。

## 3. 最终语义（本轮定稿）

| 键 | 语义 | 默认 |
|---|---|---|
| `clipboard.panelHeightLayout` | 相对基准 `panelHeight` 的偏移档：compact −100 / standard 0 / tall +100；未知档按 standard | standard |
| `clipboard.panelHeight` | 基准高度（pt）；**生效高度 = clamp(panelHeight + 档位偏移, 420, 900)** | 620 → 620 / 520 / 720 |
| `clipboard.panelPosition` | cursorScreen=鼠标所在屏（默认/现状）；mainScreen=主屏；activeWindow=前台窗口所在屏 | cursorScreen |

- 高度只在「本次打开目标是剪贴板页」时应用；其它页恢复 620（不改共用窗口其它页布局）。显式 `tab` 优先，否则看窗口当前 URL `?tab=`；无 `tab` 的托盘 toggle / 热键沿用 URL 判页。
- 定位沿用既有公式（托盘：贴 tray 下沿居中；热键：目标屏底部居中），再按目标屏物理矩形 clamp 整块面板（屏缝/越界也留在屏内）。`set_size` 用 LogicalSize（pt），位置用 PhysicalPosition（物理像素），尺寸按目标屏 scale 折算。
- 屏幕选择：cursor/main 由 Tauri monitor 列表定位；activeWindow 用 `yilan_platform::snip::list_windows()`（需屏幕录制权限）取最前 layer0 非本进程窗口中心点；缺目标按 cursor → main → fallback（托盘所在屏）→ 第一块屏回落。
- 存储归一仍沿用 core 既有 200–2000（键表冻结）；**生效**范围 420–900，UI Stepper 改为 420–900。

## 4. 改动清单

| 文件 | 改动 |
|---|---|
| `crates/yilan-core/src/settings2/features.rs` | 新增纯逻辑（:107-205）：`PANEL_HEIGHT_MIN/MAX=420/900`、`panel_layout_delta`、`effective_panel_height`（:126）、`PanelMonitor`（:138）+ `contains`、`monitor_index_at`、`pick_panel_monitor`（:160）、`clamp_panel_origin`（:186）；单测 :672-757（默认 620/520/720、clamp 200/800/2000、未知档、三档选屏与逐级回落、负坐标副屏/屏缝/超屏/NaN clamp） |
| `apps/yilan-desktop/src/panel.rs` | `show`（:89）打开前读 `SettingsStore::new().current().clipboard`；新增 `show_from_hotkey`（:120）、`is_clipboard_tab`/`page_height`（:132,152）、`apply_geometry`（:161）：逻辑尺寸、选屏、托盘/底部锚点、clamp、`set_position`；`active_window_center_points`（:251）、`monitor_index_from_points`、`monitor_rect`；保留 create / navigate_tab / rect_physical 原逻辑；3 条桌面单测（:315+） |
| `apps/yilan-desktop/src/clipboard/hotkey.rs` | `toggle_panel` 末尾改调 `crate::panel::show_from_hotkey(app)`，删除重复的 `position_at_bottom` 与 `PhysicalPosition` 导入（保留 visibility toggle 与 record_target 顺序） |
| `ui/src/lib/settings/pages/ClipboardPage.svelte` | 三组控件已在 HEAD（:67-98），本轮补 anchor（`clipPanelPosition` / `clipPanelHeightLayout` / `clipPanelHeight`）、语义 hint、`HEIGHT_DELTAS` + `effectiveHeight`（:45,53）、Stepper 范围 420–900、页尾说明 |
| `ui/src/lib/settings/catalog.ts` | 面板位置/面板高度两行补 key（:89-90）+ EXTRA 同义词（:160-161）；未增条目，88 计数不变 |
| `ui/src/lib/settings/search.test.ts` | 新增「剪贴板面板位置 / 高度锚点能命中真实页面行」（:78） |
| `docs/m15-gap/panel.md` | 本交接文档 |

未改：tray.rs（无需改）、features 的默认值与 Normalize、defaults.ts/types.ts、settings/api.ts、SettingsWindow.svelte、App.svelte、lib.rs、notify/snip/token。

## 5. 证据（命令 + exit code）

| # | 命令 | 结果 |
|---|---|---|
| 1 | `cargo ck`（/tmp/gap-panel-ck1.log） | **exit 0**（Finished dev profile，7 crates Checking 全过） |
| 2 | `cargo test -p yilan-core settings2::features`（/tmp/gap-panel-core-test.log） | **exit 0**：13 passed / 0 failed（含 4 条新增面板用例） |
| 3 | `cargo test -p yilan-desktop panel::tests`（/tmp/gap-panel-desktop-test.log） | **exit 0**：3 passed / 0 failed（clipboard_height_applies_only_to_clipboard_page / clipboard_tab_resolution_prefers_explicit_target / rect_physical_converts_logical_by_scale） |
| 4 | `cd ui && pnpm check`（/tmp/gap-panel-ui-check.log） | **exit 0**：svelte-check found 0 errors and 0 warnings |
| 5 | `cd ui && pnpm test`（/tmp/gap-panel-ui-test.log） | **exit 0**：tests 104 / pass 104 / fail 0 |

`rustfmt --edition 2021` 仅跑改动文件 features.rs / panel.rs / hotkey.rs：fmt_exit=0。

### UI 离屏实测（未抢焦点）

- 方法：自起 Vite `--port 1491 --strictPort --host 127.0.0.1`（mock 模式）+ headless Chrome `--window-size=760,1100 --screenshot`，打开 `/?window=settings&tab=clipboard`；完成后 job kill，未动用户界面 / 真实 HOME。
- 截图：`../look-evidence/m15-gap-panel-settings.png`（760×1100）。实测呈现：面板位置下拉「鼠标所在屏」、高度档「标准」、高度 Stepper「620 pt」；hint 完整可读（「紧凑 −100 / 标准 0 / 加高 +100；生效 620 pt」「基准高度（pt）420–900；实际 = 基准 + 档位偏移」）；无溢出/重叠；行高仍 34。仅默认态离屏截图，未逐个点选三组控件做交互截图。

## 6. 未完成 / 风险 / 需决策

1. **真窗口未验**：`set_size` / `set_position`、`resizable(false)` 窗口下 programmatic resize、托盘/热键两条入口的真实上屏效果未在真 Tauri 窗口验证（避免抢焦点）；仅编译 + 纯逻辑单测 + 离屏 UI 截图。
2. **多屏混缩 / activeWindow 实测未验**：`active_window_center_points` 依赖屏幕录制权限（`list_windows()` 未授权返回空表 → 回落 cursor）；CG 点坐标 → monitor 用 `物理矩形 / 自身 scale` 近似折点，混合 DPI 副屏可能偏差；取不到时回落顺序已单测。
3. **页签判定以 URL `?tab=` 为准**：面板内点击切页不写 URL（现状，App.svelte 不在本 scope），若先用托盘「剪贴板…」把 URL 置为 clipboard、再在面板内切到其它页，下次关闭/热键唤起仍可能按剪贴板页给高度；从网络页直接点剪贴板再热键则 URL 无 tab → 620。这是既有 URL 页签不同步的边界，未新增前端→后端页签事件。
4. `docs/26-未实现项对齐.md` 第 48–50 行仍写「仅 UI / 无读取方」——不在 write scope，未改；建议 lead 收尾时回写。
5. 无 commit / push；未跑全量 `cargo t` / `cargo lint` / `pnpm build`。
