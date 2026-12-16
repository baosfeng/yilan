import assert from "node:assert/strict";
import test from "node:test";
import { MAX_HISTORY, redo, record, takeSnapshot, undo } from "./history.ts";
import type { Annotation, Rect } from "./types.ts";

const baseStyle = {
  color: "#FF3B30",
  lineWidth: 4,
  filled: false,
  dashed: false,
  fontSize: 18,
  bold: false,
  block: 14,
  blurRadius: 14,
  feather: 24,
  opacity: 0.3,
};

function annotation(id: number, kind: Annotation["kind"], rect: Rect): Annotation {
  return {
    id,
    kind,
    start: { x: rect.x, y: rect.y },
    end: { x: rect.x + rect.w, y: rect.y + rect.h },
    points: [],
    text: kind === "watermark" ? "Yilan" : "",
    rotation: 0,
    style: { ...baseStyle },
    z: id,
  };
}

test("快照深拷贝：之后改标注/选区不影响已存快照", () => {
  const selection: Rect = { x: 10, y: 20, w: 300, h: 200 };
  const annotations = [annotation(1, "spotlight", { x: 40, y: 40, w: 100, h: 80 })];
  const snap = takeSnapshot(selection, annotations);
  annotations[0].style.feather = 99;
  annotations[0].start.x = 999;
  selection.w = 1;
  assert.equal(snap.annotations[0].style.feather, 24);
  assert.equal(snap.annotations[0].start.x, 40);
  assert.equal(snap.selection?.w, 300);
});

test("聚光灯 / 水印 / 裁剪 三步都能撤销与重做", () => {
  let selection: Rect | null = { x: 10, y: 20, w: 640, h: 440 };
  let annotations: Annotation[] = [];
  let undoStack = [];
  let redoStack = [];
  const current = () => takeSnapshot(selection, annotations);
  const apply = (snap: { selection: Rect | null; annotations: Annotation[] }) => {
    selection = snap.selection;
    annotations = snap.annotations;
  };
  const states: string[] = [];

  // 1) 聚光灯
  undoStack = record(undoStack, current());
  annotations = [...annotations, annotation(1, "spotlight", { x: 120, y: 90, w: 180, h: 160 })];
  states.push(`spotlight:${annotations.length}`);
  redoStack = [];
  // 2) 水印
  undoStack = record(undoStack, current());
  annotations = [...annotations, annotation(2, "watermark", { x: 300, y: 200, w: 0, h: 0 })];
  states.push(`watermark:${annotations.length}`);
  redoStack = [];
  // 3) 裁剪：拖右边框把选区裁窄（标注保持屏幕坐标，输出时整体平移）
  undoStack = record(undoStack, current());
  selection = { x: 10, y: 20, w: 520, h: 440 };
  states.push(`crop:${selection.w}`);
  redoStack = [];
  const finalState = current();

  const expectedAfterUndo = ["watermark:2", "spotlight:1", "0"];
  for (const expected of expectedAfterUndo) {
    const next = undo(undoStack, redoStack, current());
    assert.ok(next, "应还能撤销");
    undoStack = next.undoStack;
    redoStack = next.redoStack;
    apply(next.current);
    // 第 1 次撤销回到「裁剪前」：两条标注都在、选区恢复到 640；之后依次只剩聚光灯、清空。
    if (expected === "0") {
      assert.deepEqual(annotations, []);
      assert.equal(selection?.w, 640);
    } else if (expected === "spotlight:1") {
      assert.deepEqual(annotations.map((a) => a.kind), ["spotlight"]);
      assert.equal(selection?.w, 640, "撤销水印不影响裁剪（裁剪已先撤销）");
    } else {
      assert.deepEqual(annotations.map((a) => a.kind), ["spotlight", "watermark"]);
      assert.equal(selection?.w, 640, "第一次撤销回滚裁剪");
    }
  }
  // 重做三次回到最终状态：聚光灯 + 水印 + 裁剪后的选区。
  for (let index = 0; index < 3; index += 1) {
    const next = redo(undoStack, redoStack, current());
    assert.ok(next, "应还能重做");
    undoStack = next.undoStack;
    redoStack = next.redoStack;
    apply(next.current);
  }
  assert.deepEqual(annotations.map((a) => a.kind), ["spotlight", "watermark"]);
  assert.equal(selection?.w, 520);
  assert.deepEqual(current(), finalState);
  assert.equal(states.length, 3);
});

test("撤销栈超过上限时丢最旧的快照", () => {
  let stack = [];
  for (let index = 0; index < MAX_HISTORY + 5; index += 1) {
    stack = record(stack, takeSnapshot(null, []));
  }
  assert.equal(stack.length, MAX_HISTORY);
  assert.equal(undo([], [], takeSnapshot(null, [])), null);
  assert.equal(redo([], [], takeSnapshot(null, [])), null);
});
