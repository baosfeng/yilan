import assert from "node:assert/strict";
import test from "node:test";
import { baseName, formatSnipTime, modeLabel, previewTemplate, presetLabel, relativeSnipTime } from "./page.ts";

test("时间格式化与相对时间", () => {
  const ms = new Date(2026, 11, 17, 2, 14, 33).getTime();
  assert.equal(formatSnipTime(ms), "2026-12-17 02:14:33");
  assert.equal(formatSnipTime(0), "—");
  assert.equal(relativeSnipTime(ms - 30_000, ms), "刚刚");
  assert.equal(relativeSnipTime(ms - 5 * 60_000, ms), "5 分钟前");
  assert.equal(relativeSnipTime(ms - 2 * 3_600_000, ms), "2 小时前");
  assert.equal(relativeSnipTime(ms - 3 * 86_400_000, ms), "3 天前");
});

test("模式 / 预设标签与文件名", () => {
  assert.equal(modeLabel("window"), "窗口");
  assert.equal(modeLabel("scroll"), "长截图");
  assert.equal(modeLabel("historyEdit"), "重开编辑");
  assert.equal(modeLabel("whatever"), "区域");
  assert.equal(presetLabel("card"), "卡片");
  assert.equal(presetLabel("bogus"), "无");
  assert.equal(baseName("/Users/a/Pictures/Snipaste_x.png"), "Snipaste_x.png");
  assert.equal(baseName(""), "未命名");
});

test("命名模板预览：默认等同旧命名、{seq} 首次为空、非法字符清洗", () => {
  const ms = new Date(2026, 11, 17, 2, 14, 33).getTime();
  assert.equal(previewTemplate("", ms), "Snipaste_2026-12-17_02-14-33.png");
  assert.equal(previewTemplate("shot_{date}{seq}", ms), "shot_2026-12-17.png");
  assert.equal(previewTemplate("a/b:c_{timestamp}", ms), `a_b_c_${Math.floor(ms / 1000)}.png`);
});
