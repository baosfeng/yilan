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
  | { type: "copyImage" }
  | { type: "save" }
  | { type: "toggleHints" }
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
  | { type: "saveAs" }
  | { type: "scroll" }
  | { type: "sticker" }
  | { type: "upload" }
  | { type: "nudge"; dx: number; dy: number; step: number }
  | { type: "tool"; tool: ToolKind };

const NUDGE_DIRECTIONS: Record<string, [number, number]> = {
  arrowup: [0, -1],
  arrowdown: [0, 1],
  arrowleft: [-1, 0],
  arrowright: [1, 0],
};

/**
 * M23 B6/B7 口径：⌘Z 撤销 / ⌘Y 与 **⌘⇧Z** 同为重做 / **⌘⌫** 清空全部标注 / Esc 取消 / 回车确认 /
 * M16.1：**⌘⇧C 仅复制**（不落盘的口径由 snip.autoSaveAfterCopy 决定）/ ⌘C 复制图像 / ⌘S 保存 /
 * F1 切换键位提示层 / 退格删最后一条 / 空格回到移动模式 / 裸字母切工具。
 * 带 ⌘ 的组合必须先判，否则 ⌘Z 之外的字母会被裸字母分支吃掉。
 */
export function resolveKey(input: {
  key: string;
  meta: boolean;
  shift: boolean;
}): KeyAction | null {
  const key = input.key.toLowerCase();
  if (input.meta) {
    if (key === "z") return input.shift ? { type: "redo" } : { type: "undo" };
    if (key === "y") return { type: "redo" };
    // ⌘A 全选整屏 / ⌘F 立即全屏提交；必须先于裸字母分支。
    if (key === "a") return { type: "selectAll" };
    if (key === "f") return { type: "fullScreen" };
    // M11.6：⌘O 对当前选区（无选区 = 整屏）跑本地 OCR，结果面板在 Overlay 里。
    if (key === "o") return { type: "ocr" };
    // M16.1：显式「仅复制」动作；M23：⌘C 复制图像、⌘S 保存（提示层真实可达）。
    if (key === "c") return input.shift ? { type: "copyOnly" } : { type: "copyImage" };
    // M24 D8：⌘S 保存 / ⌘⇧S 另存为（打开保存位置对话框，不受快速保存路径限制）。
    if (key === "s") return input.shift ? { type: "saveAs" } : { type: "save" };
    // M23 B7：清空全部标注从 ⌘⇧Z 改为 ⌘⌫（⌘⇧Z 让给重做别名）。
    if (key === "backspace" || key === "delete") return { type: "clear" };
    // M16.4：选中对象复制 / 层级上移 / 下移（无选中对象时 Overlay 忽略）。
    if (key === "d") return { type: "duplicate" };
    if (key === "]") return { type: "raiseZ" };
    if (key === "[") return { type: "lowerZ" };
    // M24 D8：工具条快捷动作键位（与裸字母工具键不冲突）。
    if (key === "l") return { type: "scroll" };
    if (key === "i") return { type: "sticker" };
    if (key === "u") return { type: "upload" };
    return null;
  }
  if (input.key === "F1") return { type: "toggleHints" };
  // M24 D8：方向键微调（1px / Shift 10px）；选区或选中标注对象由 Overlay 判定。
  const arrow = NUDGE_DIRECTIONS[key];
  if (arrow) return { type: "nudge", dx: arrow[0], dy: arrow[1], step: input.shift ? 10 : 1 };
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
