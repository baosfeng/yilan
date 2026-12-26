/** M16.4：截图提交后的快速动作条纯逻辑（不依赖 Tauri / DOM，可单测）。 */

/** 与 api.ts 的 CommitResult 结构兼容的最小子集。 */
export interface CommitQuickInfo {
  path?: string;
  saved?: boolean;
  /** 新后端：本次提交是否保留覆盖层等待快速动作条。 */
  quickActions?: boolean;
}

export interface AfterCaptureUiConfig {
  showQuickActions: boolean;
  openWith: string;
}

export interface QuickActionTarget {
  path: string;
  openWith: string;
}

export type QuickActionKind = "open" | "reveal" | "copyPath" | "openWith";

export interface QuickActionButton {
  kind: QuickActionKind;
  label: string;
}

/** M23 B9：快速动作条按钮（含末尾「关闭」）带 1–9 顺序编号；数字键按编号触发。 */
export type QuickActionEntryKind = QuickActionKind | "close";
export interface QuickActionEntry {
  kind: QuickActionEntryKind;
  label: string;
  /** 从 1 开始，与按钮上展示的数字角标一致。 */
  index: number;
}

/**
 * 提交后是否显示快速动作条：
 * - 有落盘路径；
 * - 后端 `quickActions=true`（showQuickActions 且已落盘）；旧后端缺省该字段时按本地设置 + saved 兜底；
 * - `quickActions=false`（仅复制 / 默认自动关闭）不显示。
 */
export function quickActionTarget(
  result: CommitQuickInfo,
  config: AfterCaptureUiConfig,
): QuickActionTarget | null {
  const path = (result.path ?? "").trim();
  if (!path) return null;
  if (result.saved === false) return null;
  // saved=false 已在上方排除；旧后端缺省 quickActions 时按本地开关兜底。
  const stay =
    typeof result.quickActions === "boolean" ? result.quickActions : config.showQuickActions;
  if (!stay) return null;
  return { path, openWith: (config.openWith ?? "").trim() };
}

/** 快速动作按钮：前三个恒定；配置了 App 才出现第四个。 */
export function quickActionButtons(openWith: string): QuickActionButton[] {
  const buttons: QuickActionButton[] = [
    { kind: "open", label: "打开文件" },
    { kind: "reveal", label: "在 Finder 显示" },
    { kind: "copyPath", label: "复制路径" },
  ];
  if ((openWith ?? "").trim().length > 0) {
    buttons.push({ kind: "openWith", label: "用配置 App 打开" });
  }
  return buttons;
}

export function quickActionEntries(openWith: string): QuickActionEntry[] {
  const entries: QuickActionEntry[] = quickActionButtons(openWith).map((button, position) => ({
    kind: button.kind,
    label: button.label,
    index: position + 1,
  }));
  entries.push({ kind: "close", label: "关闭", index: entries.length + 1 });
  return entries;
}

/** 数字键 → 对应动作；0、非整数、越界返回 null（不穿透到画布）。 */
export function quickActionForDigit(openWith: string, digit: number): QuickActionEntry | null {
  if (!Number.isInteger(digit) || digit < 1) return null;
  return quickActionEntries(openWith)[digit - 1] ?? null;
}
