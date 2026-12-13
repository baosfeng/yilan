/// 深合并：对象逐层合并，数组整体替换（顺序即语义，不能被下标合并）。
/// API 的 `patch` 与前端乐观更新共用这一份，保证「本地先变、服务端回包」结果一致。
export function isPlainObject(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

export function mergeInto<T>(base: T, patch: unknown): T {
  if (!isPlainObject(base) || !isPlainObject(patch)) return (patch === undefined ? base : patch) as T;
  const out: Record<string, unknown> = { ...base };
  for (const [key, value] of Object.entries(patch)) {
    if (value === undefined) continue;
    out[key] = isPlainObject(value) && isPlainObject(out[key]) ? mergeInto(out[key], value) : value;
  }
  return out as T;
}
