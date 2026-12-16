/// 剪贴板全局热键提示（M12.7）：占用与非法配置给不同文案，别让用户以为改键就能解决占用。
import type { ClipStatus } from "./types";

export function hotkeyHint(
  status: Pick<ClipStatus, "hotkey_available" | "hotkey_state" | "hotkey_reason"> | null,
): string | null {
  if (!status || status.hotkey_available) return null;
  if (status.hotkey_state === "occupied") {
    return `全局快捷键被占用：${status.hotkey_reason ?? "请退出占用它的应用或换一个组合键"}`;
  }
  return `全局快捷键配置无效：${status.hotkey_reason ?? "请在设置里重新设置快捷键"}（面板仍可从托盘打开）`;
}
