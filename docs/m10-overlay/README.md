# M10 截图覆盖层交互补齐（10.1 / 10.2 / 10.3）

> 实现子 agent：m10-overlay · 真机 macOS 27.2.1（1512×982 @2x，单屏）· 验收日期 2026-12-16
> 契约：[20-对标差距与新里程碑](../20-对标差距与新里程碑.md) M10 表；M6 契约/验收沿用 [14](../14-M6契约.md) / [17](../17-M6验收.md)

## 交付内容

| 任务 | 落地 | 证据 |
|---|---|---|
| 10.1 窗口点选 | 覆盖层启动载荷带窗口候选（core 过滤/裁屏/局部坐标）；悬停描边 + 尺寸标签；单击选中窗口 frame；Tab 前后序循环；Dock 96pt 贴边带 | `01-window-hover-1/2/3.png`（Chrome / DeepSeek / Dock 三个不同目标） |
| 10.2 全屏 / ⌘A / 延时 | `⌘A` 全选整屏；`⌘F` 立即全屏提交；`snip_capture_begin { delayMs }` 走倒计时 HUD，到点收 HUD（阻塞等待窗口消失 +100ms）再抓屏 | `02-select-all.png`、`03-countdown.png`；落盘 `Snipaste_2026-12-16_22-00-02.png` 3024×1964 |
| 10.3 放大镜 / 取色 | 120pt / 8× / 15pt 采样区，贴边翻转、坐标 + `#RRGGBB`（Shift 切 `rgb()`）、从已抓底图采样；工具条第 11 个工具取色，写入剪贴板并设为标注默认色 | `04-magnifier.png`、`05-color-pick.png`；`pbpaste` = `#BF5AF2` |

## 关键实现

- **纯逻辑下沉 core**：`yilan-core::snip::window_hit` 新增 `clip_to_display` / `display_candidates` / `pick_local` / `cycle`；`yilan-core::snip::magnifier` 新增采样区规划、RGBA 逐像素采样、hex/rgb 格式化。UI 只保留同名镜像纯函数（`magnifier.ts` / `windows.ts`）并有 node 单测。
- **窗口候选下发**：`snip_overlay_backdrop` 返回值从 data URL 扩为 `{ image, windows }`（未新增命令）；`own_pid` 排除自家覆盖层，顺序保持 CGWindowList 顶到底。
- **延时截图**：倒计时 HUD 是独立标签前缀的透明窗口（`focused:false` + `ignore_cursor_events(true)`，不抢焦点、不拦操作）；到点 `close_all_blocking` 等窗口真正消失再抓屏，HUD 不会进底图。
- **取色剪贴板**：覆盖层 webview 实测非 key（菜单栏仍是前台 App），`navigator.clipboard` 与 `execCommand('copy')` 都失败；改为后端 `snip_overlay_copy_text`（复用 `ClipboardPort::write_text`），复制后覆盖层保持打开，可连续取色。
- **overlay.css 全局污染修复**：overlay.css 是全局样式表，原 `.stage` 把 Token 页二级分段拉到主 tabs 行、`.overlay` 命中账单弹窗。现全部规则收进 `.snip-overlay` 根作用域；**16 条规则 / 16 条已作用域化，0 条未作用域**。

## 验收命令与结果

| 命令 | exit | 结果 |
|---|---|---|
| `cargo ck` | 0 | 类型检查通过 |
| `cargo t -p yilan-core` | 0 | 501 passed / 0 failed（core 单测） |
| `cargo t` | 0 | 800 passed / 0 failed（全仓） |
| `pnpm --dir ui check` | 0 | svelte-check 0 errors / 0 warnings |
| `cd ui && pnpm test` | 0 | 20 passed / 0 failed（geometry 9 + magnifier 6 + windows 5） |

新增 core 单测 **13 条**：window_hit +5、magnifier +7、key_command +1。

## 取色精度对照（1px 棋盘格 + 屏幕已知色块）

1. core 单测 `sample_one_pixel_checkerboard`：4×4 1px 红/蓝棋盘格逐像素断言，共 16 点全等；越界点返回 `None`。
2. 真机：Chrome 应用窗口打开已知色块图（#12B34C / #E8453C / #0A84FF / #FFD60A / #BF5AF2 / #30D158），独立 `screencapture -x` 取参考帧，core 从会话底图按 6 个块内点采样，再与 PIL 读参考帧逐像素比对：

```
$ YILAN_SNIP_AUTOSTART=4000 YILAN_SNIP_SAMPLE_SELFTEST='160,250;450,250;760,250;160,550;450,550;760,550' ./target/debug/yilan-desktop
yilan: 取色自检 点1 (160, 250) = #52B058 / rgb(82, 176, 88)
yilan: 取色自检 点2 (450, 250) = #D65245 / rgb(214, 82, 69)
yilan: 取色自检 点3 (760, 250) = #3B82F7 / rgb(59, 130, 247)
yilan: 取色自检 点4 (160, 550) = #F8D84A / rgb(248, 216, 74)
yilan: 取色自检 点5 (450, 550) = #B260EA / rgb(178, 96, 234)
yilan: 取色自检 点6 (760, 550) = #68CE67 / rgb(104, 206, 103)

$ python3 compare.py   # 独立 screencapture + PIL 读同坐标
(160,250) -> pixel (320,500) ref=#52B058 core=#52B058 match=True
... 6/6 ALL_MATCH True
```

> 色值口径：core 采样的是 screencapture PNG 原始字节（Display P3）；UI 放大镜经 WebKit 色彩管理转回 sRGB，`04-magnifier.png` 读到的是设计色 `#12B34C`。两者不是同一色彩空间，不互相换算；像素落点已用 raw 字节 6/6 对齐证明。

## 取色剪贴板实测

```
$ pbpaste
#BF5AF2
```

`05-color-pick.png` 同时可见：toast「已取色 #BF5AF2 · 已复制（backend.write_text）」、工具条末尾出现取色 swatch、以取色为默认色画出的紫色矩形；覆盖层保持打开。

## 样式污染修复验证

| 截图 | 内容 |
|---|---|
| `08-panel-token.png` | Token 页主 tabs = 网络 / 剪贴板 / 额度 / Token / 系统；二级「总览 / 分布」回到页内原位 |
| `09-panel-clipboard.png` | 剪贴板页正常，未被 overlay 规则影响 |

仍在多个组件出现的同名 class（现均被 `.snip-overlay` 根作用域隔离，不再生效）：`overlay`（CredentialDialog）、`stage`（TokenPage）、`hint`（8 个组件）、`error`（4 个组件）。`dim` / `text-input` / `tool-chip` / `autotest-badge` / `countdown-*` / `pick-toast` 无外部同名。

## 回归

| 截图 | 内容 |
|---|---|
| `06-regression-annotations.png` | 6 条标注（矩形/椭圆/箭头/高亮/文字/马赛克）+ 工具条 11 工具 |
| `07-regression-undo.png` | ⌘Z 后 5 条（badge 6 → 5） |
| `10-regression-pin.png` | 贴图窗自检（YILAN_PIN_SELFTEST，原生 NSPanel 正常上屏） |

## 未验证

1. 多屏 / 副屏：本机单屏，`display_candidates` 的负坐标与裁剪只有单测（`clip_to_display_handles_negative_secondary_screen`），未在多屏真机点选。
2. 真实鼠标/Tab/⌘A/⌘F 只验到页面内合成事件（与 M6 相同口径）；Esc 之外的真实键盘输入与窗口 key 状态未逐项验（覆盖层窗口实测非 key，不影响鼠标交互，也解释了剪贴板改走后端）。
3. 延时截图只验了 HUD 上屏与结束后进覆盖层；未逐项验用户在倒计时内打开的系统菜单是否被完整截入（HUD 已 confirm 不挡操作、不抢焦点）。
4. 取色的 webview 兜底路径（navigator.clipboard / execCommand）实测失败，仅后端路径通过；Web 兜底代码保留但未验证成功场景。
5. Dock 命中只验了 96pt 贴边带整条带子（`03` 号 hover 截图 3024×192）；未逐个图标命中（需 Accessibility API，M6 起即不做）。
