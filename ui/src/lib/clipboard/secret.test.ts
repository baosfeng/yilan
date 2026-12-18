import assert from "node:assert/strict";
import { test } from "node:test";
import { beginReveal, clearRevealState, createReveal, revealRemaining, REVEAL_MS, visibleRevealId } from "./secret.ts";

test("reveal is visible for exactly 30 seconds, then masks again", () => {
  const now = 1_000_000;
  const state = beginReveal(createReveal(), "clip-1", now);
  assert.equal(visibleRevealId(state, now), "clip-1");
  assert.equal(visibleRevealId(state, now + REVEAL_MS - 1), "clip-1");
  assert.equal(visibleRevealId(state, now + REVEAL_MS), null);
  assert.equal(revealRemaining(state, now), REVEAL_MS);
  assert.equal(revealRemaining(state, now + REVEAL_MS), 0);
});

test("revealing another item replaces the first, clearing hides immediately", () => {
  const now = 5_000;
  let state = beginReveal(createReveal(), "a", now);
  state = beginReveal(state, "b", now + 1_000);
  assert.equal(visibleRevealId(state, now + 5_000), "b");
  state = clearRevealState();
  assert.equal(visibleRevealId(state, now + 5_000), null);
  assert.equal(revealRemaining(state, now), 0);
});

test("empty state never reveals", () => {
  assert.equal(visibleRevealId(createReveal(), 10), null);
});
