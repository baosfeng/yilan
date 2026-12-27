# AGENTS.md · 一览（Yilan）

Rust + Tauri 2 重写原 Swift 版「一览」。**不复用旧代码**，只按功能与契约独立实现。

## 结构与边界

| 目录 | 职责 | 禁止 |
|---|---|---|
| `crates/yilan-core` | 领域模型、纯函数、可单测口径 | 依赖平台 API / UI |
| `crates/yilan-platform` | 平台能力 trait 与实现 | 业务编排 |
| `crates/yilan-metrics` | 系统与网络采样 | UI 逻辑 |
| `apps/yilan-desktop` | Tauri 壳、托盘、窗口、事件 | 业务细节 |
| `ui` | Svelte 视图与样式 | 直接调系统 API |

## 命令

```bash
pnpm dev            # Vite HMR + debug 应用
pnpm gate           # 全量门禁：版本 + fmt + clippy + test + CLI 冒烟 + ui check/test
pnpm package        # 本机打包当前架构（签名校验）
pnpm package:install # macOS：自动签名打包 → 备份旧版 → 安装 /Applications → 启动
pnpm smoke          # macOS 真机冒烟（签名/菜单栏；--snip 校验覆盖层与 TCC）
```

## 约定

- 契约先行：跨层字段改动先写进 `docs/`，再实现；字段名一经冻结不改。
- 纯逻辑下沉 `yilan-core`：凡是能被单测断言的（差分、口径、解析、排序）不放 UI 层。
- 平台差异走 `yilan-platform` 的 trait + cfg，业务层不写 `#[cfg(target_os)]`。
- 拿不到的数据显示「—」，不隐藏整块、不塞假 0。
- 测试只覆盖核心流程与关键分支；样式与纯展示不写测试。
- 提交按可独立验收的粒度；一个里程碑一个提交，消息写清范围与验收命令。
- release 只在打包 / CI 跑；本地默认 debug（编译 2–4s）。
- 可自动化的流程一律落 `scripts/` 并在 `package.json` 暴露入口；文档只写怎么调用，不靠上下文记忆手工步骤。
- 界面 / 快捷键改动必须在真机（真实 Tauri 窗口）走通主流程后才算完成，mock/单测不算证据；本地启动与验证直接 `pnpm package:install`，不等远程 CI（发版才用 CI）。
- 防复发规则见 [真机防复发清单](docs/52-真机防复发清单.md)：`$state(new Set/Map)` 必须整体替换、窗口显示统一走 `window_focus`、提示层 `pointer-events:none`、主工具条不常驻键位徽标（`pnpm audit:pitfalls` 门禁）。
- 原型先行且必须走 `open-design` skill（设置窗除外）：任何新功能 / 界面开发或改版前，先加载 `open-design` skill，按其中流程用 `odops` 产出或修订原型并验收；原型定稿后先 `odops spec` 抽规格再实现，交付前 `odops parity` 对表。没有定稿原型不开工。总索引 `.open-design/redesign/index.html`，规则与视图清单见 [原型驱动开发](docs/45-原型驱动开发.md)。

## 文档

- [迁移评估](docs/01-迁移评估.md)：行数对照、选型、不复用范围
- [构建与签名](docs/02-构建与签名.md)：镜像、缓存、坑、产物形态
- [迭代路线](docs/03-迭代路线.md)：M0–M9
- [M1 契约](docs/04-M1契约.md)：网络页与菜单栏指标的数据/事件/文件边界
