import assert from "node:assert/strict";
import test from "node:test";
import {
  MAX_STICKER_BYTES,
  MAX_STICKER_SIDE,
  fitStickerRect,
  stickerFileError,
  stickerSizeError,
} from "./sticker.ts";

test("贴纸格式 / 体积校验给中文错误（PNG / JPEG、≤ 2 MB）", () => {
  assert.equal(MAX_STICKER_BYTES, 2 * 1024 * 1024);
  assert.equal(stickerFileError({ name: "a.png", type: "image/png", size: 1024 }), null);
  assert.equal(stickerFileError({ name: "a.JPG", type: "image/jpeg", size: 1024 }), null);
  assert.equal(stickerFileError({ name: "a.jpg", type: "", size: 1024 }), null, "MIME 为空时看扩展名");
  assert.equal(stickerFileError({ name: "a.gif", type: "image/gif", size: 1024 }), "贴纸仅支持 PNG / JPEG 图片");
  assert.equal(stickerFileError({ name: "a.png", type: "image/gif", size: 1024 }), "贴纸仅支持 PNG / JPEG 图片");
  assert.equal(stickerFileError({ name: "a.png", type: "image/png", size: 0 }), "无法读取贴纸图片");
  assert.equal(
    stickerFileError({ name: "a.png", type: "image/png", size: MAX_STICKER_BYTES + 1 }),
    "贴纸图片不能超过 2 MB",
  );
});

test("贴纸解码尺寸校验：单边 ≤ 4096 px", () => {
  assert.equal(MAX_STICKER_SIDE, 4096);
  assert.equal(stickerSizeError(4096, 100), null);
  assert.equal(stickerSizeError(4097, 100), "贴纸图片尺寸不能超过 4096 px");
  assert.equal(stickerSizeError(100, 5000), "贴纸图片尺寸不能超过 4096 px");
  assert.equal(stickerSizeError(0, 100), "无法读取贴纸图片");
  assert.equal(stickerSizeError(Number.NaN, 100), "无法读取贴纸图片");
});

test("贴纸插入矩形：等比、居中、最多选区 60%、最小边 24pt", () => {
  const area = { x: 0, y: 0, w: 200, h: 100 };
  const big = fitStickerRect(area, 400, 400, 1);
  assert.deepEqual(big, { x: 70, y: 20, w: 60, h: 60 });

  const small = fitStickerRect(area, 10, 10, 1);
  assert.deepEqual(small, { x: 88, y: 38, w: 24, h: 24 });

  // 2x Retina：像素 ÷ scale 得到点尺寸。
  const retina = fitStickerRect({ x: 10, y: 10, w: 200, h: 200 }, 400, 200, 2);
  assert.deepEqual(retina, { x: 50, y: 80, w: 120, h: 60 });

  // 任意缩放后都在选区内、宽高比保持。
  const wide = fitStickerRect(area, 800, 200, 1);
  assert.ok(wide.x >= area.x && wide.y >= area.y);
  assert.ok(wide.x + wide.w <= area.x + area.w + 1e-9);
  assert.ok(wide.y + wide.h <= area.y + area.h + 1e-9);
  assert.ok(Math.abs(wide.w / wide.h - 4) < 1e-9);
});
