# M11.6 贴图增强 · M11.7 上传出口 · OCR UI / 热键真实接线

> 实现子 agent：m11-pin · 2026-12-16 · 范围：`crates/yilan-core/src/snip/**`、`apps/yilan-desktop/src/snip/**`、`ui/src/lib/snip/**`、`apps/yilan-desktop/src/lib.rs`（仅 4 行命令注册）、`docs/m11-pin/**`。
> 未改：settings2 / yilan-store / clipboard / token / billing / ocr 模块本体 / settings UI / tray / panel / state / system_info；未 commit。

## 1 交付总览

| 任务 | 落地 | 证据 |
|---|---|---|
| 11.6 鼠标穿透 | 右键切换该贴图 `setIgnoresMouseEvents`；`snip_pin_action(action=clickThrough/normal)`；⌃⇧V 贴图热键若存在穿透贴图则先把它们全部找回普通态（否则保持原「恢复最近关闭」语义） | core `pin.rs` 单测 2 条；隔离运行 A/C 日志 `pin-runA.log` / `pin-runC.log`（穿透 [1,2] → 热键找回后 manifest click_through=false） |
| 11.6 分组 | `PinRequest.group`；`snip_pin_create(group)`；`snip_pin_action(action=groupHide/groupShow/groupToggle/groupClose, group)`；同组一起 `orderOut/orderFront`、一起 `close` 进恢复池；`hidden_groups` 随清单持久化 | core 单测（组显隐/关闭/成员）；隔离运行 B/D 日志（`group=Some("demo")`、`hidden=true` 恢复、组内关闭）；**管理 UI 入口未做（属 M14.3）** |
| 11.6 重启恢复 | `<config_dir>/yilan/pins.json` + `pins/pin-<id>.png`；create/移动/缩放/透明度/旋转/编辑/分组/穿透/关闭/销毁均持久化；启动 900ms 后按清单恢复（保留 id、frame、scale、alpha、rotated、group、clickThrough、sourceText）；缺图/坏记录剔除并回写，孤儿 PNG 清理；损坏清单不覆盖 | core `pin_store.rs` 4 条 + desktop `pin_store.rs` 3 条；隔离运行 A→B→C→D（重启恢复 2 张、清理后只剩 id=2 与 pin-2.png） |
| 11.6 贴图内再标注 | 空格（`PinCommand::Edit`）→ 隐藏贴图 + 打开同尺寸 Tauri 标注窗（复用 `Overlay.svelte` / 标注 / `flattenSelection`）；`snip_pin_edit(action=backdrop/commit/cancel)` 取当前位图、写回压平 PNG、取消恢复显示；工具条在贴图编辑态隐藏滚动/识别/上传 | UI mock 截图 `10-pin-edit-mode.png` / `11-pin-edit-annotated.png`；`report.json` 记录 commit invoke（id=7, action=commit）且 mock `plugin:window\|close` 被调用；原生窗未真机点过（见未验证） |
| 11.7 上传出口 | `<config_dir>/yilan/upload.json`（command / args 模板 / format / timeoutMs）；`snip_upload` 命令（path 或覆盖层选区二选一）；选区先按 Snipaste_ 命名落盘；脚本不经 shell、stdin 关闭、超时杀进程、非零退出带 stderr；成功按 url / markdown / path 写剪贴板；工具条「上传」按钮 + 成功/失败 toast | core `upload.rs` 3 条 + desktop `upload.rs` 4 条（真实 spawn 临时 sh 脚本：成功 URL、markdown/path、exit 3 + stderr、空 stdout、超时）；UI mock `13-upload-success.png` / `14-upload-failure.png` |
| OCR 结果面板 | 覆盖层 ⌘O → `snip_ocr` → `OcrPanel.svelte`（文本块列表、全选复制、单块复制、贴图结果、返回标注、Esc 关闭）；隐私候选先按块级框琥珀虚线标出 → 「全部马赛克」二次确认 → 块级 mosaic 标注（可 ⌘Z 撤销）；像素框按选区原点 + scale 换算 | UI 单测 `ocr.test.ts` 3 条；mock 用真实 `--cli ocr --privacy` 输出（8 块 / 4 候选，sample.png 2800×1520）；`01`–`05` 截图：beforeHash 1598177898:31630 → afterHash 2102555293:36786；候选 UI 4 条、块 8 条、横向溢出 0 |
| 热键真实入口 | `SnipAction::implemented()` 全 true、`pending_note()` 全 None；`perform(Scroll)` / `perform(Ocr)` → `start_mode` 拉起覆盖层并带 `mode=scroll/ocr`；覆盖层框选完成自动开始滚动截图 / 自动跑 OCR（⌘O 无选区 = 整屏）；滚动模式沿用既有 `snip_scroll_capture` | core hotkey 单测已更新；mock 截图 `06`–`09`：OCR 模式拖拽后 `snip_ocr` 被调（rect 2,2,1396,756，带 cropPngBase64）；滚动模式拖拽后 `snip_scroll_capture` 被调（rect 200,150,900,550）并出完成卡片 |

## 2 数据格式（新增，全部在 config_dir 自有文件，不动 settings2 键表）

### `pins.json`（`<config_dir>/yilan/pins.json`，macOS 即 `~/Library/Application Support/yilan/pins.json`）

```json
{
  "version": 1,
  "pins": [
    { "id": 1, "image": "pins/pin-1.png", "x": 80, "y": 80, "w": 1400, "h": 760,
      "scale": 1, "alpha": 1, "rotated": 0, "group": "demo", "click_through": true,
      "source_text": "贴图自检 docs/m11-ocr/sample.png" }
  ],
  "hidden_groups": ["demo"]
}
```

- `image` 只接受相对路径普通段；`..` / 绝对路径被拒绝；图片以当前位图 PNG 保存（旋转 / 镜像 / 灰度 / 反色 / 再标注压平后的结果都在 PNG 里，`rotated` 是 90° 累计次数）。
- 每次 create / 几何变化 / 透明度 / 旋转 / 再标注 / 分组显隐 / 穿透 / 关闭 / 销毁 都写清单；关闭（Esc / ⌘W）与销毁（⇧Esc）都会从清单移除并删除 `pins/pin-<id>.png`。
- 清单解析失败 / 版本不符：报错并原样保留损坏文件，不静默覆盖；缺图记录剔除后回写清单 + 清孤儿。
- ID 恢复：启动先按清单最大 id 占号，新贴图不撞号；恢复线程先暂停逐条写清单，全部建完再落一次完整清单。

### `upload.json`（`<config_dir>/yilan/upload.json`）

```json
{
  "command": "/usr/local/bin/my-upload.sh",
  "args": ["--file", "{path}", "--name", "{filename}"],
  "format": "url",
  "timeoutMs": 30000
}
```

- `command` 是可执行文件路径（不经 shell；带空格路径整串）；`args` 支持 `{path}`（图片绝对路径）、`{filename}`、`{stem}`；没有任何 `{path}` 时自动追加图片路径为最后一个参数。
- `format`：`url`（默认，stdout 第一个非空行）、`markdown`（`![filename](url)`）、`path`（本地路径，不跑脚本）；JSON 允许未知字段报错、空 command 报错；timeoutMs 钳到 100–300000。
- 失败文案：启动失败（程序名 + OS 错）、超时（带 ms）、非零退出（退出码 + stderr 前 400 字）、stdout 无 URL。已用真实临时 sh 脚本做单测；不接任何云服务。

### 覆盖层 URL 新参数

- `mode=scroll|ocr`：全局热键 `SnipAction::Scroll/Ocr` → `SnipState::begin_with_mode` → `overlay::present(..., mode)`。覆盖层在该模式下框选完成后自动开始（滚动截图 / OCR）。
- `pinEdit=<id>`：贴图再标注窗（Tauri 窗口，复用 `Overlay.svelte`）；底图走 `snip_pin_edit(action=backdrop)`，提交走 `action=commit`。

### 命令面（只在 `lib.rs` 加 4 条新命令；旧命令扩展可选参数保持兼容）

| 命令 | 说明 |
|---|---|
| `snip_ocr`（新） | session / display / rect / annotations / cropPngBase64 → `{width,height,text,blocks,candidates}` |
| `snip_pin_from_selection`（新） | OCR「贴图结果」：选区压平后按原位 `pin_create`，返回 id |
| `snip_pin_edit`（新） | 贴图再标注：`backdrop`（data URL + 像素/点比例）/ `commit`（pngBase64 写回）/ `cancel` |
| `snip_upload`（新） | path 或覆盖层选区（session/display/rect/annotations/cropPngBase64）+ format → `{url,copied,format,path}` |
| `snip_begin` / `snip_capture_begin`（扩展） | 加 `mode?: string` |
| `snip_pin_create`（扩展） | 加 `pngBase64?: string`、`group?: string` |
| `snip_pin_action`（扩展） | 加 `group?: string`；action 增 `edit` / `clickThrough` / `normal` / `groupHide` / `groupShow` / `groupToggle` / `groupClose` |
| `snip_pin_list`（扩展） | DTO 增 `group` / `clickThrough` / `rotated` / `hidden` |

## 3 关键实现位置

- core：`snip/pin_store.rs`（PinManifest/PinRecord 往返、sanitize、registry↔manifest）；`snip/pin.rs`（group / hidden_groups / click_through / close_group / release_click_through / take_closed）；`snip/pin_keys.rs`（空格→Edit）；`snip/upload.rs`（UploadConfig、resolve 模板、link_for）；`snip/hotkey.rs`（implemented/pending_note）。
- desktop：`snip/pin_store.rs`（config_dir 文件读写、原子替换、缺图清理、孤儿清理、load_restorable）；`snip/pin_window.rs`（持久化钩子、分组、穿透、编辑；变换改为按 current 累积 + rotated 计数）；`snip/overlay.rs`（mode 参数、`present_pin_edit`、close_all 恢复编辑态贴图）；`snip/pin_commands.rs`；`snip/upload.rs`（run_script / deliver / deliver_with）；`snip/commands.rs`（snip_ocr / snip_pin_from_selection / snip_upload / flatten_region）；`snip/hotkey.rs`（start_mode、restore_pin 先 unlock）；`snip/mod.rs`（SnipMode、begin_with_mode、启动恢复线程、pin_* 桥接、selftest 动作扩展）。
- UI：`ocr.ts`（OcrResult 类型、pixelRectToLocal、privacyMosaicAnnotations、maskSecret、formatConfidence）；`OcrPanel.svelte`；`Overlay.svelte`（⌘O、OCR 状态/面板、隐私候选框、自动模式、贴图再标注 pinEdit）；`keys.ts`（⌘O → ocr）；`Toolbar.svelte`（长截图 / 识别 / 上传；pinEdit 隐藏会话级按钮）；`render.ts`（隐私候选琥珀虚线框）；`overlay.css`（toast z-index/底部、pin-edit-chip、滚动卡片高度估算 154pt）。
- `ui/src/App.svelte` 未改：Overlay 自己读 URL 的 `mode` / `pinEdit`（保持 write scope）。

## 4 验收门禁（2026-12-16 23:39，全仓，含其他并行 agent 的改动）

| 命令 | exit | 结果 |
|---|---|---|
| `cargo ck` | 0 | 通过（仅 yilan-token 测试文件 1 条 dead_code 警告，非本 scope） |
| `cargo t` | 0 | 18 个二进制 **987 passed / 0 failed / 4 ignored**（`/tmp/m11-pin-test.log`） |
| `cd ui && pnpm check` | 0 | 0 errors / 0 warnings |
| `cd ui && pnpm test` | 0 | **76 passed / 0 failed**（含新增 `ocr.test.ts` 3 条；`/tmp/m11-pin-ui-test.log`） |
| `rustfmt --edition 2021`（我改的 16 个 Rust 文件） | 0 | 已格式化 |

新增单测（16 条 Rust + 3 条 UI）：core `pin_store` 4（JSON 全字段往返 / 清单→registry 重启恢复 / sanitize 丢坏重复缺图 / 损坏与版本拒绝）；core `pin` 2（组显隐+关闭只影响成员 / 穿透切换+全部找回）；core `upload` 3（配置与默认值/非法拒绝、模板替换+自动追加路径、链接格式与空输出）；desktop `pin_store` 3（清单+图片往返与路径越界、缺图丢弃+孤儿清理、损坏清单不覆盖）；desktop `upload` 4（真实脚本成功/URL、markdown+path、exit 3+stderr、空 stdout+超时）；UI `ocr` 3（像素→本地点、候选块级马赛克去重+z、脱敏/类别/置信度）。

## 5 离屏验证（不抢焦点：headless Chrome + 独立 Vite 端口 1434 + CDP 9334）

环境：headless Chrome 158（独立 `--user-data-dir=/tmp/m11-pin-chrome`，`--remote-debugging-port=9334`），Vite `127.0.0.1:1434`（`--bypass-lock`，未复用/未停别人 1432 的进程），视口 1400×760。`/index.html?overlay=...&display=1&scale=2`，`window.__TAURI_INTERNALS__.invoke` 由注入脚本 mock；OCR 结果用真机 `--cli ocr --privacy` 的 sample.png 输出（8 blocks / 4 candidates，2800×1520），底图也是该 sample.png。脚本：`evidence/mock-shots.mjs`（可复跑；fixtures 在 `evidence/fixtures/`）。

| 场景 | 截图 | 实测 DOM / invoke 结果 |
|---|---|---|
| 覆盖层 ⌘O（无选区 = 整屏）→ OCR 面板 | `evidence/01-ocr-panel.png` | 面板 x=1044,y=16,w=340,h=674；blocks 8 行（8 个复制按钮）；候选 4（手机号/邮箱/身份证/银行卡）；面板按钮：全选复制 / 贴图结果 / 返回标注 / 全部马赛克（4）；toolbar 隐藏；document 水平溢出 0 |
| 全选复制 / 单块复制 | `evidence/02-ocr-copied.png` | `snip_overlay_copy_text` 2 次：全文 94 字；单块 17 字（与样例 text 长度一致，真实写盘由 Rust write_text） |
| 隐私候选标框 → 全部马赛克 → 二次确认 | `evidence/03-ocr-privacy-confirm.png` | 确认文案「确认对 4 个候选块应用马赛克？确认应用取消」；候选框为 4 个块级像素框映射到本地点 |
| 确认应用 → 块级马赛克 | `evidence/04-ocr-privacy-applied.png` | toast「已应用 4 块马赛克（块级框 · ⌘Z 可撤销）」；状态「已应用马赛克 · 可撤销」；canvas dataURL 变化 1598177898:31630 → 2102555293:36786（4 个候选块可见马赛克；干扰行未变） |
| 返回标注 | `evidence/05-ocr-return-to-annotation.png` | 面板消失、toolbar 回来、toast「已返回标注 · 选工具或拖拽继续编辑」 |
| `mode=ocr` 热键入口：提示 → 框选自动 OCR | `evidence/06-ocr-mode-hint.png`、`07-ocr-mode-auto-panel.png` | 提示「识别文字 · 框选后自动识别 · ⌘O 识别整屏」；拖拽后 `snip_ocr` 被调（rect 2,2,1396,756；带 cropPngBase64） |
| `mode=scroll` 热键入口：提示 → 框选自动长截图 | `evidence/08-scroll-mode-hint.png`、`09-scroll-mode-card.png` | 提示「滚动截图 · 框选后自动开始 · Esc 取消」；拖拽后 `snip_scroll_capture` 被调（rect 200,150,900,550）；完成卡片「长截图完成 · 已拼接 3 段 · 高度 2280 px」完整可见（卡片高度估算修到 154pt 不再被底边裁） |
| 贴图再标注：打开 → 画矩形 → 完成 | `evidence/10-pin-edit-mode.png`、`11-pin-edit-annotated.png`、`12-pin-edit-after-commit.png` | `pinEdit=7` 走 `snip_pin_edit(action=backdrop)`；chip「贴图再标注 · 完成写回贴图」；toolbar 无滚动/识别/上传入口；点矩形工具 + 拖拽在贴图上画红框；点完成 → mock 收到 `snip_pin_edit{action:commit}` 并调用 `plugin:window\|close` |
| 上传成功 / 失败 | `evidence/13-upload-success.png`、`14-upload-failure.png` | 成功 toast「上传成功（url）· 已复制：https://share.example/abc.png」，两次 `snip_upload` 都带选区 rect 200,150,900,550 + cropPngBase64；失败 toast「上传失败：Error: 上传脚本失败（退出码 3）：boom: token rejected」 |

机器可读数据：`evidence/report.json`（DOM 度量、canvas hash、mock 调用参数）。截图逐张目视：面板 340px 宽不折行溢出；候选标签/块文本不重叠；toast 移到底部后不再压工具条（13）；滚动卡片完整（09）；贴图编辑 chip 移到左下后可见（10）。

## 6 隔离 HOME 真机（`HOME=/tmp/m11-pin-home`，只启动/停止自己的 PID）

debug 二进制：`target/debug/yilan-desktop`（cargo build exit 0）。每一轮用 `HOME=... ./target/debug/yilan-desktop &` 取 `$!`，sleep 后 `kill $!`；未碰 `/Applications/一览.app`、未用 pkill。

| 轮次 | 环境变量 / 动作 | 结果（证据文件） |
|---|---|---|
| A 创建+设穿透+分组 | `YILAN_PIN_SELFTEST="docs/m11-ocr/sample.png,docs/m11-pin/evidence/10-pin-edit-mode.png"`，`YILAN_PIN_SELFTEST_GROUP=demo`，`YILAN_PIN_SELFTEST_ACTIONS=clickThrough` | 建 id=1（1400×760）/ id=2（700×380），`group=Some("demo")`；clickThrough 两张 → registry `[1,2]`；清单：2 条 pins + click_through=true + group=demo + pins/pin-1.png、pin-2.png（`evidence/pin-runA.log`） |
| B 重启恢复（分组隐藏态） | 先把清单 `hidden_groups=["demo"]` 模拟上次隐藏，再以同一 HOME 重启 | 日志「贴图重启恢复 2 张 / 启动恢复贴图 2 张」，两张窗口 `visible=false … clickThrough=true group=Some("demo") hidden=true`；id / frame / 状态全部保留（`evidence/pin-runB.log`） |
| C ⌃⇧V 热键语义找回穿透 | `YILAN_PIN_SELFTEST="" YILAN_PIN_SELFTEST_ACTIONS=unlock`（先恢复，再走 `SnipState::pin_unlock_click_through`） | 日志「贴图热键找回 2 张鼠标穿透贴图为普通态 / 贴图自检 unlock 找回 2 张穿透贴图」；事后清单 click_through=[false,false]（`evidence/pin-runC.log`） |
| D 删除清理 | `YILAN_PIN_SELFTEST_ACTIONS=destroyFirst` | 恢复后销毁 id=1；清单只剩 id=2，`pins/` 只剩 pin-2.png（`evidence/pin-runD.log`） |

**过程副作用披露**：A 轮两张自检贴图在用户桌面可见约 4 秒（screenSaver 层级；A 末尾已 clickThrough）；B/C/D 通过 hidden_groups 隐藏恢复，没有可见窗口；未抢焦点/未激活应用/未改真实 HOME 设置与数据库/未动真实剪贴板。没有退出或触碰用户正在运行的任何应用。

## 7 未验证 / 已知限制（不包装成通过）

1. **物理热键按键**（⌃⇧O / ⌃⇧L / ⌃⇧V）未真实按：验证到 core Plan/implemented 全 true + `perform` 接线代码 + 覆盖层 URL `mode=` 的 mock 自动流程；真实全局键注册的 occupied 取决于用户实例（隔离 HOME 日志 show ⌃⇧P 等注册结果）。
2. **原生 NSPanel 的真实鼠标行为**：右键切换（`rightMouseDown`）、`setIgnoresMouseEvents(true)` 后点击是否真的落到下层窗口、穿透后真实按 ⌃⇧V 找回，未在真机鼠标上验证；验证了同一 Rust 路径（`pin_set_click_through` / `pin_unlock_click_through`）的 registry + manifest 状态（A/C 轮）与 core 单测。
3. **贴图内再标注真机链路**：空格 → `open_edit` → `present_pin_edit`（Tauri 窗口）未在真机打开过（会抢焦点，按纪律跳过）；只验证了前端 `pinEdit` mock 路径（10–12 截图）与 Rust 命令编译。`PinEntry` 被隐藏/恢复与真正写回贴图位图（apply_edit）未端到端跑。
4. **贴图再标注窗尺寸限制**：窗口与贴图等大（逻辑点）；非常小的贴图（宽度 < 工具条约 600pt）下工具条可能超出窗口被裁，本轮未处理/未验证。工具条为覆盖层既有布局，不属本轮 UI 重排。
5. **分组管理 UI**：分组能力只到 core/持久化/命令面（`snip_pin_create group`、`snip_pin_action group*`）与自检；没有用户可见的建组/分组操作入口（待 M14.3 贴图管理）。
6. **`snip_ocr` 真实覆盖层端到端**：真实 Vision 引擎 + 真实会话/剪贴板/贴图未在本轮跑；引擎本身在 `docs/m11-ocr/ocr-proof.md` 已 CLI 验证；本轮 UI mock 用的是该真机 CLI 的 8 块 / 4 候选真实输出。「贴图结果」「全选复制 / 单块复制」只验证到 invoke 参数与 mock 返回值，真实写剪贴板未做（未动系统剪贴板）。
7. **上传**：单测真实执行临时 sh 脚本（spawn / stdout / stderr / 退出码 / 超时 / 不进 shell）；未接真实 HTTP 服务；真实剪贴板写入走 mock。真实 `upload.json` 缺失 / JSON 损坏时的 toast 只用代码路径审查，未逐条真机点。
8. **多屏 / 混合缩放**：mock 为单屏 1400×760 scale=2；多屏负坐标、不同 display scale 下的贴图恢复、OCR 坐标与 `snip_pin_from_selection` 落点未真机验证（部分 core 几何单测既有覆盖）。
9. **⌘O 结果面板中的键盘复制选择**（面板打开时 ⌘C 手动选文本）未做专属处理；面板只响应 Esc 关闭，其余键不穿透画布。

## 8 给设置页 / lead 的交接

- `SnipAction::implemented()` 现恒为 true、`pending_note()` 恒为 None。已核对：`ui/src/lib/settings/pages/CapturePage.svelte` 当前 85–87 行已按后端 `note / implemented` 渲染，41–42 行附近旧的静态「随 M11.3/M11.1 落地」文案已由 m14-menu 删除（本 agent 未改该文件）。若还有其他位置写死占位文案，建议改为：`滚动截图热键已注册；按下后拉起覆盖层，框选后自动开始滚动截图`、`识别文字热键已注册；按下后拉起覆盖层，框选后自动识别（⌘O 可识别整屏）`。
- `docs/20`/`docs/21` 的 M11.6 / 11.7 / OCR UI 状态由 lead 统一更新（本 agent 未改，避免与其他 agent 冲突）。

## 9 证据文件清单

- 截图 14 张：`evidence/01`–`14-*.png`；机器数据 `evidence/report.json`；脚本 `evidence/mock-shots.mjs` + `evidence/fixtures/{ocr-blocks.json,ocr-privacy.json}`。
- 隔离运行日志摘录：`evidence/pin-run{A,B,C,D}.log`。
- 门禁日志：`/tmp/m11-pin-ck.log`、`/tmp/m11-pin-test.log`、`/tmp/m11-pin-ui-check.log`、`/tmp/m11-pin-ui-test.log`（临时目录，结论见 §4）。
