/// 手绘 16×16 线性图标（与面板原型同风格）：symbol 名来自契约表，UI 图标同处一份。
/// 只用 stroke=currentColor，颜色全部走 app.css 变量。
export const ICONS: Record<string, string> = {
  dot: '<circle cx="8" cy="8" r="1.4" fill="currentColor" stroke="none"/>',
  // ── 16 家 provider symbol（契约「symbol」列 + M13.10 追加 4 家 + M16.4 追加 3 家） ──
  sparkles:
    '<path d="M7 2.6l1.15 3.05L11.2 6.8 8.15 7.95 7 11l-1.15-3.05L2.8 6.8l3.05-1.15z"/><path d="M12.2 10.4l.55 1.45 1.45.55-1.45.55-.55 1.45-.55-1.45L10.2 12.4l1.45-.55z"/>',
  "terminal.fill":
    '<rect x="2.2" y="3.2" width="11.6" height="9.6" rx="1.6"/><path d="M4.8 6.2l1.9 1.8-1.9 1.8M8.4 10.2h2.6"/>',
  "cursorarrow.rays":
    '<path d="M3.4 2.6l9 4.9-3.9 1.05-1.55 3.7z"/><path d="M12.2 2.4l-1.3 1.3M13.6 5.6l-1.8.5M9.2 1.6l-.5 1.8"/>',
  "brain.head.profile":
    '<path d="M9.4 2.4a4.1 4.1 0 0 0-4.1 4.1c0 1.1.5 1.8 1 2.4.3.4.4.8.4 1.3V13h2.7"/><path d="M9.4 2.4c2 0 3.3 1.5 3.3 3.3 0 .9-.3 1.5-.3 2.2V13H9.4"/><path d="M7.6 6.1h1.5M7.6 8.5h1.8"/>',
  "moon.stars":
    '<path d="M10.2 2.5a5.2 5.2 0 1 0 3.4 8.8 4.5 4.5 0 0 1-3.4-8.8z"/><path d="M12.4 1.9l.35 1 .95.35-.95.35-.35 1-.35-1-.95-.35.95-.35z"/>',
  "arrow.triangle.branch":
    '<path d="M4 12.6V3.2M4 7.8h3.7a2.6 2.6 0 0 0 2.6-2.6V3.4"/><circle cx="4" cy="13.2" r="1.1"/><circle cx="10.3" cy="2.6" r="1.1"/>',
  cloud: '<path d="M4.6 11.9a2.8 2.8 0 0 1-.3-5.6 3.9 3.9 0 0 1 7.4-.3 3 3 0 0 1 .4 5.9z"/>',
  paintpalette:
    '<path d="M8 2.2a5.8 5.8 0 1 0 0 11.6c.8 0 1.2-.5 1.2-1.2 0-.5-.25-.8-.25-1.2 0-.6.45-1 1.05-1h1.2A2.8 2.8 0 0 0 14 7.7c0-3-2.7-5.5-6-5.5z"/><circle cx="5.6" cy="6" r=".75" fill="currentColor" stroke="none"/><circle cx="8.2" cy="4.6" r=".75" fill="currentColor" stroke="none"/><circle cx="10.8" cy="5.9" r=".75" fill="currentColor" stroke="none"/>',
  terminal:
    '<rect x="2.2" y="3.2" width="11.6" height="9.6" rx="1.6"/><path d="M4.8 6.2l1.9 1.8-1.9 1.8M8.4 10.2h2.6"/>',
  copilot:
    '<rect x="2.6" y="4.1" width="10.8" height="6.4" rx="2.6"/><circle cx="5.9" cy="7.3" r="1"/><circle cx="10.1" cy="7.3" r="1"/><path d="M5.9 12.6l1.1-2.1M10.1 12.6L9 10.5"/>',
  gemini:
    '<path d="M8 1.8c.5 3.1 1.3 3.9 4.4 4.4-3.1.5-3.9 1.3-4.4 4.4-.5-3.1-1.3-3.9-4.4-4.4 3.1-.5 3.9-1.3 4.4-4.4z"/><path d="M12.4 10.5l.5 1.2 1.2.5-1.2.5-.5 1.2-.5-1.2-1.2-.5 1.2-.5z"/>',
  zai:
    '<rect x="2.4" y="2.4" width="11.2" height="11.2" rx="3"/><path d="M5.4 5.8h5.2l-5.2 4.4h5.2"/>',
  grok:
    '<path d="M3.2 12.8l9.6-9.6"/><path d="M4.2 4.2c1.7-1.5 4.1-1.7 6-.7M11.8 11.8c-1.7 1.5-4.1 1.7-6 .7"/>',
  amp:
    '<path d="M9.4 1.8L3.4 8.8h3.8l-.6 5.4 6-7.2H8.7z"/>',
  devin:
    '<rect x="2.4" y="4.4" width="11.2" height="8" rx="2.2"/><path d="M8 1.8v2.6M5.7 8.2h.01M10.3 8.2h.01"/><path d="M5.8 10.3c1.3.8 3.1.8 4.4 0"/>',
  muse:
    '<path d="M2.4 12V4.2L8 8.4l5.6-4.2V12"/><path d="M5.2 12h5.6"/>',
  // ── UI 图标 ──
  refresh: '<path d="M13 8a5 5 0 1 1-1.6-3.7M13 2.6V6h-3.4"/>',
  "chevron-down": '<path d="M4 6l4 4 4-4"/>',
  "chevron-up": '<path d="M4 10l4-4 4 4"/>',
  "chevron-left": '<path d="M9.8 3.4 5.2 8l4.6 4.6"/>',
  "chevron-right": '<path d="m6 3.4 4.6 4.6L6 12.6"/>',
  key: '<circle cx="5.4" cy="10.6" r="2.4"/><path d="M7.1 8.9l5.6-5.6M10.6 5.4l1.8 1.8M9.3 6.7l1.4 1.4"/>',
  warning: '<path d="M8 2.2 14 13H2z"/><path d="M8 6.4v3M8 11.2v.2"/>',
  "alert-circle": '<circle cx="8" cy="8" r="5.6"/><path d="M8 5.2v3.4M8 10.7h.01"/>',
  check: '<path d="M3.4 8.4l3 3 6.2-6.6"/>',
  plus: '<path d="M8 3.2v9.6M3.2 8h9.6"/>',
  trash: '<path d="M3 4.6h10M6.2 4.6V3.2h3.6v1.4M4.4 4.6l.6 8.2h6l.6-8.2M6.8 7v3.6M9.2 7v3.6"/>',
  pencil: '<path d="M10.8 2.6l2.6 2.6-7.6 7.6-3.2.6.6-3.2z"/><path d="M9.4 4l2.6 2.6"/>',
  gear: '<circle cx="8" cy="8" r="2.1"/><path d="M8 2.2v1.5M8 12.3v1.5M2.2 8h1.5M12.3 8h1.5M3.9 3.9l1.1 1.1M11 11l1.1 1.1M12.1 3.9L11 5M5 11l-1.1 1.1"/>',
  external: '<path d="M6.2 3.4H3.2v9.4h9.4V9.8M9.6 2.8h3.6v3.6M13.2 2.8L7.6 8.4"/>',
  close: '<path d="M4 4l8 8M12 4l-8 8"/>',
  shield: '<path d="M8 1.9l5 1.9v4.1c0 3-2 5.2-5 6.2-3-1-5-3.2-5-6.2V3.8z"/><path d="M5.7 8.1l1.6 1.6 3-3.2"/>',
};