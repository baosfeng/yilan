# 00 · Brief（M17 · Vibrancy）

- platform: desktop（macOS Tauri 2 + Svelte 5）
- canvas: panel 520×620；settings 760×540（1x 逻辑像素）
- responsive: 不需要（固定窗口尺寸）；另出 2x 读图
- theme: light + dark（light 为主，至少 1 张 dark 面板 + 1 张 dark 设置）
- language: zh-CN，数字/单位按现有 mock 原文
- 方向：用户已拍板 macOS 原生毛玻璃（不重选风格）；采用 NSVisualEffectView popover/sidebar/underWindowBackground + 透明 WebView + 纯色 veil；生产无 backdrop-filter
- 平台约束：正文 12–13px、辅助 ≥11px、可点区 ≥28px、关键控件 32px；高信息密度；性能预算敏感
- 数据来源：M16.4 截图 + `ui/src/lib/{clipboard,mock}.ts`、`billing/mock-data.ts`、`token/mock.ts`（实测 mockSnapshot days7）、`system` 旧截图数值
- 交付：.open-design/08-prototype.html + views/*.html + ../look-evidence/m17-design/screenshots/*.jpg + 2x/*.png + docs/m17-design/{Design-Spec,README}.md
- 先速稿后精修：速稿 `odops sketch live-dashboard --style apple` 仅作反例（Acme 文案、Web dashboard 结构），不采用