import assert from "node:assert/strict";
import { test } from "node:test";
import { sorted } from "./sort.ts";
import type { ClipItem, ClipPinTo, ClipSortMode } from "./types.ts";

function item(id: string, patch: Partial<ClipItem> = {}): ClipItem {
  return {
    id,
    kind: "text",
    text: id,
    preview: id,
    image_path: null,
    thumb_path: null,
    image_width: null,
    image_height: null,
    size_bytes: null,
    text_kind: null,
    content_hash: id,
    source_bundle_id: null,
    source_app_name: null,
    copy_count: 1,
    is_pinned: false,
    created_at: 0,
    pinned_at: null,
    stack_position: null,
    truncated: false,
    has_rich: false,
    rtf_dropped: false,
    tags: [],
    collection_ids: [],
    sort_order: null,
    edited_at: null,
    ocr_text: null,
    ocr_state: "none",
    ranges: [],
    secret: false,
    link: null,
    ...patch,
  } as ClipItem;
}

function ids(items: ClipItem[], sort: ClipSortMode, pinTo: ClipPinTo): string[] {
  return sorted(items, sort, pinTo).map((row) => row.id);
}

const rows = [
  item("a", { created_at: 100, copy_count: 2 }),
  item("b", { created_at: 200, copy_count: 1 }),
  item("c", { created_at: 300, copy_count: 3, is_pinned: true }),
  item("d", { created_at: 400, copy_count: 1, is_pinned: true, sort_order: 0 }),
];

test("pinTo top keeps pinned first and manual sort_order only in lastCopiedAt", () => {
  assert.deepEqual(ids(rows, "lastCopiedAt", "top"), ["d", "c", "b", "a"]);
  assert.deepEqual(ids(rows, "firstCopiedAt", "top"), ["c", "d", "a", "b"]);
  assert.deepEqual(ids(rows, "numberOfCopies", "top"), ["c", "d", "a", "b"]);
});

test("pinTo bottom puts pinned last, keeping the mode inside each group", () => {
  assert.deepEqual(ids(rows, "lastCopiedAt", "bottom"), ["b", "a", "d", "c"]);
  assert.deepEqual(ids(rows, "firstCopiedAt", "bottom"), ["a", "b", "c", "d"]);
  assert.deepEqual(ids(rows, "numberOfCopies", "bottom"), ["a", "b", "c", "d"]);
});

test("manual sort_order orders only the unpinned group when pinned items are at the bottom", () => {
  const manual = [
    item("a", { created_at: 100, sort_order: 1 }),
    item("b", { created_at: 200, sort_order: 0 }),
    item("c", { created_at: 300, sort_order: 0 }),
  ];
  assert.deepEqual(ids(manual, "lastCopiedAt", "top"), ["c", "b", "a"]);
  assert.deepEqual(ids(manual, "firstCopiedAt", "top"), ["a", "b", "c"]);
});
