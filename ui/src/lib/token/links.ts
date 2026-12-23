/// Token 域导航适配：把纯逻辑 buildNav 接到 core 的 router（href / navigate 契约）。
import { href, navigate } from "../router.svelte";
import { buildNav, type TokenNavState } from "./routes";

export function tokenHref(state: TokenNavState): string {
  const target = buildNav(state);
  return href("token", { detail: target.detail, params: target.params });
}

export function navigateToken(state: TokenNavState): void {
  const target = buildNav(state);
  navigate("token", { detail: target.detail, params: target.params });
}

/// 链接点击：保留修饰键 / 中键的新标签页打开行为；普通左键走 SPA 导航。
export function followToken(event: MouseEvent, state: TokenNavState): void {
  if (event.button !== 0 || event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
  event.preventDefault();
  navigateToken(state);
}
