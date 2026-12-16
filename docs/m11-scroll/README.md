# M11.3 滚动截图（长截图） + M11.4 标注补 3 项（裁剪 / 聚光灯 / 水印）

> 实现子 agent：m11-scroll · 真机 macOS 27.2.1（1512×982 @2x，单屏）· 2026-12-16
> 契约：[20-对标差距与新里程碑](../20-对标差距与新里程碑.md) M11.3 / M11.4。
> 范围：`crates/yilan-core/src/snip/**`、`crates/yilan-platform/src/snip/**`、
> `apps/yilan-desktop/src/snip/**`（不含 hotkey.rs）、`ui/src/lib/snip/**`、`docs/m11-scroll/**`。

## 交付内容

| 任务 | 落地 | 证据 |
|---|---|---|
| 11.3 滚动截图 · 纯逻辑 | `yilan-core::snip::scroll`：行指纹、候选偏移匹配（±1–2px + 底边噪声容错）、去重追加、停止判定、段数 / 高度护栏 | core 单测 13 条（含合成纹理乱序偏移复原 sha256 一致） |
| 11.3 滚动截图 · 滚动注入 | `yilan-platform::snip::scroll`：CGEvent 滚轮三相位（location + began/changed/ended + `.cghidEventTap`），纯函数 `wheel_steps` 可单测 | platform 单测 3 条；真机 1 次滚动实测滚动 560pt |
| 11.3 滚动截图 · 编排 / IPC | `snip/scroll.rs`（逐段抓取→拼接→落盘+剪贴板）；命令 `snip_scroll_capture` / `snip_scroll_stop`；覆盖层「长截图」按钮，抓取期清空内容（窗口保留、后端开鼠标穿透），完成后出「已拼接 N 段 / 高度 H px」卡片 | `evidence/real-*`、`verify.log` |
| 11.4 裁剪 | 工具条新增「裁剪」（键 `x`）：拖边框 / 拖动选区改输出选区，标注保持屏幕坐标、合成时按新选区原点平移；撤销栈快照改为 `{annotations, selection}` | `samples/03-crop-before.png` / `03-crop-after.png`；`history.test.ts` |
| 11.4 聚光灯 | 新图元 `Spotlight`：选区内保留、外侧压暗（0.55）+ 羽化三档（关 / 16 / 40pt）；core 纯函数 `spotlight_alpha` 决定覆盖率，平台光栅化与 UI Canvas 同口径 | `samples/01-spotlight.png`、`01b-spotlight-hard.png`；`annotations` / `compose` 单测 |
| 11.4 水印 | 新图元 `Watermark`：文字 + 透明度三档（15/30/50%）+ 九宫格位置；core `watermark_origin` / `WatermarkAnchor` 与 UI `watermarkOrigin` 同算法 | `samples/02-watermark.png`；core / platform / UI 单测 |
| 撤销重做 | 三项都进撤销栈：聚光灯 / 水印走「新增标注前压栈」，裁剪走「改选区前压栈」；`history.ts` 纯逻辑 + 单测 | `ui/src/lib/snip/history.test.ts` 3 条 |

## 关键实现

- **滚动拼接口径**（`crates/yilan-core/src/snip/scroll.rs`）：相邻帧在候选偏移 `1..=prev高度−MIN_OVERLAP_ROWS(24)` 上逐行比对行指纹（FNV 变体 u64），
  取「重叠区匹配比例最高」的候选，比例差在 2% 内时取离期望滚动量（选区高 × 0.8 × scale）最近的偏移；
  接受阈值 `MATCH_RATIO = 0.9`（容忍选区底边被 Dock / 悬浮条盖住几行）。命中后只追加 `next[overlap..]`，重叠行天然去重。
  - 停止原因码与文案分开：`no_scroll`「页面没有滚动（这块区域不能滚，已输出首屏）」、
    `no_change`「连续 3 帧无变化，已停止」、`jump`「检测到跳变，已截断」、`too_small`「滚过头、重叠不足，已截断」、
    `full`「已达段数上限（40 段），已停止」、`cancelled`「已按 Esc 停止，保留前 N 段」。
  - 首段方向兜底：首帧滚动后内容未变时翻转方向重试一次（系统自然滚动反向时仍能滚）。
  - 护栏：`MAX_SEGMENTS = 40`、`MAX_HEIGHT = 32768`、`MAX_WIDTH = 16384`；宽度不一致直接按跳变处理。
- **滚动注入**（`crates/yilan-platform/src/snip/scroll.rs`）：`CGEventCreateScrollWheelEvent2`（像素单位）→ `CGEventSetLocation`（选区中心，全局 CG 点）→
  `ScrollWheelEventScrollPhase` 依次 1/2/4（began/changed/ended）→ `CGEventPost(0 /* kCGHIDEventTap */)`；相位间隔 12ms。
  方向：`points > 0` = 看更靠后的内容（内部取负）；`inverted` 供自然滚动反向时翻转。
- **抓取期透明**：覆盖层把 `scroll.phase = "running"` 时 Canvas 清空、底图/提示条/工具条/放大镜/取色 toast 全部隐藏（窗口保留以响应 Esc），
  后端 `overlay::set_click_through(true)` 让滚轮落到下面的真实窗口，结束时 RAII 恢复；等待 160ms 让透明化上屏后再抓首帧。
  日志首行记录「滚动目标 = 命中窗口 owner · title · 选区 · 段距」；注意：本机实测抓取期间**覆盖层不能抢焦点**，否则滚轮会打到覆盖层自己（见证据）。
- **出口复用**：拼接结果为 RGBA 位图 → `Bitmap::from_rgba` → `export::publish_png`（1MB 预算选档复制剪贴板 + `Snipaste_` 命名落盘），未新开落盘路径。
- **标注数据模型**（`annotation.rs`）：`AnnotationKind::ALL` 10 → 12（`Spotlight` / `Watermark`）；`Style` 增 `feather`（默认 24）/`opacity`（默认 0.32）；
  `Annotation` 增 `anchor: WatermarkAnchor`（九宫格，默认右下）；`AnnotationKind::from_slug` 稳定标识 `spotlight` / `watermark`，IPC DTO `StyleDto` / `AnnotationDto` 同步。
- **渲染**：core `DrawCmd::Spotlight / Watermark` → platform `raster.rs` 烧入（聚光灯整幅逐像素压暗，远离选区整行快速路径；水印复用 5×7 点阵度量 + 九宫格）；
  UI `annotations.ts` 用离屏 canvas（暗色层 + `destination-out` + blur 擦出选区）实现同视觉预览，`flattenSelection` 输出仍走 Canvas 所见即所得。
- **裁剪语义**：不进 Rust 标注（语义是「改输出选区」）；`use` 覆盖层快照 `{annotations, selection}`，裁剪时拖手柄 / 拖动选区前压栈；
  `flattenSelection` / core `compose` 都按「选区原点 → 减原点再乘 scale」计算，标注坐标不变即自动同步平移，裁剪后输出像素 = 新选区。

## 验收命令与结果

| 命令 | exit | 结果 |
|---|---|---|
| `cargo ck` | 0 | 类型检查通过 |
| `cargo t` | 0 | 全绿；core 549 passed / 0 failed、platform 81 + 49 passed / 0 failed、desktop/integration 全 0 failed（含本次新增测试） |
| `cd ui && pnpm check` | 0 | svelte-check 0 errors / 0 warnings |
| `cd ui && pnpm test` | 0 | 46 passed / 0 failed（新增 history 3 条） |

本次新增测试：core `snip::scroll` 13 条（合成纹理不规则偏移复原 hash 一致、去重、no_change/jump/too_small/full、
均匀色优先期望偏移、1–2px 抖动、底边噪声 10 行仍能匹配、段数护栏、行指纹灵敏度、Frame 校验），
core `render` 4 条（聚光灯覆盖率 / 羽化 / 画布局裁剪、水印指令与九宫格原点），
platform `compose` 3 条（聚光灯区内外像素、羽化梯度、水印右下角走字与半透明），platform `scroll` 3 条（相位步进、方向夹边、错误码），UI `history` 3 条（快照深拷贝、三项撤销重做、栈上限）。

## 滚动截图真机证据（已采集）

**环境**：Chrome 新窗口 `200,100,1200,960`，打开本目录 `long-page.html`（30 段色带 × 100px = 3000px，色相 0..348 各不同）；
选区 `x=220,y=200,w=920,h=700`（全局点），段距 `700 × 0.8 = 560pt`，缩放 2x。
启动：`YILAN_SCROLL_SELFTEST="2200,220,200,920,700" YILAN_SCROLL_SELFTEST_DUMP=... ./target/debug/yilan-desktop`（自检逃生口走与覆盖层相同的 `snip::scroll::capture` 抓取 / 注入 / 拼接 / 落盘链路，不经过 UI 点击）。

**真机结果（旧严格逐行匹配版本）**：

```
yilan: 滚动自检完成 段数 1 尺寸 1840x1400 高度 700pt 原因 jump 文案 检测到跳变，已截断
yilan: 滚动自检日志 滚动目标：Google Chrome · 一览 · 滚动截图长页（30 段色带） · 选区 920x700pt · 段距 560pt
```

- 注入生效：真抓到第 2 帧（`segment-01.png`），内容整体上移 **1120px = 560pt**（与段距完全一致）；
- 判成 jump 的根因：选区下边界 y=900pt 落在 Dock 悬浮层上，每帧底部 10 行被 Dock 盖住，逐行全等匹配失败；
- 修正：匹配改为「重叠区匹配比例 ≥ 0.9 + 期望偏移择优」（`MATCH_RATIO`），并保留严格跳变判定（匹配行数不足且对不上才判 jump）；
  另加单测 `noisy_bottom_rows_do_not_break_overlap` 锁住该场景。

**离线回放真实段（新匹配器，`evidence/replay.log`）**：

```
segment-01.png -> Appended { delta: 1120, overlap: 280 }
  delta=1120 overlap=280 height=2520
segments=2 size=1840x2520
```

**特征行坐标核对（`evidence/verify.log`，exit 0 / PASS）**：

- 成品 `1840×2520`，sha256 `355aa23f…a1095`；
- 段 0 在成品 `y=0` 整段逐字节一致；段 1 在成品 `y=1120`，前段结束 `y=1400`，重叠 `280px`，新增 `1120px` 逐字节一致；最后一段结束 `2520` = 成品高度；
- 色带特征行：13 段（BAND 00 局部 174px → BAND 01..11 各 200px → BAND 12 局部 146px），相邻色带色相递增连续（间距 4.5°–13.6°；P3 截屏色彩管理使色相间距偏离 12°，像素色相表见 verify.log）；内部色带高度全部 200px = 100px × 2x，无重复行、无错位；
- 另附独立算法对照：`verify_scroll.py` 用 PIL 直接读 PNG 行字节 + 色相，不复用被测 Rust 代码。

**新增标注 3 项样张（`samples/`，由真实 core 指令 + platform 光栅化离线合成，生成器 `evidence/sample_generator.rs`）**：

| 文件 | 内容 |
|---|---|
| `00-base-canvas.png` | 960×560 渐变网格底图 |
| `01-spotlight.png` | 聚光灯（羽化 24pt）：选区内保持原色、外侧压暗、边缘软过渡 |
| `01b-spotlight-hard.png` | 聚光灯硬边（羽化 0）对照 |
| `02-watermark.png` | 水印：右下 `Yilan` 50% + 左上 `YILAN.CN` 25% |
| `03-crop-before.png` / `03-crop-after.png` | 裁剪前（960×560）与裁剪后（420×330）：同一组矩形 / 箭头 / 文字标注，按新选区原点平移并自然裁掉出界部分 |

> 样张走的是**合成烧入**路径（core `render::plan` → platform `compose`），不是覆盖层 Canvas 截图；UI 预览直接由 `annotations.ts` 用同参数绘制，见下方未验证第 1 条。

## 覆盖层原有能力回归

未重新截屏（纪律：不再抢焦点 / 合成全局输入）；复用 M10 验收截图并核对代码路径：

| 能力 | 复用证据 | 代码改动 |
|---|---|---|
| 10 标注 + 撤销 / 重做 | `docs/m10-overlay/06-regression-annotations.png`、`07-regression-undo.png` | `TOOLS` 仅在末尾追加 spotlight / watermark / crop 三项，原 11 项图标、键位 `r o a l f t n m b h c` 未改；`demoAnnotations` / `demoScenario` 原场景未改（仅补齐 Style 新字段的默认值） |
| 窗口点选 / 悬停 / Tab | `docs/m10-overlay/01-window-hover-1/2/3.png` | 未改 `windows.ts`、`window_hit.rs`、`cycleToWindow` |
| 放大镜 / 取色 | `docs/m10-overlay/04-magnifier.png`、`05-color-pick.png` | 未改 `magnifier.ts/.rs`、`sampling.ts`；`showMagnifier` 增加 `!scroll` 条件，仅在滚动截图期间隐藏 |
| 全选 / 全屏 / 延时 | `docs/m10-overlay/02-select-all.png`、`03-countdown.png` | 未改 `keys.ts` 的 ⌘A / ⌘F / Esc / Enter 分支（未占用 ⌘S，避免与 core 契约另存 / 快速保存冲突）；未改倒计时链路 |

静态与单测回归：`cargo ck` / `cargo t` / `pnpm check` / `pnpm test` 全绿；UI `geometry.test.ts`、`magnifier.test.ts`、`windows.test.ts` 原 43 条 + 新增 history 3 条 = 46 条全过。

## 未验证（缺什么证据）

1. **覆盖层 UI 真机截图**：未在真机屏幕上截取「长截图」按钮、聚光灯 / 水印 / 裁剪的选项行（羽化开关、水印文字输入、九宫格）以及完成后「已拼接 N 段 / 高度 H px」卡片。
   缺：隔离实例下覆盖层的实际屏幕截图（受「不抢焦点 / 不合成全局输入」纪律限制；已加 `YILAN_SNIP_AUTOTEST=m11` 场景与 `OnScroll` 回调，供后续有界面窗口时直接跑）。
2. **滚动截图端到端多段真机**：只完成并采集了「1 次滚动 = 2 段」的真实抓取；未在真机上跑到页面底部验证 ≥3 段连续拼接、「连续 3 帧无变化，已停止」、页面不可滚时的「页面没有滚动」、Esc 中断保留前 N 段、以及选区不含 Dock 时的成品落盘。
   缺：真实页面上的多步滚动 + 落盘图；本次真机选区的底边与 Dock 重叠（已用单测 + 回放覆盖匹配逻辑）。
3. **撤销 / 重做真机 UI 行为**：三项的撤销重做由 `history.test.ts`（纯逻辑）验证通过；真机 Overlay 的 ⌘Z / ⌘Y 对聚光灯 / 水印 / 裁剪的实际画面变化未截屏验证。
4. **Canvas 预览与合成的一致性**：聚光灯在 UI 侧用 `destination-out + blur` 近似（核心合成是距离线性羽化），两者视觉近似但非逐像素一致；水印 UI 用系统字体（`-apple-system`）而合成端用内置 5×7 点阵（中文画占位框）——与 M6 既有限制一致，未做像素级对比。
5. **多屏 / 副屏 / 自然滚动反向**：滚动注入的 `inverted` 首段翻转重试分支未在真机「自然滚动」关闭的机器上验证；多屏负坐标未验。
6. **滚动截图期间的焦点**：已知覆盖层若保持 key 状态会截走滚轮；编排依赖 `set_click_through(true)` 让事件落到下层窗口，真机只验了自检路径（不带覆盖层窗口），覆盖层在屏时的鼠标穿透未真机验证。

## 复现命令

```bash
# 核心 / 平台单测
cargo test -p yilan-core --lib snip::
cargo test -p yilan-platform --lib snip
# UI
cd ui && pnpm check && pnpm test
# 离线验收（真实抓到的段 → 回放拼接 → 特征行核对）
cd /Users/bsfeng/IdeaProjects/look
python3 docs/m11-scroll/verify_scroll.py \
  --final docs/m11-scroll/evidence/real-replay-stitched.png \
  --segments docs/m11-scroll/evidence
```

> 回放器与样张生成器源码：`evidence/replay_example.rs`、`evidence/sample_generator.rs`（依赖本仓 `yilan-core` / `yilan-platform` 路径，临时 crate 运行）。
> 历史真机落盘截图（`~/Pictures/NetworkMonitor Snips/Snipaste_2026-12-16_22-53-08.png`）为旧匹配器下的 1 段成品，仅作过程记录，不作为通过证据。
