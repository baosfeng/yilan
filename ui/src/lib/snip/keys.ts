/** 覆盖层键位解析：纯函数，便于单测；解析顺序与 core `key_command` 一致。 */

import { TOOL_BY_KEY } from "./tools.ts";
import type { ToolKind } from "./types";

export type KeyAction =
  | { type: "undo" }
  | { type: "redo" }
  | { type: "clear" }
  | { type: "cancel" }
  | { type: "commit" }
  | { type: "copyOnly" }
  | { type: "delete" }
  | { type: "duplicate" }
  | { type: "raiseZ" }
  | { type: "lowerZ" }
  | { type: "move" }
  | { type: "selectAll" }
  | { type: "fullScreen" }
  | { type: "ocr" }
  | { type: "windowCycle" }
  | { type: "layerToggle" }
  | { type: "tool"; tool: ToolKind };

/**
 * 冻结口径（契约 §1.11）：⌘Z 撤销 / ⌘Y 重做 / **⌘⇧Z 清空** / Esc 取消 / 回车确认 /
 * M16.1：**⌘⇧C 仅复制**（不落盘的口径由 snip.autoSaveAfterCopy 决定）/ 回车仍走默认「保存并复制」。
 * 退格删最后一条 / 空格回到移动模式 / 裸字母切工具。
 * 带 ⌘ 的组合必须先判，否则 ⌘Z 之外的字母会被裸字母分支吃掉。
 */
export function resolveKey(input: {
  key: string;
  meta: boolean;
  shift: boolean;
}): KeyAction | null {
  const key = input.key.toLowerCase();
  if (input.meta) {
    if (key === "z") return input.shift ? { type: "clear" } : { type: "undo" };
    if (key === "y") return { type: "redo" };
    // ⌘A 全选整屏 / ⌘F 立即全屏提交；必须先于裸字母分支。
    if (key === "a") return { type: "selectAll" };
    if (key === "f") return { type: "fullScreen" };
    // M11.6：⌘O 对当前选区（无选区 = 整屏）跑本地 OCR，结果面板在 Overlay 里。
    if (key === "o") return { type: "ocr" };
    // M16.1：显式「仅复制」动作；默认确认仍走 Enter / 「完成」，逐字节不变。
    if (key === "c" && input.shift) return { type: "copyOnly" };
    // M16.4：选中对象复制 / 层级上移 / 下移（无选中对象时 Overlay 忽略）。
    if (key === "d") return { type: "duplicate" };
    if (key === "]") return { type: "raiseZ" };
    if (key === "[") return { type: "lowerZ" };
    // ⌘S / ⌘⇧S 在 core 契约里是另存 / 快速保存，不占用给滚动截图（入口在工具条）。
    return null;
  }
  if (input.key === "Escape") return { type: "cancel" };
  if (input.key === "Enter") return { type: "commit" };
  // M16.4：Tab 在控件层 / 窗口层间切；Shift+Tab 保留旧窗口循环（Snipaste 风格）。
  if (input.key === "Tab") {
    return input.shift ? { type: "windowCycle" } : { type: "layerToggle" };
  }
  if (input.key === "Backspace" || input.key === "Delete") return { type: "delete" };
  if (input.key === " ") return { type: "move" };
  const tool = TOOL_BY_KEY[key];
  return tool ? { type: "tool", tool } : null;
}
