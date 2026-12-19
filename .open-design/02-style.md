# 02 · 风格（Vibrancy）

- 风格来源：项目自有（非内置 style id）。tokens 见 `.open-design/src/tokens.css`（与 `ui/src/app.css` 同步）。
- 关键词：macOS Sonoma/Sequoia 原生材质、薄 veil、inset grouped、SF Pro / PingFang、系统语义色、tabula numerals、无卡片投影。
- 字体：`--font-ui` / `--font-num` / `--font-mono`（见 tokens）。
- 强调色预算：每屏主按钮最多 1 个（`.btn.primary` = accent-solid）、选中态用 accent/selected、语义色只给数据状态。
- 反 AI-slop：无紫蓝渐变、无霓虹发光、无玻璃拟态叠层、无 24px 大留白 hero、无「卡片套卡片」；所有卡片从真实窗口结构与数据而来。
- 已跑：`odops doctor`、`odops daemon start`、`odops styles --search glass/macos`、`odops sketch`（反例）、`odops shot` ×12、`odops lint`（P0/P1/P2=0）。