/// 图表配色：只用 app.css 的语义变量，深浅色由变量表切换，不硬编码色值。
export interface Family {
  key: "uncached_in" | "output" | "cache_read";
  label: string;
  color: string;
}

/// 堆叠自下而上：缓存读（量级最大，垫底）+ 未缓存输入 + 输出。
export const FAMILY: Family[] = [
  { key: "cache_read", label: "缓存读", color: "var(--violet)" },
  { key: "uncached_in", label: "未缓存输入", color: "var(--blue)" },
  { key: "output", label: "输出", color: "var(--green)" },
];

/// 分布行色点：8 个语义色循环（Top 8 不重复）。
const DISTRO_COLORS = [
  "var(--blue)",
  "var(--violet)",
  "var(--green)",
  "var(--amber)",
  "var(--cyan)",
  "var(--red)",
  "var(--ink-2)",
  "var(--ink-3)",
];

export function distroColor(index: number): string {
  return DISTRO_COLORS[((index % DISTRO_COLORS.length) + DISTRO_COLORS.length) % DISTRO_COLORS.length];
}

/// 图表文字统一字号。
export const AXIS_FONT = 8.5;
