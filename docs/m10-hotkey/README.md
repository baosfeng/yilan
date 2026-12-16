# M10.4 · 六个截图热键真正注册

> 里程碑：`docs/20-对标差距与新里程碑.md` 10.4（P0 契约闭环）
> 契约：[14-M6契约](../14-M6契约.md) §1.11（全局热键与窗内键位是两套）、§1.9（贴图重启不恢复）
> 实现：m10-hotkey · 2026-12-16 · 本机 macOS 27.2.1（1512×982 @2x，单屏）

## 1 结论

设置页 6 个截图热键全部由后端注册为全局热键；改 `snip.hotkeys` 后旧键立刻注销、新键立刻生效
（不重启）；非法 / 重复 / 被占用的键不再静默：后端回传 `HotkeyStatus`，设置页卡片标红并逐行说明。
`scroll` / `ocr` 已占键位但行为随 M11 落地，触发时写日志 + 发事件 + 尝试系统通知。

## 2 键位 → 启动模式

| 动作 | 默认键 | 触发行为 | 行为 |
|---|---|---|---|
| `region` 区域截图 | `⌃⇧S` | `SnipState::begin()` 拉起覆盖层（框选） | 已落地 |
| `window` 窗口截图 | `⌃⇧W` | 拉起覆盖层；无选区时覆盖层本来就是窗口悬停 / 单击选中 / `Tab` 循环态 | 已落地 |
| `fullScreen` 全屏截图 | `⌃⇧F` | 不建覆盖层：撤掉残留覆盖层 → 抓主屏整屏 → `export::publish_png`（1MB 预算复制 + `Snipaste_*.png` 落盘） | 已落地 |
| `scroll` 滚动截图 | `⌃⇧L` | 日志 + `yilan://snip-hotkey-hint` + 系统通知「滚动截图随 M11.3 落地，本次不截图」 | 占位 |
| `ocr` 识别文字 | `⌃⇧O` | 同上「识别文字随 M11.1 落地，本次不识别」 | 占位 |
| `pin` 截图并贴图 | `⌃⇧P` | `SnipState::pin_restore()` 恢复最近一张；恢复池空时给提示 | 已落地 |

`window` 的「直接进入窗口点选态」不新增启动参数：定稿的覆盖层无选区即窗口命中（`ui/src/lib/snip/Overlay.svelte`）。

## 3 改动文件（均在 write scope 内）

| 文件 | 行数 | 改动 |
|---|---|---|
| `crates/yilan-core/src/snip/hotkey.rs` | 461 | **新增**：`SnipAction` / `Modifier` / `Chord` / `Issue` / `Entry` / `Plan`，键位串解析、空串回落默认、非法与重复判定、未落地动作文案；9 条单测 |
| `crates/yilan-core/src/snip/mod.rs` | — | 声明并导出 `hotkey`（+2 行） |
| `apps/yilan-desktop/src/snip/hotkey.rs` | 583 | 重写：六键注册 / 重注册 / 动作分发 / `HotkeyRuntime` 状态 / 2 个 Tauri 命令 / 2 个自检钩子 |
| `apps/yilan-desktop/src/snip/mod.rs` | — | 仅热键接线：`init(app, port, settings)` 新增 `settings` 参数并调 `hotkey::install(app, state, settings)` |
| `apps/yilan-desktop/src/lib.rs` | — | `invoke_handler` 追加 `snip_hotkeys_status` / `snip_hotkeys_sync`；`setup` 给 `snip::init` 传 `settings.clone()` |
| `ui/src/lib/settings/pages/CapturePage.svelte` | 343 | 快捷键行显示后端状态（占用 / 重复 / 非法 / 不支持）；scroll / ocr 注明「随 M11 落地，按下时给提示」；卡片 meta 变「6 个 · N 个未生效」并标红；改键后调 `snip_hotkeys_sync` |

未改：`ui/src/lib/snip/**`、`settings2`、`tray/panel/state.rs`、`overlay.rs`、`clipboard/**`、`token/**`、`ocr`、`system_alert`。

## 4 关键实现

### 4.1 注册与重注册（`apps/yilan-desktop/src/snip/hotkey.rs`）

- `install`（:95）：建 `HotkeyRuntime` 并 `manage`，按 `settings.current().snip.hotkey` 调 `apply`，再 `app.listen("settings:changed")`。
- `watch`（:228）：任何写设置入口都会 emit `settings:changed`（`settings_patch` / `reset_section` / `restore_backup`）；
  listener 发现 `snip.hotkey` 与上次应用的不等，就重新 `apply`。
- `apply`（:246）：先 `unregister` 上一轮**本模块注册过**的 Shortcut（不碰剪贴板的 `⌥⌘V`），再按 `Plan::resolve` 逐个
  `on_shortcut`；每条记录 `HotkeyStatus` 并 `emit("yilan://snip-hotkeys")`，同时 `eprintln!` 一行状态。
- 失败不静默：`occupied`（插件返回 Err，多为被其他 App 占用）、`duplicate`、`invalid`、`unsupported` 都带 `detail`，
  设置页卡片标红 + 行内 hint + 底部汇总一行。
- 事件通道之外的第二条保险：`snip_hotkeys_sync` 命令按当前设置幂等重注册并返回状态；设置页改键后 320ms 调一次。

### 4.2 纯映射（`crates/yilan-core/src/snip/hotkey.rs`）

- `Chord::parse`：按 `+` 拆，修饰键别名（`ctrl/control`、`alt/option/opt`、`meta/cmd/command/super/win`）与大小写归一，
  去重后固定 `⌃⌥⇧⌘` 顺序；键名只收单个字母 / 数字或 `F1`–`F20`；裸字母 / 数字**拒绝**（会吞全局输入），
  `F1`–`F20` 可裸用（与设置页录制控件 `normalizeHotkey` 同口径）。
- `Plan::resolve`：配置为空 → 回落默认并标 `fallback`；非法 → 保留原串回显 + `Issue::Invalid`；
  重复 → 按动作顺序（region → window → fullScreen → scroll → ocr → pin）先到先得，后出现者 `Issue::Duplicate { first }`。
- 冲突文案：`快捷键被占用：与「区域截图」重复，未注册`。

### 4.3 状态与命令

`HotkeyStatus { action, label, chord, display, state, detail?, implemented, note? }`（camelCase）：

| state | 含义 | 设置页 |
|---|---|---|
| `ok` | 注册成功 | 无提示（scroll / ocr 额外显示 M11 说明） |
| `occupied` | 系统拒绝注册（多为被其他 App 占用） | 标红 + 「快捷键被占用：注册失败（…）」 |
| `duplicate` | 与另一截图动作同键 | 标红 + 「快捷键被占用：与「X」重复，未注册」 |
| `invalid` | 串非法（缺修饰键 / 未知修饰键 / 不支持键名） | 标红 + 原因 |
| `unsupported` | 语法合法但平台无对应键码 | 标红 + 原因 |

命令：`snip_hotkeys_status()`（读最近一次）、`snip_hotkeys_sync()`（立即按当前设置重注册）。
事件：`yilan://snip-hotkeys`（状态数组）、`yilan://snip-hotkey-hint`（未落地动作的 `{title, body}`）。

### 4.4 开发/自检钩子（仅 env 触发，不影响正常路径）

- `YILAN_SNIP_HOTKEY_SELFTEST="fullScreen=ctrl+shift+9;pin=region"`：启动 2.5s 后按设置页同一条
  `SettingsStore::patch` 改键并 emit `settings:changed`，随后打印各状态与 `is_registered` 断言。`value` 也可写动作 slug
  （`pin=region` = 设成 region 当前的键）。
- `YILAN_SNIP_HOTKEY_ACTION_SELFTEST=pin`：不经全局键盘直接调动作分发；先把现有贴图关进恢复池，再走 `restore_pin`。
  只支持 `pin`（其余动作会拉起覆盖层 / 抓屏）。

## 5 单测（core，9 条）

`crates/yilan-core/src/snip/hotkey.rs`：默认六键全部可注册、空串回落默认、非法串集合（缺修饰键 / 未知修饰符 /
`shift+ctrl` 顺序 / 裸字母 / 裸数字 / 双字符键名 / F21 / 全角键名）、修饰键别名与大小写归一、`F1–F20` 可裸用、
重复键标记在后出现的动作上、显式配置与回落默认撞键、非法项保留原串回显、未落地动作的 `pending_note`。

## 6 验收命令与结果

| 命令 | exit | 结果 | 证据 |
|---|---|---|---|
| `cargo ck` | **0** | 全仓类型检查通过 | [`logs/cargo-ck.log`](logs/cargo-ck.log) |
| `(cargo t > /tmp/m10-hotkey.log 2>&1; echo exit=$?)` | **0** | 16 个测试目标全 ok；合计 **880 passed / 0 failed**；其中 `snip::hotkey::tests` **9 passed** | [`logs/cargo-t.log`](logs/cargo-t.log) |
| `cd ui && pnpm check` | **0** | `svelte-check found 0 errors and 0 warnings` | 本次运行输出 |

`cargo t` 曾因并行任务的两个无关测试（`system_proctree::tests::self_parent_and_cycles_do_not_recurse`、
`system_sensors::tests::categories_follow_names`）失败；它们收尾后重跑，上表为最终一次结果。

## 7 真机逐项（22:50–22:52 采集，均早于 lead 的「不再合成输入」纪律）

启动：`YILAN_PIN_SELFTEST=/tmp/m10-hotkey-pin.png ./target/debug/yilan-desktop`（一个 260×169 测试贴图）。

| 项 | 操作 | 实测 | 证据 |
|---|---|---|---|
| `⌃⇧W` | 合成 `ctrl+shift+w` | 覆盖层 1.6s 内上屏，顶部提示「拖拽框选 · 单击选窗口 · Tab 循环 ⌘A 全选 · ⌘F 全屏 · Esc 取消」；`Tab` 后选中窗口（尺寸标签 3024 × 66 + 工具条） | [`01-window-key.png`](01-window-key.png)、[`01b-window-tab.png`](01b-window-tab.png) |
| `⌃⇧F` | 合成 `ctrl+shift+f` | 落盘 `~/Pictures/NetworkMonitor Snips/Snipaste_2026-12-16_22-50-44.png`，`sips` = **3024×1964**（= 屏 1512×982 ×2），2,341,338 字节；日志「并复制到剪贴板」 | [`02-fullscreen-saved.png`](02-fullscreen-saved.png)（即落盘原文件）、[`logs/realmachine-hotkeys.log`](logs/realmachine-hotkeys.log) |
| `⌃⇧L` | 合成 `ctrl+shift+l` | 日志「截图热键提示 · 滚动截图：滚动截图随 M11.3 落地，本次不截图」；**无系统通知横幅**（原因见 §9.4） | [`03-scroll-hint.png`](03-scroll-hint.png)（桌面截图，无可见横幅）、同上日志 |
| `⌃⇧O` | 合成 `ctrl+shift+o` | 日志「截图热键提示 · 识别文字：识别文字随 M11.1 落地，本次不识别」；无横幅（同上） | [`04-ocr-hint.png`](04-ocr-hint.png)、同上日志 |
| `⌃⇧P` | 真机按键**未做**（见 §9.1） | 动作分发链路在隔离环境验证：见 §8 | [`logs/isolated-pin-action.log`](logs/isolated-pin-action.log) |

真机日志（节选，完整见 `logs/realmachine-hotkeys.log`）：

```
yilan: 截图热键 区域截图 ⌃⇧S → ok
...
yilan: 截图热键 截图并贴图 ⌃⇧P → ok
yilan: 窗口截图热键：覆盖层进入窗口点选态（悬停高亮 / 单击选中 / Tab 循环）
yilan: 全屏截图已保存 /Users/bsfeng/Pictures/NetworkMonitor Snips/Snipaste_2026-12-16_22-50-44.png（3024x1964px，2341338 字节）并复制到剪贴板
yilan: 截图热键提示 · 滚动截图：滚动截图随 M11.3 落地，本次不截图
yilan: 截图热键提示 · 识别文字：识别文字随 M11.1 落地，本次不识别
```

> 副作用披露：上述真机采集是应用正常输出——全屏截图写进了用户的 `~/Pictures/NetworkMonitor Snips/`，
> 且通过 `publish_png` 改了剪贴板（图片）。之后按新纪律未再对真实用户环境做任何全局输入 / 配置 / 剪贴板操作。

## 8 隔离验证（lead 新纪律之后）

全部用 `HOME=/tmp/m10-hotkey-home*` 独立配置目录起 debug 实例（独立 settings.json），只 `kill` 自己启动的 pid；
不再合成任何全局键盘鼠标输入、不打开设置窗口、不碰用户配置与剪贴板。

| 验证 | 方式 | 结果 | 证据 |
|---|---|---|---|
| 默认六键启动 | `HOME=/tmp/m10-hotkey-home` 启动 3.5s | 六行 `截图热键 … → ok` | [`logs/isolated-boot.log`](logs/isolated-boot.log) |
| 改键重注册 | `HOME=/tmp/m10-hotkey-home4 YILAN_SNIP_HOTKEY_SELFTEST='fullScreen=ctrl+shift+9;pin=region'` | 写设置 → `settings:changed` → `注销上一轮 6 个键` → `全屏截图 ⌃⇧9 → ok`；`截图并贴图 ⌃⇧S → duplicate（快捷键被占用：与「区域截图」重复，未注册）`；自检 `全屏截图 改键 ctrl+shift+f → ctrl+shift+9：旧键已注册=false，新键已注册=true`；`截图并贴图 改键 ctrl+shift+p → ctrl+shift+s：旧键已注册=false，新键已注册=false` | [`logs/isolated-rebind-conflict.log`](logs/isolated-rebind-conflict.log) |
| `⌃⇧P` 动作链路 | `HOME=/tmp/m10-hotkey-home3 YILAN_PIN_SELFTEST=… YILAN_SNIP_HOTKEY_ACTION_SELFTEST=pin` | 贴图 id=1 创建 → `热键动作自检：贴图 1 已关闭进恢复池` → `贴图热键恢复了贴图 id=2` | [`logs/isolated-pin-action.log`](logs/isolated-pin-action.log) |
| 设置页冲突提示 | 离屏渲染：`/tmp` 复制 `ui/` → `vite build` → 本地静态服务（独立端口 17831）→ Chrome headless 截图；副本里注入与后端同形状的 `HotkeyStatus`（真实仓库**不含**注入） | 卡片标题 `6 个 · 1 个未生效` + 红色描边；`截图并贴图` 行 hint「快捷键被占用：与「区域截图」重复，未注册」；底部红字汇总；scroll / ocr 行显示「热键已注册；…随 M11.x 落地，按下时给提示」 | [`05-conflict-settings-offscreen.png`](05-conflict-settings-offscreen.png) |

隔离改键日志节选：

```
yilan: 热键自检已写入设置（fullScreen=ctrl+shift+9，pin=ctrl+shift+s）
yilan: 截图热键配置变化，重注册
yilan: 截图热键注销上一轮 6 个键
yilan: 截图热键 全屏截图 ⌃⇧9 → ok
yilan: 截图热键 截图并贴图 ⌃⇧S → duplicate（快捷键被占用：与「区域截图」重复，未注册）
yilan: 热键自检 全屏截图 改键 ctrl+shift+f → ctrl+shift+9：旧键已注册=false，新键已注册=true
yilan: 热键自检 截图并贴图 改键 ctrl+shift+p → ctrl+shift+s：旧键已注册=false，新键已注册=false
```

## 9 未验证项

1. **`⌃⇧P` 真实按键触发未验证**：新纪律禁止合成全局输入。已用动作自检走同一 `perform → restore_pin` 链路（关闭进恢复池 → 恢复成功），
   剩下的只是「Carbon 热键回调 → perform」这一跳；`region` / `window` / `fullScreen` / `scroll` / `ocr` 的同一跳已在 22:50–22:52 真机验过。
2. **改键后「真实按旧键无反应、按新键生效」未按键验证**：证据是重注册日志 + 插件 `is_registered(旧键)=false / is_registered(新键)=true`；
   没有做真实按键（新纪律禁止）。
3. **设置页真机截图未拍**：未打开真实 Tauri 设置窗口（会抢焦点）；`05-…png` 是离屏渲染 + 注入状态，验证的是渲染与文案，
   不是真实后端回包的端到端画面。真实命令 `snip_hotkeys_status` 的返回结构由 Rust 侧 `HotkeyStatus`（camelCase）与 TS interface 对齐，
   但未在真实设置窗口里逐字段核对。
4. **系统通知横幅未验证**：未签名的 debug 二进制被 macOS `usernoted` 拒收（日志 `Failed to validate application at /…/target/debug/yilan-desktop -67034`），
   `notification().show()` 仍返回 `Ok(())`。日志已记录通知权限与投递结果；打包签名的 app 里的横幅表现未测。
5. **`occupied`（被其他 App 占用）未真机触发**：错误分支存在且会写状态，但没造真实占用样本；`duplicate` / `invalid` 已覆盖。
6. **多屏**：`fullScreen` 取原点 `(0,0)` 的主屏，找不到则取列表第一块屏；副屏 / 混合缩放未测。
7. **提示事件无面板消费方**：`yilan://snip-hotkey-hint` 已广播，但 `ui/src/App.svelte` 面板 toast 不在本次 write scope，未接；
   目前未落地动作的可见反馈依赖系统通知（打包版）与日志。

## 10 复现

```bash
cargo ck
(cargo t > /tmp/m10-hotkey.log 2>&1; echo exit=$?)
cd ui && pnpm check

# 隔离验证（只用临时 HOME，不碰 ~/Library/Application Support/yilan）
cargo build -p yilan-desktop
HOME=/tmp/m10-hotkey-note nohup ./target/debug/yilan-desktop > /tmp/boot.log 2>&1 &
HOME=/tmp/m10-hotkey-home4 YILAN_SNIP_HOTKEY_SELFTEST='fullScreen=ctrl+shift+9;pin=region' ./target/debug/yilan-desktop
```
