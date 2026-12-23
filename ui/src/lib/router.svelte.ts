/// 统一路由（docs/46 §2）：主面板页签 / 详情 / 查询参数由 URL 驱动。
/// 初始解析只读一次；之后以内部状态 + popstate 为准，pushState/replaceState 不回读 location。
/// 不校验 tab：?window=settings / ?overlay= / ?tab=clipboard / ?tab=snip 等深链原样保留，由消费方决定渲染。
/// 纯逻辑（解析 / 序列化 / 参数补丁）在 router-core.ts，这里只保留 rune 状态与 history 副作用。
import { buildHref, cleanParams, normalizeDetail, patchParams, routeFromSearch, sameParams, toSearch } from "./router-core.ts";
import type { AppRoute, Query } from "./router-core.ts";

export type { AppRoute, Query } from "./router-core.ts";

const initial = routeFromSearch(typeof location === "undefined" ? "" : location.search);
export const route: AppRoute = $state<AppRoute>(initial);

if (typeof window !== "undefined") {
  window.addEventListener("popstate", () => {
    const next = routeFromSearch(window.location.search);
    route.tab = next.tab;
    route.detail = next.detail;
    route.params = next.params;
  });
}

function commit(next: AppRoute, replace: boolean): void {
  const unchanged = next.tab === route.tab && next.detail === route.detail && sameParams(next.params, route.params);
  route.tab = next.tab;
  route.detail = next.detail;
  route.params = { ...next.params };
  if (typeof history === "undefined") return;
  if (unchanged && !replace) return;
  const state = { tab: next.tab, detail: next.detail, params: { ...next.params } };
  const url = toSearch(next);
  if (replace) history.replaceState(state, "", url);
  else history.pushState(state, "", url);
}

/// 切换页签并可带 detail + 查询参数（默认 pushState；replace=true 用 replaceState）。
/// opts.params 是目标路由的完整查询集（缺省即无查询参数）；切换回主屏会清掉旧详情与旧参数。
export function navigate(tab: string, opts: { detail?: string | null; params?: Query; replace?: boolean } = {}): void {
  commit({ tab, detail: normalizeDetail(opts.detail), params: cleanParams(opts.params) }, opts.replace ?? false);
}

/// 只改查询参数（保留 tab / detail 与其余已有参数，含未知键；值为 undefined 删除该键）。
export function setParams(patch: Query, opts: { replace?: boolean } = {}): void {
  const params = patchParams(route.params, patch);
  commit({ tab: route.tab, detail: route.detail, params }, opts.replace ?? false);
}

/// 生成可点击的 href（形式 `?tab=token&detail=cache&range=today&source=all`）。
export function href(tab: string, opts: { detail?: string | null; params?: Query } = {}): string {
  return buildHref(tab, opts);
}
