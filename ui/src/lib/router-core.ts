/// 统一路由的纯逻辑（无 rune / 无 DOM 依赖）：解析、序列化、参数补丁与相等判断。
/// 浏览器状态壳在 router.svelte.ts；这里可被 node --test 直接导入。
export type Query = Record<string, string | undefined>;
export type AppRoute = { tab: string; detail: string | null; params: Record<string, string> };

const DEFAULT_TAB = "network";
const RESERVED = new Set(["tab", "detail"]);

export function cleanParams(source: Query | Record<string, string> | undefined): Record<string, string> {
  const out: Record<string, string> = {};
  if (!source) return out;
  for (const [key, value] of Object.entries(source)) {
    if (RESERVED.has(key) || value === undefined) continue;
    out[key] = value;
  }
  return out;
}

export function normalizeDetail(detail: string | null | undefined): string | null {
  return detail ? detail : null;
}

/// 所有非 tab/detail 的查询键都进 params（含未知键，保持首次出现的值，与 URLSearchParams.get 一致）。
export function routeFromSearch(search: string): AppRoute {
  const params = new URLSearchParams(search);
  const rest: Record<string, string> = {};
  for (const [key, value] of params) {
    if (RESERVED.has(key) || key in rest) continue;
    rest[key] = value;
  }
  return { tab: params.get("tab") || DEFAULT_TAB, detail: normalizeDetail(params.get("detail")), params: rest };
}

/// 序列化顺序：tab → detail → params 原顺序；空值参数保留为空字符串，undefined 跳过。
export function toSearch(next: AppRoute): string {
  const params = new URLSearchParams();
  params.set("tab", next.tab);
  if (next.detail) params.set("detail", next.detail);
  for (const [key, value] of Object.entries(next.params)) {
    if (RESERVED.has(key) || value === undefined) continue;
    params.set(key, value);
  }
  return `?${params.toString()}`;
}

export function sameParams(a: Record<string, string>, b: Record<string, string>): boolean {
  const aKeys = Object.keys(a);
  if (aKeys.length !== Object.keys(b).length) return false;
  return aKeys.every((key) => a[key] === b[key]);
}

/// setParams 的纯逻辑：合并补丁，值为 undefined 删除键；tab/detail 不是查询参数，忽略。
export function patchParams(current: Record<string, string>, patch: Query): Record<string, string> {
  const params: Record<string, string> = { ...current };
  for (const [key, value] of Object.entries(patch)) {
    if (RESERVED.has(key)) continue;
    if (value === undefined) delete params[key];
    else params[key] = value;
  }
  return params;
}

/// 生成可点击的 href（形式 `?tab=token&detail=cache&range=today&source=all`）。
export function buildHref(tab: string, opts: { detail?: string | null; params?: Query } = {}): string {
  return toSearch({ tab, detail: normalizeDetail(opts.detail), params: cleanParams(opts.params) });
}
