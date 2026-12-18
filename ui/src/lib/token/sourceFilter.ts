/** Token 面板来源筛选纯函数：白名单与 ?source= 直达 / 设置持久化的优先级。 */

/** 与 core TokenSource::ALL 的字符串 id 一致；`all` 表示不过滤。 */
export const TOKEN_SOURCE_FILTERS = [
  "all",
  "dsh",
  "claude-code",
  "codex",
  "opencode",
  "gemini",
  "copilot",
  "openclaw",
] as const;

/** 非法 / 空值一律回落 all（core normalized() 同口径）。 */
export function normalizeSourceFilter(value: unknown): string {
  return typeof value === "string" && (TOKEN_SOURCE_FILTERS as readonly string[]).includes(value) ? value : "all";
}

/**
 * ?source= 直达优先：参数存在时即使非法也回 all，不再回落设置值；
 * 只有参数缺省时才用 settings.token.selectedSource（非法回 all）。
 */
export function resolveSourceFilter(urlSource: string | null | undefined, persisted: unknown): string {
  return urlSource == null ? normalizeSourceFilter(persisted) : normalizeSourceFilter(urlSource);
}
