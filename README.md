<img src="design/icon/logo.svg" alt="一览 Yilan 图标" width="72" height="72" />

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
M18（反馈修复，0.2.0）已合入：主面板 520×620 → 432×560（hero 28–31 → 19–21px、页签 6 → 4：网络 / 额度 / Token / 系统，剪贴板 / 截图仅保留热键与托盘入口）；macOS 26+ 原生 `NSGlassEffectView` 液态玻璃（旧系统回退 `NSVisualEffectView`）；系统权限「一键授权」走 Apple 原生申请（`CGRequestScreenCaptureAccess` / `AXIsProcessTrustedWithOptions`）＋返回自动刷新；开机自启改用 `SMAppService.mainApp` 单一登记源 + 单实例保护（修复双开）；多平台打包（Windows / Linux 覆盖 productName=Yilan，CI 5 平台显式 `--bundles`）。验收见 [docs/33-M18修复验收.md](docs/33-M18修复验收.md)。
M20（手感与完整性，0.4.0）已合入：动效——按钮按压 90ms、主面板页签滑块 180ms + 键盘 ←/→/Home/End、内容切换 140ms、toast 进 160ms / 出 100ms、截图工具栏与倒计时过渡（全部受 `prefers-reduced-motion` 覆盖）；音效——事件内建音可选 14 个 macOS 系统音，自定义音可指定音效库文件（`notify.builtinSound` / `notify.customSoundId`），应用内事件支持「提示音 / 静默」，未接的传输完成事件不再出现在事件表；人性化——`?` 或底栏 `?` 入口打开快捷键速查（全局键读真实设置）、剪贴板↔截图热键跨组冲突提示并拒绝写入、剪贴板/截图空态给动态热键与主按钮、主面板设置读取失败可在底栏重试；完整性——托盘新增「截图历史…」、设置窗口分步加载局部降级、搜索锚点全对齐（catalog 96 项 / 带 key 76 项）、剪贴板 5 个弹层 Esc + 还焦点、新增 `pnpm audit:wiring` 接线对账并接入门禁。门禁：cargo test 1418 passed / 0 failed / 8 ignored，ui test 187 passed，ui check 0 errors/0 warnings，audit:wiring exit 0；调研、审计与验收见 [docs/41-M20-手感调研.md](docs/41-M20-手感调研.md)、[docs/42-M20-完整性审计.md](docs/42-M20-完整性审计.md)、[docs/43-M20契约.md](docs/43-M20契约.md)、[docs/44-M20验收.md](docs/44-M20验收.md)。M20.1（0.4.1）修复：Ollama 展开卡用量柱图空白（分桶 metrics 从 groups 汇总补齐 + 0 桶不画 +「暂无分时数据」空态 + 跨天坐标轴）；截图标注工具条默认改为选区下方（旧 top 存档一次性迁移，SettingsV2 VERSION 3），详见验收文档 §9。 M20.2（0.4.2）用量图改版：柱状图 → 平滑折线 + 渐变面积（时间轴真实桶中点、单调三次插值每段 8 细分，24h mock 185 个绘制点 / 7d 49 / 30d 233），悬浮/拖动显示真实桶时间与读数（峰值 + 最新），空态与断线语义保留；Ollama 接口粒度固定为 24h 小时桶、7d/30d 日桶，更细采样为视觉插值，详见验收文档 §10。
M22（更新检查，feat/update-check）：关于页「更新」卡片接入 GitHub Releases 真实检查——`update_check` 命令查询公开仓库 `baosfeng/yilan` 的最新正式发布，按 SemVer 比较当前版本（v 前缀 / 缺段补零 / 预发布低于正式 / 忽略 build），返回「已是最新 / 发现新版本 / 暂无已发布版本」；有新版本给发布页「前往下载」，只检查不下载安装（无签名与公证密钥，`update.autoInstall` 保留不消费）。检查成功写 `update.lastCheckAt`（恢复真实检查时间），失败不写；契约见 [docs/47-更新检查契约.md](docs/47-更新检查契约.md)。
M23（操作体验改造，m23/experience）已合入并验收通过：弹窗浮层焦点管理（Tab 循环 / Esc 只关浮层并还焦点）、`⇧Enter` 纯文本、搜索框内 `?`/方向键/Home/End 归属文本编辑、快贴关闭提示与 footer 六键；`shortcuts.ts` 单一数据源按适用界面 7 组速查同源；覆盖层 F1 键位提示层、倒计时 Esc 取消、OCR 正文选区与 ⌘C/⌘A/Enter、快速动作条默认开启 + 数字键、截图历史键盘操作与删除撤销、贴图窗口创建即聚焦 + ⌘C/⌘S；设置窗 ⌘F/Esc/⌘W、录制器按后端能力校验与恢复默认、热键状态回显、剪贴板改键实时重注册。全量门禁通过（ui check 0 errors / 13 既有 warnings、ui test 263 pass、cargo test -p yilan-core 820 pass、audit:wiring ✓）；契约见 [docs/48-M23操作体验契约.md](docs/48-M23操作体验契约.md)，验收及真机未验证清单见 [docs/49-M23操作体验验收.md](docs/49-M23操作体验验收.md)。

进度与验收见 `docs/03-迭代路线.md`、`docs/20-对标差距与新里程碑.md`、`docs/21-M10-M13验收.md`、`docs/22-M11-M14第二批验收.md`、`docs/25-M11-M14第三批验收.md`、`docs/26-未实现项对齐.md`、`docs/27-M15未实现项对齐验收.md`、`docs/28-M16竞品深挖与补齐验收.md`、`docs/29-M16.3竞品补齐验收.md`、`docs/30-M16.4竞品补齐验收.md`、`docs/31-M17界面重塑设计规范.md`、`docs/32-M17界面重塑验收.md`、`docs/33-M18修复验收.md`、`docs/41-M20-手感调研.md`、`docs/42-M20-完整性审计.md`、`docs/43-M20契约.md`、`docs/44-M20验收.md`、`docs/47-更新检查契约.md`、`docs/48-M23操作体验契约.md`、`docs/49-M23操作体验验收.md`。

界面原型先行（设置窗除外）：全部功能页 / 详情页 / 二级页 / 浮层的定稿原型与规则见 [docs/45-原型驱动开发.md](docs/45-原型驱动开发.md)，总索引 `.open-design/redesign/index.html`；新功能 / 改界面前先对照原型，缺原型先补。

截图与原始日志可能含本机屏幕内容，**不进仓库**（`.gitignore` 已忽略 `docs/` 下非 Markdown 文件）；本地留档在仓库同级 `../look-evidence/`。

## 常用命令

```bash
pnpm install                 # 一次性：前端 + Tauri CLI
pnpm dev                     # 本地开发：Vite HMR + debug 应用
pnpm gate                    # 全量门禁：版本 + fmt + clippy + test + CLI 冒烟 + ui check/test + 接线对账
pnpm audit:wiring            # 接线对账：UI invoke ↔ 注册表、设置搜索 catalog key ↔ 页面 anchor
pnpm package                 # 本机打包（当前平台；自动选 --bundles + 产物自检 + 签名校验）
pnpm package:install         # macOS：自动签名打包 → 自检 → 备份旧版 → 安装 /Applications → 启动
pnpm smoke                   # macOS 真机冒烟：版本/签名/进程/菜单栏文本；--snip 追加覆盖层校验
pnpm icons                   # 重新生成应用图标与菜单栏模板（design/icon 源）
pnpm version:sync 0.4.0     # 版本号唯一真源 → 同步四处清单；version:check 只校验
```

细粒度命令仍在 `package.json`（`ui:check` / `cli:smoke` / `release:notes` 等）；CI 与本机共用 `scripts/gate.sh`。

## 命令行

同一个二进制支持一次性命令：不建窗口、不进事件循环，输出 JSON 后退出。

```bash
yilan-desktop --cli version   # 版本号（与 version.env 同源）
yilan-desktop --cli status    # 设置 / 当日流量基线 / 数据库路径快照
yilan-desktop --cli token     # 今日 / 近 7 天 / 近 30 天用量、成本、5 小时窗口、来源汇总（--json | --csv；--offline 强制内嵌 LiteLLM 快照）
yilan-desktop --cli billing   # 各 provider 缓存态与余额摘要
yilan-desktop --cli ocr <png> # 本地 Vision OCR 文字识别（--json，--privacy 输出隐私候选框）
yilan-desktop --cli metrics --range 24h --json   # 历史指标导出（1h/6h/24h/7d；--csv 带表头）
yilan-desktop --cli autostart   # 开机自启登记态（enabled / reason）；autostart on|off 切换
```

读不到的数据给 `null`（不伪造 0）；未知子命令退出码 2，运行期失败退出码 1。

## 版本与发版

`version.env` 是版本号唯一真源，`scripts/sync-version.sh` 同步到 `Cargo.toml`（workspace）、
`apps/yilan-desktop/tauri.conf.json`、`package.json`、`ui/package.json` 并回读校验：

```bash
pnpm version:sync 0.4.0     # 改一处，四处同步（= scripts/sync-version.sh）
pnpm version:check          # 只校验（CI / 打包前置）
pnpm package                # 当前平台打包 + 产物自检 + 签名校验（macOS app+dmg / Windows msi+exe / Linux deb+AppImage）
pnpm release:notes          # 本版 release 说明（自上个 tag 的提交要点）
```

## 多平台打包

每个平台、每个架构产出独立安装包（不合并 universal）。`tauri.conf.json` 的 `bundle.targets` 为 `"all"`，
实际出包由显式 `--bundles` 决定：本机 `pnpm package` 按 `uname` 选当前平台，CI 在矩阵里写死同一组参数。

| 平台 | Runner / target | `--bundles` | 产物（0.1.0 示例） |
|---|---|---|---|
| macOS arm64 | `macos-26` / `aarch64-apple-darwin` | `app,dmg` | `一览.app`、`一览_0.1.0_aarch64.dmg` |
| macOS x64 | `macos-26-intel` / `x86_64-apple-darwin` | `app,dmg` | `一览.app`、`一览_0.1.0_<arch>.dmg` |
| Windows x64 | `windows-2025` / 本机 x64 | `msi,nsis` | `Yilan_0.1.0_x64_en-US.msi`、`Yilan_0.1.0_x64-setup.exe` |
| Linux x64 | `ubuntu-24.04` / `x86_64-unknown-linux-gnu` | `deb,appimage` | `Yilan_0.1.0_amd64.deb`、`Yilan_0.1.0_amd64.AppImage` |
| Linux arm64 | `ubuntu-24.04-arm` / `aarch64-unknown-linux-gnu` | `deb,appimage` | `Yilan_0.1.0_arm64.deb`、`Yilan_0.1.0_aarch64.AppImage` |

Windows / Linux 的 `productName` 由 `tauri.windows.conf.json` / `tauri.linux.conf.json` 覆盖为 `Yilan`
（WiX `light.exe` 默认 CP1252、deb 包名对中文 `productName` 有已知失败）；应用内标题、托盘仍是「一览」，
identifier 不变（`com.baosfeng.yilan`）。macOS 保持「一览」。Windows 用 `downloadBootstrapper` 安装 WebView2（安装时联网）。

- **CI**（PR / push main / `workflow_dispatch`）：`rust` 3 OS（fmt / clippy / test / CLI 冒烟）、`ui`（check / build）、
  `bundle` 打包 smoke（macOS / Ubuntu / Windows 各跑 `bash scripts/package.sh` 真出安装包并自检，产物作为 artifact 留存 7 天）。
- **Release**（push tag `v*` / `workflow_dispatch`）：`preflight` 校验版本与 tag → 5 平台矩阵由 `tauri-action` 建 draft release
  并上传全部安装包，上传后再用 `scripts/package.sh --check-only <target>` 复核。
- **Linux 构建依赖**（Ubuntu 24.04，Tauri v2）：`libwebkit2gtk-4.1-dev build-essential curl wget file libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev patchelf`。
- **签名**：macOS 本机 `pnpm package:install` 自动用钥匙串中的 `NetworkMonitor Local Signing` 签名（也可显式设 `APPLE_SIGNING_IDENTITY`），
  产物自检强制 `codesign --verify --deep --strict`；CI 用 `APPLE_*` secrets 导入证书；未做公证（no notarization）；
  Windows 未配置 Authenticode 证书时产出未签名 msi/exe。真机复核 `pnpm smoke`（`bash scripts/smoke-macos.sh --snip` 校验覆盖层与 TCC 授权匹配）。
- 详见 [docs/02-构建与签名.md](docs/02-构建与签名.md) 与 [docs/34-M18多平台打包.md](docs/34-M18多平台打包.md)。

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
