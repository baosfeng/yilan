/** 覆盖层键位解析：纯函数，便于单测；解析顺序与 core `key_command` 一致。 */

import { TOOL_BY_KEY } from "./tools";
import type { ToolKind } from "./types";

export type KeyAction =
  | { type: "undo" }
  | { type: "redo" }
  | { type: "clear" }
  | { type: "cancel" }
  | { type: "commit" }
  | { type: "delete" }
  | { type: "move" }
  | { type: "tool"; tool: ToolKind };

/**
 * 冻结口径（契约 §1.11）：⌘Z 撤销 / ⌘Y 重做 / **⌘⇧Z 清空** / Esc 取消 / 回车确认 /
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
    return null;
  }
  if (input.key === "Escape") return { type: "cancel" };
  if (input.key === "Enter") return { type: "commit" };
  if (input.key === "Backspace" || input.key === "Delete") return { type: "delete" };
  if (input.key === " ") return { type: "move" };
  const tool = TOOL_BY_KEY[key];
  return tool ? { type: "tool", tool } : null;
}