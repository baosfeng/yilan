/// 主面板快捷键解析（纯函数，可单测）+ 面板级刷新 / 详情返回注册表。
/// 键盘事件由 App 统一处理；各页只登记自己的「详情返回」并监听刷新事件，不再自己 hide 面板。

export interface PanelKeyEvent {
  key: string;
  code?: string;
  metaKey: boolean;
  ctrlKey: boolean;
  altKey: boolean;
  shiftKey: boolean;
  isComposing?: boolean;
  keyCode?: number;
}

export type PanelShortcut =
  | { type: "tab"; index: number }
  | { type: "refresh" }
  | { type: "settings" }
  | { type: "shortcuts" }
  | { type: "escape" };

export interface PanelKeyContext {
  /// 速查 / onboarding 等模态浮层已打开：切页与刷新不触发。
  overlayOpen: boolean;
  /// 当前页是页签栏里的可见页（clipboard / snip 深链页有自己的键位口径）。
  onVisibleTab: boolean;
  /// 焦点在输入类元素：⌘1–4 / ⌘R / ⌘, 照样生效，? 留给文本输入。
  editableTarget: boolean;
}

/// ⌘1–4 切第 1–4 个可见页签；⌘R 刷新；⌘, 设置；? / ⌘/ 速查；Esc 交给 App 逐层处理。
/// IME composition 期间（含 keyCode 229）一律不触发。
export function resolvePanelShortcut(event: PanelKeyEvent, ctx: PanelKeyContext): PanelShortcut | null {
  if (event.isComposing === true || event.keyCode === 229) return null;
  const mod = event.metaKey || event.ctrlKey;
  const plainMod = mod && !event.altKey && !event.shiftKey;
  /// ⌘, 设置：输入框聚焦时也允许。
  if (plainMod && event.key === ",") return { type: "settings" };
  if (plainMod && /^[1-4]$/.test(event.key)) {
    if (ctx.overlayOpen || !ctx.onVisibleTab) return null;
    return { type: "tab", index: Number(event.key) - 1 };
  }
  if (plainMod && event.key.toLowerCase() === "r") {
    if (ctx.overlayOpen || !ctx.onVisibleTab) return null;
    return { type: "refresh" };
  }
  if (plainMod && event.key === "/") return ctx.overlayOpen ? null : { type: "shortcuts" };
  if (event.key === "Escape" && !event.metaKey && !event.ctrlKey && !event.altKey) {
    if (ctx.overlayOpen) return { type: "escape" };
    return ctx.onVisibleTab ? { type: "escape" } : null;
  }
  if (!mod && !event.altKey && event.key === "?" && !ctx.overlayOpen && !ctx.editableTarget && ctx.onVisibleTab) {
    return { type: "shortcuts" };
  }
  return null;
}

export const PANEL_REFRESH_EVENT = "panel:refresh";

/// App 层广播刷新：各页监听后执行自己的刷新。
export function requestPanelRefresh(): void {
  if (typeof window !== "undefined") window.dispatchEvent(new Event(PANEL_REFRESH_EVENT));
}

/// 监听 App 广播的刷新事件，返回注销函数（mock / node 测试环境安全降级）。
export function onPanelRefresh(handler: () => void): () => void {
  if (typeof window === "undefined") return () => {};
  window.addEventListener(PANEL_REFRESH_EVENT, handler);
  return () => window.removeEventListener(PANEL_REFRESH_EVENT, handler);
}

export type PanelBackHandler = () => boolean;
const backHandlers = new Map<string, PanelBackHandler>();

/// 各页登记「Esc 返回上一层」：返回 true 表示已处理；false 表示已在主屏，由 App 收起面板。
export function registerPanelBack(tab: string, handler: PanelBackHandler): () => void {
  backHandlers.set(tab, handler);
  return () => {
    if (backHandlers.get(tab) === handler) backHandlers.delete(tab);
  };
}

export function runPanelBack(tab: string): boolean {
  return backHandlers.get(tab)?.() ?? false;
}
