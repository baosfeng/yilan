/** 覆盖层撤销栈纯逻辑：快照同时包含标注与选区（裁剪改的是选区，必须一起回滚）。 */

import type { Annotation, Rect } from "./types";

/** 撤销栈上限。 */
export const MAX_HISTORY = 100;

export interface Snapshot {
  selection: Rect | null;
  annotations: Annotation[];
}

export interface HistoryState {
  undoStack: Snapshot[];
  redoStack: Snapshot[];
  current: Snapshot;
}

/** 深拷贝快照：$state 代理对象不走 structuredClone（个别引擎会抛 DataCloneError）。 */
export function takeSnapshot(selection: Rect | null, annotations: Annotation[]): Snapshot {
  return {
    selection: selection ? { ...selection } : null,
    annotations: annotations.map((item) => ({
      ...item,
      start: { ...item.start },
      end: { ...item.end },
      points: item.points.map((point) => ({ ...point })),
      style: { ...item.style },
    })),
  };
}

/** 记录一次操作前的状态（新增标注 / 裁剪选区 / 移动缩放选区都先调它）。 */
export function record(undoStack: Snapshot[], current: Snapshot): Snapshot[] {
  const next = [...undoStack, current];
  return next.length > MAX_HISTORY ? next.slice(next.length - MAX_HISTORY) : next;
}

/** 撤销：返回新的栈与要恢复的快照；无可撤销返回 null。 */
export function undo(undoStack: Snapshot[], redoStack: Snapshot[], current: Snapshot): HistoryState | null {
  if (undoStack.length === 0) return null;
  const restored = undoStack[undoStack.length - 1];
  return {
    undoStack: undoStack.slice(0, -1),
    redoStack: [...redoStack, current],
    current: restored,
  };
}

/** 重做：返回新的栈与要恢复的快照；无可重做返回 null。 */
export function redo(undoStack: Snapshot[], redoStack: Snapshot[], current: Snapshot): HistoryState | null {
  if (redoStack.length === 0) return null;
  const restored = redoStack[redoStack.length - 1];
  return {
    undoStack: [...undoStack, current],
    redoStack: redoStack.slice(0, -1),
    current: restored,
  };
}
