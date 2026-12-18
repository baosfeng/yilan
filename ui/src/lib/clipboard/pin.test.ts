import assert from "node:assert/strict";
import { test } from "node:test";
import { clipPinTargets } from "./pin.ts";

const base = { text: null as string | null, preview: "", image_path: null as string | null, text_kind: null as string | null };

test("text item pins as text, keeping indentation", () => {
  assert.deepEqual(clipPinTargets({ ...base, kind: "text", text: "  hello\nworld", preview: "hello" }), [
    { kind: "text", text: "  hello\nworld" },
  ]);
  assert.deepEqual(clipPinTargets({ ...base, kind: "text", preview: "preview only" }), [
    { kind: "text", text: "preview only" },
  ]);
  assert.deepEqual(clipPinTargets({ ...base, kind: "text", text: "  \n", preview: " " }), []);
});

test("color text pins as a color swatch", () => {
  assert.deepEqual(
    clipPinTargets({ ...base, kind: "text", text: " #FF00AA ", text_kind: "color" }),
    [{ kind: "color", hex: "#FF00AA" }],
  );
});

test("image item pins its stored image file", () => {
  assert.deepEqual(
    clipPinTargets({ ...base, kind: "image", image_path: "/tmp/pins/pin-1.png" }),
    [{ kind: "file", path: "/tmp/pins/pin-1.png" }],
  );
  assert.deepEqual(clipPinTargets({ ...base, kind: "image", image_path: null }), []);
});

test("file item pins every non-empty path line", () => {
  assert.deepEqual(
    clipPinTargets({ ...base, kind: "file", text: "/tmp/a.pdf\n\n /tmp/b.png \n" }),
    [
      { kind: "file", path: "/tmp/a.pdf" },
      { kind: "file", path: "/tmp/b.png" },
    ],
  );
  assert.deepEqual(clipPinTargets({ ...base, kind: "file", text: "\n" }), []);
});
