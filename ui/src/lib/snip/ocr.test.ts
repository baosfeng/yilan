/** OCR 面板纯逻辑单测：像素→本地点、隐私候选块级马赛克、脱敏/置信度文案。 */

import assert from "node:assert/strict";
import test from "node:test";

import {
  blockRect,
  categoryLabel,
  formatConfidence,
  maskSecret,
  pixelRectToLocal,
  privacyMosaicAnnotations,
  type OcrCandidate,
} from "./ocr.ts";

function candidate(
  category: string,
  text: string,
  blockIndex: number,
  x: number,
  y: number,
  w: number,
  h: number,
): OcrCandidate {
  return { category, text, blockIndex, pixel: { x, y, w, h } };
}

test("像素框按选区原点与 scale 换算为屏幕本地点", () => {
  const selection = { x: 200, y: 100, w: 600, h: 400 };
  assert.deepEqual(pixelRectToLocal({ x: 40, y: 20, w: 120, h: 60 }, selection, 2), {
    x: 220,
    y: 110,
    w: 60,
    h: 30,
  });
  // 非法 scale 回落 1，不产生 NaN。
  assert.deepEqual(pixelRectToLocal({ x: 1, y: 2, w: 3, h: 4 }, selection, 0), {
    x: 201,
    y: 102,
    w: 3,
    h: 4,
  });
  assert.deepEqual(blockRect({ pixel: { x: 8, y: 8, w: 16, h: 16 } }, selection, 2), {
    x: 204,
    y: 104,
    w: 8,
    h: 8,
  });
});

test("隐私候选一键马赛克：按块级框生成标注，同块去重、z 递增", () => {
  const selection = { x: 50, y: 40, w: 500, h: 300 };
  const candidates = [
    candidate("phone", "13800138000", 1, 10, 20, 100, 24),
    candidate("email", "a@b.com", 1, 10, 20, 100, 24), // 同一块（同一像素框）
    candidate("bank_card", "6222 0000 0000 0000", 3, 10, 60, 100, 24),
    candidate("phone", "x", 0, 0, 0, 0), // 退化框过滤
  ];
  let serial = 10;
  const annotations = privacyMosaicAnnotations(candidates, selection, 2, () => serial++, 7, 12);
  assert.equal(annotations.length, 2);
  assert.deepEqual(
    annotations.map((item) => item.id),
    [10, 11],
  );
  assert.deepEqual(
    annotations.map((item) => item.kind),
    ["mosaic", "mosaic"],
  );
  // 第一块：(10,20,100,24)/2 + 选区原点 = (55,50,50,12)
  assert.deepEqual(annotations[0].start, { x: 55, y: 50 });
  assert.deepEqual(annotations[0].end, { x: 105, y: 62 });
  // 第二块 y = 40 + 60/2 = 70
  assert.deepEqual(annotations[1].start, { x: 55, y: 70 });
  assert.deepEqual(annotations[1].end, { x: 105, y: 82 });
  assert.deepEqual(
    annotations.map((item) => item.z),
    [7, 8],
  );
  assert.equal(annotations[0].style.block, 12);
  // JSON 往返：生成的标注可直接作为 snip_commit / snip_ocr 入参（无 undefined）。
  const parsed = JSON.parse(JSON.stringify(annotations)) as typeof annotations;
  assert.deepEqual(parsed, annotations);
});

test("隐私候选展示脱敏、类别中文名与置信度百分比", () => {
  assert.equal(maskSecret("13800138000"), "138…00");
  assert.equal(maskSecret("zhang.san@example.com"), "z…@example.com");
  assert.equal(maskSecret("1234"), "••••");
  assert.equal(maskSecret("", ), "");
  assert.equal(categoryLabel("phone"), "手机号");
  assert.equal(categoryLabel("unknown_kind"), "unknown_kind");
  assert.equal(formatConfidence(0.955), "96%");
  assert.equal(formatConfidence(2), "100%");
  assert.equal(formatConfidence(Number.NaN), "0%");
});
