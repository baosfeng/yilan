# 一览 · Yilan

跨平台菜单栏工作台：网速、额度、Token、剪贴板、截图贴图、局域网互传、系统监控，同一个面板。

Rust + Tauri 2 重写；每个平台、每个架构产出独立安装包。

## 当前状态

里程碑 M0–M14 的对标补齐已完成：M10–M13 全部闭环；M14 除「CI / Release 远端真跑」（仓库无 git remote）外全部完成。
M15（第四批「未实现项对齐」）已把审计出的假设置 / 假成功 / 缺失命令逐项接上：音效库与目录选择真命令、菜单栏模板/标签/前缀、Token 来源与自动索引、截图标注与工具栏默认值、平滑滚动、面板页签顺序与几何、通知四列与三类事件源；未接项与需拍板项见 [docs/27-M15未实现项对齐验收.md](docs/27-M15未实现项对齐验收.md) §4。
M16（第二轮竞品深挖与补齐）已完成两批：M16.1 剪贴板图片 OCR 入库（store v8）、内存 swap/压力真值 + `--cli metrics` 导出、截图「仅复制」动作；M16.2 剪贴板体验包（排序三档 schema v9、忽略正则、图片另存、搜索高亮、Quick Mode、特殊符号）、系统告警扩到 8 指标 + 开关/回差/恢复通知、贴图内容类型（文本/文件/颜色）+ 剪贴板→贴图。全量门禁通过（cargo t 1116 passed / 4 ignored，pnpm test 120 passed）；未验证项与未完成项见 [docs/28-M16竞品深挖与补齐验收.md](docs/28-M16竞品深挖与补齐验收.md) §5–§6。
M16.3（第三批补齐）已合入：历史序列扩容（schema v10）+ 历史导出 + 保留期设置、内嵌 LiteLLM 全量定价快照 + 24h 刷新 + `token --offline`、截图标注选择编辑 + 放大镜标注 + 箭头三式 / 画笔平滑。全量门禁通过（cargo t 1145 passed / 4 ignored，pnpm test 125 passed）；未验证项、未做项与风险见 [docs/29-M16.3竞品补齐验收.md](docs/29-M16.3竞品补齐验收.md) §5–§7。
M16.4（第四批补齐）已合入：截图快速动作条/OCR 增强/长截图模式/控件识别与多窗口/多图合并旋转缩放/标注气泡·贴纸·智能擦除；剪贴板链接预览·secret 掩码·口令锁屏·SQLCipher 静态加密·pinTo·lastPosition·只读 CLI；GPU 频率温度与按进程、磁盘忙时、按进程磁盘 IO、进程网络历史、传感器历史、电池 ETA、扩展告警 12 指标、菜单栏每指标模板；Token 三新源（Gemini/Copilot/OpenClaw）、额度补 Amp/Devin/Muse Code 与 Antigravity 实时 CLI、定价来源 UI；全量门禁 cargo t 1381 passed / 0 failed / 8 ignored、pnpm test 174 passed；未验证项与未做项见 [docs/30-M16.4竞品补齐验收.md](docs/30-M16.4竞品补齐验收.md) §5–§7。
M17（界面重塑）已合入：原生 `NSVisualEffectView` 毛玻璃（面板 Popover；设置 `UnderWindowBackground` + Overlay 透明标题栏 + 红黄绿保留）、M17 材质 tokens（`ui/src/app.css`）与旧 token 映射、46px 图标分段页签、28px CPU/内存 micro-meter 状态带、设置 190px 玻璃侧栏（彩色图标块 + 实心蓝选中）；六个面板页与十个设置页按 macOS Vibrancy 风格重排（字阶硬下限 11px、hero 数字 19–31px、卡片/控件/间距统一；截图页行操作收拢为「继续标注 + ⋯」菜单；设置页去开发向文案并换成材质预览）。门禁：ui check 0 errors/0 warnings、ui test 174/174、cargo test 见 docs/32、ui build ok；性能复测 heap 首载均值 +2.6%、rAF 滚动持平 16.7–16.8ms、dist gzip +1.76%；设计与验收见 [docs/31-M17界面重塑设计规范.md](docs/31-M17界面重塑设计规范.md)、[docs/32-M17界面重塑验收.md](docs/32-M17界面重塑验收.md)。
进度与验收见 `docs/03-迭代路线.md`、`docs/20-对标差距与新里程碑.md`、`docs/21-M10-M13验收.md`、`docs/22-M11-M14第二批验收.md`、`docs/25-M11-M14第三批验收.md`、`docs/26-未实现项对齐.md`、`docs/27-M15未实现项对齐验收.md`、`docs/28-M16竞品深挖与补齐验收.md`、`docs/29-M16.3竞品补齐验收.md`、`docs/30-M16.4竞品补齐验收.md`、`docs/31-M17界面重塑设计规范.md`、`docs/32-M17界面重塑验收.md`。

截图与原始日志可能含本机屏幕内容，**不进仓库**（`.gitignore` 已忽略 `docs/` 下非 Markdown 文件）；本地留档在仓库同级 `../look-evidence/`。

## 常用命令

```bash
pnpm install                 # 一次性：前端 + Tauri CLI
pnpm dev                     # 本地开发：Vite HMR + debug 应用
cargo ck                     # 快速类型检查（不产出二进制）
cargo t                      # 跑测试
cargo lint                   # clippy（-D warnings）
pnpm package                 # 本机打包（当前架构）
```

## 命令行

同一个二进制支持一次性命令：不建窗口、不进事件循环，输出 JSON 后退出。

```bash
yilan-desktop --cli version   # 版本号（与 version.env 同源）
yilan-desktop --cli status    # 设置 / 当日流量基线 / 数据库路径快照
yilan-desktop --cli token     # 今日 / 近 7 天 / 近 30 天用量、成本、5 小时窗口、来源汇总（--json | --csv；--offline 强制内嵌 LiteLLM 快照）
yilan-desktop --cli billing   # 各 provider 缓存态与余额摘要
yilan-desktop --cli ocr <png> # 本地 Vision OCR 文字识别（--json，--privacy 输出隐私候选框）
yilan-desktop --cli metrics --range 24h --json   # 历史指标导出（1h/6h/24h/7d；--csv 带表头）
```

读不到的数据给 `null`（不伪造 0）；未知子命令退出码 2，运行期失败退出码 1。

## 版本与发版

`version.env` 是版本号唯一真源，`scripts/sync-version.sh` 同步到 `Cargo.toml`（workspace）、
`apps/yilan-desktop/tauri.conf.json`、`package.json`、`ui/package.json` 并回读校验：

```bash
bash scripts/sync-version.sh 0.2.0    # 改一处，四处同步
bash scripts/sync-version.sh --check  # 只校验（CI / 打包前置）
bash scripts/package.sh               # 打包 + 产物自检（版本 / app 大小 / dmg）
bash scripts/release-notes.sh         # 本版 release 说明（自上个 tag 的提交要点）
```

## 目录

```
crates/yilan-core       平台无关领域模型与纯逻辑（可单测）
crates/yilan-platform   平台能力 trait 与实现（网络/电源/…）
crates/yilan-metrics    系统指标采样
apps/yilan-desktop      Tauri 应用（托盘、面板、窗口）
ui                      Svelte 5 + Vite 前端
scripts                 开发、打包、版本同步
docs                    迁移评估、路线、构建签名
```

## 与 Swift 版本的关系

原项目 `toolbar` 保持在 macOS 上继续可用；本仓库按功能清单独立重写，不复用其代码。
迁移口径、代码量对照与验收见 `docs/01-迁移评估.md`。
