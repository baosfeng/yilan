/** OCR 面板纯逻辑单测：像素→本地点、隐私候选块级马赛克、脱敏/置信度文案。 */

import assert from "node:assert/strict";
import test from "node:test";

import {
  OCR_HISTORY_LIMIT,
  blockRect,
  categoryLabel,
  formatConfidence,
  maskSecret,
  ocrFlowInitial,
  ocrFlowReduce,
  pixelRectToLocal,
  privacyMosaicAnnotations,
  requestOptions,
  resultBarcodes,
  symbologyLabel,
  type OcrCandidate,
  type OcrResult,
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

function sampleResult(text: string): OcrResult {
  return { width: 100, height: 50, text, blocks: [], candidates: [] };
}

const selection = { x: 10, y: 20, w: 300, h: 200 };

test("OCR 会话选项默认旧行为，setOptions 只接受 1x/2x", () => {
  let flow = ocrFlowInitial();
  assert.deepEqual(flow.options, { scale: 1, singleLine: false });
  assert.equal(flow.open, false);
  assert.equal(flow.continuous, false);
  assert.deepEqual(requestOptions(flow), { scale: 1, singleLine: false });
  flow = ocrFlowReduce(flow, { type: "setOptions", patch: { scale: 2, singleLine: true } });
  assert.deepEqual(requestOptions(flow), { scale: 2, singleLine: true });
  // 非法倍率不改 options。
  flow = ocrFlowReduce(flow, { type: "setOptions", patch: { scale: 3 as 1 | 2 } });
  assert.deepEqual(flow.options, { scale: 2, singleLine: true });
});

test("识别 start → finish 追加历史；连续识别决定是否自动解锁重选", () => {
  let flow = ocrFlowReduce(ocrFlowInitial(), { type: "start", selection });
  assert.equal(flow.open, true);
  assert.equal(flow.phase, "running");
  assert.equal(flow.runId, 1);
  assert.equal(flow.reselect, false);
  // running 中再次 start 被忽略。
  assert.equal(ocrFlowReduce(flow, { type: "start", selection }).runId, 1);
  const first = sampleResult("first line");
  flow = ocrFlowReduce(flow, { type: "finish", runId: 1, result: first, message: "" });
  assert.equal(flow.phase, "done");
  assert.equal(flow.result, first);
  assert.equal(flow.history.length, 1);
  assert.equal(flow.history[0].id, 1);
  assert.deepEqual(flow.history[0].selection, selection);
  assert.equal(flow.reselect, false); // 连续识别默认关闭 → 画布锁定

  flow = ocrFlowReduce(flow, { type: "toggleContinuous" });
  assert.equal(flow.continuous, true);
  assert.equal(flow.reselect, true);
  flow = ocrFlowReduce(flow, { type: "cancelReselect" });
  assert.equal(flow.reselect, false);
  flow = ocrFlowReduce(flow, { type: "reselect" });
  assert.equal(flow.reselect, true);
  // 重选中开始新识别：保留历史，runId 递增，reselect 归零。
  flow = ocrFlowReduce(flow, { type: "start", selection: { x: 1, y: 2, w: 3, h: 4 } });
  assert.equal(flow.runId, 2);
  assert.equal(flow.reselect, false);
  assert.equal(flow.history.length, 1);
  const second = sampleResult("second");
  flow = ocrFlowReduce(flow, { type: "finish", runId: 2, result: second, message: "" });
  assert.equal(flow.history.length, 2);
  assert.equal(flow.history[1].result, second);
  assert.equal(flow.reselect, true); // 连续识别开 → 完成后自动解锁
  // 关闭连续识别 → 回到锁定。
  flow = ocrFlowReduce(flow, { type: "toggleContinuous" });
  assert.equal(flow.continuous, false);
  assert.equal(flow.reselect, false);
});

test("历史最多保留最近 8 条", () => {
  let flow = ocrFlowInitial();
  for (let index = 0; index < 12; index += 1) {
    flow = ocrFlowReduce(flow, { type: "start", selection });
    flow = ocrFlowReduce(flow, {
      type: "finish",
      runId: flow.runId,
      result: sampleResult(`run-${index}`),
      message: "",
    });
  }
  assert.equal(OCR_HISTORY_LIMIT, 8);
  assert.equal(flow.history.length, 8);
  assert.equal(flow.history[0].id, 5);
  assert.equal(flow.history[7].id, 12);
  assert.equal(flow.history[7].result.text, "run-11");
});

test("过期响应 / 关闭后的响应被忽略，失败不写历史", () => {
  let flow = ocrFlowReduce(ocrFlowInitial(), { type: "start", selection });
  assert.equal(ocrFlowReduce(flow, { type: "finish", runId: 99, result: sampleResult("x"), message: "" }), flow);
  assert.equal(ocrFlowReduce(flow, { type: "fail", runId: 99, message: "x" }), flow);
  flow = ocrFlowReduce(flow, { type: "fail", runId: 1, message: "boom" });
  assert.equal(flow.phase, "error");
  assert.equal(flow.message, "boom");
  assert.equal(flow.history.length, 0);
  assert.equal(flow.reselect, false);
  // error 状态可重新选择 / 重新开始。
  flow = ocrFlowReduce(flow, { type: "reselect" });
  assert.equal(flow.reselect, true);
  flow = ocrFlowReduce(flow, { type: "start", selection });
  assert.equal(flow.runId, 2);
  // 关闭后迟到的 finish 被忽略，且不会重新打开面板。
  const closed = ocrFlowReduce(flow, { type: "close" });
  assert.equal(closed.open, false);
  assert.equal(closed.phase, "idle");
  const late = ocrFlowReduce(closed, { type: "finish", runId: 2, result: sampleResult("late"), message: "" });
  assert.equal(late.open, false);
  assert.equal(late.history.length, 0);
  assert.equal(ocrFlowReduce(closed, { type: "reselect" }), closed);
});

test("关闭保留会话选项与连续开关，清空结果与历史", () => {
  let flow = ocrFlowInitial();
  flow = ocrFlowReduce(flow, { type: "setOptions", patch: { scale: 2, singleLine: true } });
  flow = ocrFlowReduce(flow, { type: "toggleContinuous" });
  flow = ocrFlowReduce(flow, { type: "start", selection });
  flow = ocrFlowReduce(flow, { type: "finish", runId: 1, result: sampleResult("t"), message: "" });
  const closed = ocrFlowReduce(flow, { type: "close" });
  assert.deepEqual(closed.options, { scale: 2, singleLine: true });
  assert.equal(closed.continuous, true);
  assert.equal(closed.result, null);
  assert.equal(closed.history.length, 0);
  assert.equal(closed.reselect, false);
  // 重新打开沿用保留的选项。
  const again = ocrFlowReduce(closed, { type: "start", selection });
  assert.deepEqual(requestOptions(again), { scale: 2, singleLine: true });
});

test("条码读取与 symbology 短标签：旧结果缺字段按空列表", () => {
  const legacy: OcrResult = { width: 10, height: 10, text: "hi", blocks: [], candidates: [] };
  assert.deepEqual(resultBarcodes(legacy), []);
  assert.deepEqual(resultBarcodes(null), []);
  const withQr: OcrResult = {
    ...legacy,
    barcodes: [{ payload: "https://example.com/a", symbology: "VNBarcodeSymbologyQR" }],
  };
  assert.equal(resultBarcodes(withQr)[0].payload, "https://example.com/a");
  assert.equal(symbologyLabel("VNBarcodeSymbologyQR"), "QR");
  assert.equal(symbologyLabel("VNBarcodeSymbologyCode128"), "Code128");
  assert.equal(symbologyLabel(""), "条码");
});
