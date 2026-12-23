/// 统一路由（docs/46 §2）：主面板页签 / 详情 / 查询参数由 URL 驱动。
/// 初始解析只读一次；之后以内部状态 + popstate 为准，pushState/replaceState 不回读 location。
/// 不校验 tab：?window=settings / ?overlay= / ?tab=clipboard / ?tab=snip 等深链原样保留，由消费方决定渲染。
export type Query = Record<string, string | undefined>;
export type AppRoute = { tab: string; detail: string | null; params: Record<string, string> };

const DEFAULT_TAB = "network";
const RESERVED = new Set(["tab", "detail"]);

function cleanParams(source: Query | Record<string, string> | undefined): Record<string, string> {
  const out: Record<string, string> = {};
  if (!source) return out;
  for (const [key, value] of Object.entries(source)) {
    if (RESERVED.has(key) || value === undefined) continue;
    out[key] = value;
  }
  return out;
}

function normalizeDetail(detail: string | null | undefined): string | null {
  return detail ? detail : null;
}

/// 所有非 tab/detail 的查询键都进 params（含未知键，保持首次出现的值，与 URLSearchParams.get 一致）。
function routeFromSearch(search: string): AppRoute {
  const params = new URLSearchParams(search);
  const rest: Record<string, string> = {};
  for (const [key, value] of params) {
    if (RESERVED.has(key) || key in rest) continue;
    rest[key] = value;
  }
  return { tab: params.get("tab") || DEFAULT_TAB, detail: normalizeDetail(params.get("detail")), params: rest };
}

/// 序列化顺序：tab → detail → params 原顺序；空值参数保留为空字符串，undefined 跳过。
function toSearch(next: AppRoute): string {
  const params = new URLSearchParams();
  params.set("tab", next.tab);
  if (next.detail) params.set("detail", next.detail);
  for (const [key, value] of Object.entries(next.params)) {
    if (RESERVED.has(key) || value === undefined) continue;
    params.set(key, value);
  }
  return `?${params.toString()}`;
}

function sameParams(a: Record<string, string>, b: Record<string, string>): boolean {
  const aKeys = Object.keys(a);
  if (aKeys.length !== Object.keys(b).length) return false;
  return aKeys.every((key) => a[key] === b[key]);
}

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
  const params: Record<string, string> = { ...route.params };
  for (const [key, value] of Object.entries(patch)) {
    if (RESERVED.has(key)) continue;
    if (value === undefined) delete params[key];
    else params[key] = value;
  }
  commit({ tab: route.tab, detail: route.detail, params }, opts.replace ?? false);
}

/// 生成可点击的 href（形式 `?tab=token&detail=cache&range=today&source=all`）。
export function href(tab: string, opts: { detail?: string | null; params?: Query } = {}): string {
  return toSearch({ tab, detail: normalizeDetail(opts.detail), params: cleanParams(opts.params) });
}
