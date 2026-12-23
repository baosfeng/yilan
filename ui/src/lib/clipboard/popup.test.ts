import test from "node:test";
import assert from "node:assert/strict";
import {
  WheelStepper,
  applySort,
  cardKind,
  defaultFillValues,
  highlightRanges,
  matchesName,
  metaText,
  placeholderTokens,
  renderWithValues,
  typeOf,
} from "./popup.ts";
import type { ClipItem } from "./types.ts";

function item(partial: Partial<ClipItem>): ClipItem {
  return {
    id: "clip-1",
    kind: "text",
    text: "hello world",
    preview: "hello world",
    image_path: null,
    thumb_path: null,
    image_width: null,
    image_height: null,
    text_kind: "plain",
    content_hash: "hash",
    source_bundle_id: null,
    source_app_name: "Terminal",
    copy_count: 1,
    is_pinned: false,
    created_at: 1000,
    pinned_at: null,
    stack_position: null,
    truncated: false,
    tags: [],
    collection_ids: [],
    sort_order: null,
    edited_at: null,
    ...partial,
  };
}

test("wheel stepper: 40px threshold, 90ms cooldown and direction switch", () => {
  const wheel = new WheelStepper();
  // 同一方向累积到 40px 才步进一次（鼠标垂直滚轮也映射为选中移动）。
  assert.equal(wheel.feed(0, 20, 0), 0);
  assert.equal(wheel.feed(0, 25, 10), 1);
  // 冷却期内继续滚不立即步进，但累积到冷却结束可补发。
  assert.equal(wheel.feed(0, 45, 30), 0);
  assert.equal(wheel.flush(50), 0);
  assert.equal(wheel.flush(100), 1);
  // 反向立即重置累积方向。
  assert.equal(wheel.feed(-20, 0, 200), 0);
  assert.equal(wheel.feed(-20, 0, 210), -1);
  // 横向触摸板滚动同样按较大轴推进。
  const horizontal = new WheelStepper();
  assert.equal(horizontal.feed(50, 3, 0), 1);
});

test("snippet placeholders: dedupe in order, fill values and render built-ins", () => {
  const body = "——\n{{date}} {{weekday}}\n{{user}} / {{ date }} / {{project}}";
  const tokens = placeholderTokens(body);
  assert.deepEqual(tokens, ["date", "weekday", "user", "project"]);
  const now = new Date(2026, 11, 22, 9, 30);
  const values = { ...defaultFillValues(tokens.slice(0, 3), now), user: "小林" };
  assert.equal(values.date, "2026-12-22");
  assert.equal(values.user, "小林");
  const rendered = renderWithValues(body, values, now);
  assert.match(rendered, /2026-12-22/);
  assert.match(rendered, /小林/);
  assert.match(rendered, /\{\{project\}\}/);
  // 清空填写值必须真正替换为空串，不能留下原始模板。
  assert.equal(renderWithValues("Hi {{name}}!", { name: "" }), "Hi !");
});

test("card kind and type filter map production kinds to prototype buckets", () => {
  assert.equal(cardKind(item({ text_kind: "url" })), "link");
  assert.equal(typeOf(item({ text_kind: "url" })), "link");
  assert.equal(cardKind(item({ text_kind: "json" })), "code");
  assert.equal(typeOf(item({ text_kind: "json" })), "text");
  assert.equal(cardKind(item({ kind: "image" })), "image");
  assert.equal(cardKind(item({ kind: "file" })), "file");
  assert.equal(cardKind(item({ secret: true })), "secret");
  assert.equal(typeOf(item({ kind: "file" })), "file");
});

test("highlight ranges are capped at two matches and counted in Unicode scalars", () => {
  const text = "验收 验收 验收 😀 ui";
  const ranges = highlightRanges(text, ["ui", "验收", "验收"], 2);
  assert.equal(ranges.length, 2);
  assert.deepEqual(ranges[0], [0, 2]);
  const emoji = "😀hello";
  // 😀 占 1 个 Unicode 标量，hello 从下标 1 开始。
  assert.deepEqual(highlightRanges(emoji, ["hello"]), [[1, 6]]);
});

test("custom names match AND terms case-insensitively", () => {
  assert.equal(matchesName("发布记录 2026", "发布 2026"), true);
  assert.equal(matchesName("发布记录 2026", "发布 2027"), false);
  assert.equal(matchesName(null, "发布"), false);
  assert.equal(matchesName("Release Notes", "release notes"), true);
});

test("sorting keeps favorites on top while honoring first/copies order", () => {
  const rows = [
    item({ id: "a", created_at: 30, copy_count: 1 }),
    item({ id: "b", created_at: 10, copy_count: 5, is_pinned: true }),
    item({ id: "c", created_at: 20, copy_count: 9 }),
  ];
  assert.deepEqual(applySort(rows, "recent").map((row) => row.id), ["b", "a", "c"]);
  assert.deepEqual(applySort(rows, "first").map((row) => row.id), ["b", "c", "a"]);
  assert.deepEqual(applySort(rows, "copies").map((row) => row.id), ["b", "c", "a"]);
});

test("meta text handles chars, images and missing sizes without fake zeros", () => {
  assert.equal(metaText(item({ text: "abcd" })), "4 字符");
  assert.equal(metaText(item({ kind: "image", size_bytes: null })), "—");
  assert.equal(metaText(item({ kind: "image", image_width: 100, image_height: 50, size_bytes: 2048 })), "100 × 50 · 2.0 KB");
});
