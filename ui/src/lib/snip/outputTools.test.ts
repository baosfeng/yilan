import assert from "node:assert/strict";
import test from "node:test";
import {
  buildCombineRequest,
  buildRotateRequest,
  buildScaleRequest,
  combinePlan,
  toggleSelection,
  transformPlan,
} from "./outputTools.ts";

test("多选：按历史列表顺序输出，取消后移除，脏 id 被过滤", () => {
  const ordered = ["a", "b", "c", "d"];
  assert.deepEqual(toggleSelection(ordered, [], "c"), ["c"]);
  assert.deepEqual(toggleSelection(ordered, ["c"], "a"), ["a", "c"]);
  assert.deepEqual(toggleSelection(ordered, ["a", "c"], "a"), ["c"]);
  assert.deepEqual(toggleSelection(ordered, ["ghost", "d"], "b"), ["b", "d"]);
});

test("合并参数校验：布局 / 间距 / 背景色 / 数量", () => {
  const layout = ["vertical", "horizontal", "grid2"];
  const many = Array.from({ length: 13 }, (_, index) => `id-${index}`);
  for (const one of layout) {
    const built = buildCombineRequest(["a", "b"], one, "", "");
    assert.equal(built.ok, true);
    if (built.ok) {
      assert.equal(built.value.layout, one);
      assert.equal(built.value.gap, 16);
      assert.equal(built.value.background, null);
    }
  }
  const filled = buildCombineRequest(["a", "b"], "grid2", " 24 ", " #ff00aa ");
  assert.equal(filled.ok, true);
  if (filled.ok) {
    assert.equal(filled.value.gap, 24);
    assert.equal(filled.value.background, "#FF00AA");
  }
  const zeroGap = buildCombineRequest(["a", "b"], "vertical", "0", "");
  assert.equal(zeroGap.ok, true);
  assert.equal(buildCombineRequest(["a"], "vertical", "", "").ok, false);
  assert.equal(buildCombineRequest(many, "vertical", "", "").ok, false);
  assert.equal(buildCombineRequest(["a", "b"], "diagonal", "", "").ok, false);
  assert.equal(buildCombineRequest(["a", "b"], "vertical", "-1", "").ok, false);
  assert.equal(buildCombineRequest(["a", "b"], "vertical", "201", "").ok, false);
  assert.equal(buildCombineRequest(["a", "b"], "vertical", "abc", "").ok, false);
  assert.equal(buildCombineRequest(["a", "b"], "vertical", "", "red").ok, false);
  assert.equal(buildCombineRequest(["a", "b"], "vertical", "", "#FFF").ok, false);
  assert.equal(buildCombineRequest(["a", "b"], "vertical", "", "#112233").ok, true);
});

test("旋转 / 缩放参数：90° 倍数归一、10..400 百分比", () => {
  assert.deepEqual(buildRotateRequest(), { ok: true, value: 90 });
  assert.deepEqual(buildRotateRequest(-90), { ok: true, value: 270 });
  assert.deepEqual(buildRotateRequest(450), { ok: true, value: 90 });
  assert.equal(buildRotateRequest(45).ok, false);
  assert.equal(buildRotateRequest(360).ok, false);
  assert.deepEqual(buildScaleRequest("150"), { ok: true, value: 150 });
  assert.deepEqual(buildScaleRequest("10"), { ok: true, value: 10 });
  assert.deepEqual(buildScaleRequest("400"), { ok: true, value: 400 });
  assert.equal(buildScaleRequest("9").ok, false);
  assert.equal(buildScaleRequest("401").ok, false);
  assert.equal(buildScaleRequest("12.5").ok, false);
  assert.equal(buildScaleRequest("abc").ok, false);
  assert.equal(buildScaleRequest("100").ok, false);
});

test("合并尺寸预览与 core 同公式", () => {
  const sizes = [
    { w: 10, h: 8 },
    { w: 4, h: 6 },
    { w: 20, h: 5 },
  ];
  assert.deepEqual(combinePlan(sizes, "vertical", 4), { ok: true, value: { width: 20, height: 27 } });
  assert.deepEqual(combinePlan(sizes, "horizontal", 4), { ok: true, value: { width: 42, height: 8 } });
  assert.deepEqual(combinePlan(sizes, "grid2", 4), { ok: true, value: { width: 28, height: 17 } });
  assert.equal(combinePlan([{ w: 10, h: 10 }], "vertical", 0).ok, false);
  assert.equal(combinePlan([{ w: 32768, h: 32768 }, { w: 1, h: 1 }], "vertical", 0).ok, false);
});

test("变换尺寸预览：先旋转再按比例缩放", () => {
  assert.deepEqual(transformPlan(40, 30, 90, 100), { ok: true, value: { width: 30, height: 40 } });
  assert.deepEqual(transformPlan(40, 30, 270, 150), { ok: true, value: { width: 45, height: 60 } });
  assert.deepEqual(transformPlan(40, 30, 0, 50), { ok: true, value: { width: 20, height: 15 } });
  assert.deepEqual(transformPlan(5, 3, 0, 50), { ok: true, value: { width: 3, height: 2 } });
  assert.deepEqual(transformPlan(40, 30, 0, 1), { ok: true, value: { width: 4, height: 3 } });
  assert.equal(transformPlan(40, 30, 45, 100).ok, false);
  assert.equal(transformPlan(10000, 10000, 0, 400).ok, false);
});
