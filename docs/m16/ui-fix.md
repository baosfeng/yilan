# M16 UI 视觉验收修复（M16.1 + M16.2）

- 分支 `m16/ui-fix`（worktree `/Users/bsfeng/IdeaProjects/look-wt-ui-fix`），基线 `ec4dca5`
- 范围：只改 `ui/`，无 Rust / 契约字段变更
- 离屏环境：Vite mock（`ui: pnpm exec vite --port 1494 --strictPort`），agent-browser 独立 session，viewport 780×1000
- 证据：`/Users/bsfeng/IdeaProjects/look-evidence/m16-ui-fix/{before,after}/`（before 为本轮同机同脚本实测，与 QA 报告一致）
- 验收命令（在 `ui/` 执行）：
  - `pnpm --config.verify-deps-before-run=false check` → 0 errors / 0 warnings
  - `pnpm --config.verify-deps-before-run=false test` → 120 pass / 0 fail
  - `pnpm --config.verify-deps-before-run=false build` → exit 0（既有 INEFFECTIVE_DYNAMIC_IMPORT 提示，基线已有）

## 问题 → 修复 → 前后实测

| 项 | 修复（文件） | 改前实测 | 改后实测 |
|---|---|---|---|
| P1-1 OCR 详情被裁 | `ui/src/lib/clipboard/DetailStrip.svelte`：`class:has-ocr` 时详情条 `--detail-h: 170px`；`.ocr-head` sticky + 不透明底 | detailH=102；body clientH=51 / scrollH=116；首屏 OCR 标题/按钮/正文均不在视口；滚到底仅正文可见（head/copy 仍在视口外） | detailH=170；body clientH=119 / scrollH=119（3 行 OCR 免滚）；「图片文字」+「复制文字」+ 正文同屏；listH 707→639，8 条卡片仍全可见；docOverflow=0 |
| P1-1 长 OCR 吸顶 | 同上 sticky | 滚到底 `.ocr-head` 被裁 | 注入 12 行 OCR：body scrollH=257 / clientH=119，滚到底 headTop=bodyTop=815，headVisible/copyVisible=true |
| P1-2 回差无可见标签 | `ui/src/lib/settings/pages/NotificationsPage.svelte`：持续/回差各包 `.alert-unit`（inline-flex nowrap）+ 可见 `.alert-label` | `.alert-ctl` 文本 `90% − 秒 + − % +`；8 条 `anyHuiCha=0` | 文本 `90% 持续 − 秒 + 回差 − % +`；8 条 `anyHuiCha=8`；控件高 50px 不变，第二行两个 unit top 均 910 / 高 22 |
| P1-3 设置页无排序 | `ui/src/lib/settings/pages/ClipboardPage.svelte`：面板卡「默认排序」Select（最近复制/首次复制/复制次数），读写 `settings.clipboard.sortMode` | `hasSortSelect=false`，仅 3 个 select | `hasSortSelect=true`，选项 3 项；选「复制次数」→ localStorage `numberOfCopies`；面板 `#clip-sort` 同步且顺序=01,08,02,05,07,03,04,06；面板改回最近复制后设置页同步、顺序还原 |
| P2-4 hint 单行截断 | `ui/src/lib/settings/Row.svelte`：2 行 clamp（`-webkit-line-clamp:2`，line-height 1.35，`overflow-wrap:anywhere`） | 仅复制时同时保存 680>508；音量 378>294；交换空间 250>199；GPU 温度 257>199；风扇转速 257>199 | 均 scrollWidth==clientWidth（508/294/199/199/199）；clientHeight=scrollHeight=28（2 行）；全页 truncated=[]，docOverflow=0 |
| P2-5 Quick Mode 无提示 | `ui/src/lib/clipboard/ClipboardPage.svelte`：`quickActive` $state 镜像（keydown/keyup/Esc/focus/reset 后同步）+ `[data-testid=quick-mode-hint]` 轻提示 | 激活后 hint=null（选中项 Safari→Terminal 生效） | 激活后 hint=`Quick Mode · 松开修饰键粘贴，Esc 取消` 可见；Esc 后消失；松开 Meta 确认后 (+600ms) 消失 |
| P2-6 mock 真实度 | `ui/src/lib/clipboard/mock.ts`：list 按 settings mock 的 sortMode 排序、search 附 ranges/highlights；`ui/src/lib/mock.ts`：memory 加 swap/pressure_percent | 搜 `invoke` mark=0；排序切换列表不动；系统页交换「—」、压力无 % | `invoke` mark=1；排序按模式重排；系统页「交换 1.61 G / 4.29 G」「正常 34%」，内存详情「1.61 G / 4.29 G」「34%」 |

## 截图索引（look-evidence/m16-ui-fix/）

- `before/11-panel-image-detail-before.png` → `after/11-panel-image-detail-after.png`
- `before/03-settings-capture-before.png` → `after/03-settings-capture-after.png`
- `before/07-settings-notifications-before.png` → `after/07c-settings-notifications-alerts-after.png`（滚动到告警区）
- `after/01-settings-clipboard-after.png`、`after/18-panel-sort-copies-after.png`、`after/quick-mode-active-after.png`、`after/10-panel-search-marks-after.png`、`after/13-panel-system-after.png`、`after/14-panel-memory-after.png`

## 未验证 / 已知限制

- 仅 780×1000 浅色、Chrome for Testing headless + Vite mock；真实 Tauri webview、深色主题、其它宽度未验。
- 真实后端排序/搜索高亮/OCR 未在 Tauri 实测；mock `firstCopiedAt` 以 `created_at` 近似后端 `first_copied_at`。
- Quick Mode 用合成 keydown/keyup 验证；真实键盘、面板关闭与实际目标 App 粘贴未验。
- 未改 Rust，未跑 `cargo ck/lint/fmt`；`pnpm build` 既有 `INEFFECTIVE_DYNAMIC_IMPORT` 提示未处理。
- 其余页面/焦点态/hover 沿用 QA 报告未验清单。
