# 一览 · Yilan

跨平台菜单栏工作台：网速、额度、Token、剪贴板、截图贴图、局域网互传、系统监控，同一个面板。

Rust + Tauri 2 重写；每个平台、每个架构产出独立安装包。

## 当前状态

M0（基础设施）：Rust workspace + Tauri 2 骨架 + 托盘面板 + 系统页真实采样 + CI/CD 流水线。
功能页按 `docs/03-迭代路线.md` 逐个迁移。

## 常用命令

```bash
pnpm install                 # 一次性：前端 + Tauri CLI
pnpm dev                     # 本地开发：Vite HMR + debug 应用
cargo ck                     # 快速类型检查（不产出二进制）
cargo t                      # 跑测试
cargo lint                   # clippy（-D warnings）
pnpm package                 # 本机打包（当前架构）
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
